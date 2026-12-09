//! UI-thread side of the `--control` channel (`ControlRequest`, `RequestGate`, and `drain`).

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use drawcraft_engine::file_access::{self, confined, Roots};
use drawcraft_engine::inspect::{element_by_id_json, scene_json, InspectOptions};
use drawcraft_engine::params::{boolean, f64_of, num, str_opt};
use drawcraft_engine::{all_commands, Session};
use drawcraft_render::{export_to_png_bytes, ExportConfig};
use eframe::egui;
use image::ImageEncoder as _;
use serde_json::{json, Value};

use crate::DrawCraftDesktopApp;

pub struct ControlReply {
    pub id: Value,
    pub result: Result<Value, String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RequestState {
    #[default]
    Open,
    Cancelled,
    Replied,
    Running,
}

#[derive(Clone, Default)]
pub struct RequestGate {
    state: Arc<Mutex<RequestState>>,
}

impl RequestGate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> RequestState {
        *self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn is_cancelled(&self) -> bool {
        self.state() == RequestState::Cancelled
    }

    pub fn cancel_if_open(&self) -> RequestState {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *state == RequestState::Open {
            *state = RequestState::Cancelled;
        }
        *state
    }

    pub fn start(&self) -> bool {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *state != RequestState::Open {
            return false;
        }
        *state = RequestState::Running;
        true
    }

    pub fn commit<T>(&self, finish: impl FnOnce() -> T) -> Option<T> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *state != RequestState::Open {
            return None;
        }
        let value = finish();
        *state = RequestState::Replied;
        Some(value)
    }
}

pub struct ControlRequest {
    pub id: Value,
    pub method: String,
    pub params: Value,
    pub reply: Sender<ControlReply>,
    pub state: RequestGate,
    pub roots: Option<Arc<Roots>>,
}

impl ControlRequest {
    pub fn is_cancelled(&self) -> bool {
        self.state.is_cancelled()
    }
}

pub struct PendingScreenshot {
    pub id: Value,
    pub path: Option<String>,
    pub reply: Sender<ControlReply>,
    pub state: RequestGate,
    pub roots: Option<Arc<Roots>>,
    pub captured: Arc<std::sync::Mutex<Option<Arc<egui::ColorImage>>>>,
}

fn with_session<R>(app: &mut DrawCraftDesktopApp, f: impl FnOnce(&mut Session) -> R) -> R {
    let prev_rev = app.ctrl.scene.static_revision;
    let prev_path = app.current_file_path.clone();
    let ctrl = std::mem::take(&mut app.ctrl);
    let mut session = Session::from_controller(ctrl);
    session.current_file_path = app.current_file_path.clone();
    session.saved_static_revision = app.saved_static_revision;
    let res = f(&mut session);
    app.current_file_path = session.current_file_path;
    app.saved_static_revision = session.saved_static_revision;
    app.export_dark_mode = session.ctrl.scene.dark_mode;
    app.ctrl = session.ctrl;
    if app.current_file_path != prev_path || app.ctrl.scene.static_revision < prev_rev {
        app.renderer.invalidate_static_cache();
    }
    res
}

fn encode_color_image_png(image: &egui::ColorImage) -> Result<Vec<u8>, String> {
    let w = image.size[0] as u32;
    let h = image.size[1] as u32;
    let mut rgba = Vec::with_capacity(image.pixels.len() * 4);
    for c in &image.pixels {
        rgba.extend_from_slice(&c.to_srgba_unmultiplied());
    }
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut out);
    encoder
        .write_image(&rgba, w, h, image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("PNG encode failed: {e}"))?;
    Ok(out)
}

pub fn handle_screenshot_events(app: &mut DrawCraftDesktopApp, _ctx: &egui::Context) {
    let captured = app.pending_screenshot.as_ref().and_then(|pending| {
        pending
            .captured
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    });
    let Some(img) = captured else {
        return;
    };
    let Some(pending) = app.pending_screenshot.take() else {
        return;
    };
    if pending.state.is_cancelled() {
        return;
    }
    let res = confined(pending.roots.as_ref(), || {
        let bytes = encode_color_image_png(&img)?;
        let (w, h) = (img.size[0], img.size[1]);
        match &pending.path {
            Some(path) => {
                file_access::write(path, &bytes)?;
                Ok(json!({ "path": path, "width": w, "height": h }))
            }
            None => Ok(json!({
                "format": "png",
                "width": w,
                "height": h,
                "data": base64::engine::general_purpose::STANDARD.encode(&bytes),
            })),
        }
    });
    pending.state.commit(|| {
        let _ = pending.reply.send(ControlReply {
            id: pending.id,
            result: res,
        });
    });
}

pub fn drain_requests(app: &mut DrawCraftDesktopApp, ctx: &egui::Context) {
    handle_screenshot_events(app, ctx);

    let batch: Vec<ControlRequest> = {
        let Some(queue) = &app.control_queue else {
            return;
        };
        let mut q = queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        q.drain(..).collect()
    };

    for req in batch {
        if req.is_cancelled() {
            continue;
        }
        if req.method == "ui.screenshot" {
            if app
                .pending_screenshot
                .as_ref()
                .is_some_and(|p| !p.state.is_cancelled())
            {
                let _ = req.reply.send(ControlReply {
                    id: req.id,
                    result: Err("another screenshot is already in flight".into()),
                });
                continue;
            }
            let path = req
                .params
                .get("path")
                .and_then(Value::as_str)
                .map(str::to_string);
            let captured = Arc::new(std::sync::Mutex::new(None));
            app.pending_screenshot = Some(PendingScreenshot {
                id: req.id,
                path,
                reply: req.reply,
                state: req.state,
                roots: req.roots,
                captured: Arc::clone(&captured),
            });
            let repaint_ctx = ctx.clone();
            ctx.request_screenshot(move |img| {
                *captured
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(img);
                repaint_ctx.request_repaint();
            });
            ctx.request_repaint();
            continue;
        }

        if !req.state.start() {
            continue;
        }
        let result = confined(req.roots.as_ref(), || {
            dispatch_ui(app, ctx, &req.method, &req.params, req.roots.as_deref())
        });
        let _ = req.reply.send(ControlReply { id: req.id, result });
        ctx.request_repaint();
    }
}

fn dispatch_ui(
    app: &mut DrawCraftDesktopApp,
    ctx: &egui::Context,
    method: &str,
    p: &Value,
    roots: Option<&Roots>,
) -> Result<Value, String> {
    match method {
        "engine.execute" => {
            let cmd = p
                .get("command")
                .and_then(Value::as_str)
                .ok_or("`command` required")?;
            let params = match p.get("params") {
                None | Some(Value::Null) => json!({}),
                Some(v) => v.clone(),
            };
            with_session(app, |s| s.execute(cmd, &params))
        }
        "engine.commands" => Ok(Value::Array(
            all_commands()
                .iter()
                .map(|c| {
                    json!({
                        "id": c.id,
                        "label": c.label,
                        "params": c.params,
                        "undoable": c.history,
                    })
                })
                .collect(),
        )),
        "document.inspect" => {
            let opts = InspectOptions::parse(p)?;
            Ok(with_session(app, |s| scene_json(s, &opts)))
        }
        "node.get" => {
            let id = str_opt(p, "id").ok_or("`id` required")?;
            let opts = InspectOptions::parse(p)?;
            element_by_id_json(&app.ctrl.scene, id, &opts)
        }
        "ui.inspect" => Ok(json!({
            "backend": "desktop",
            "tool": Session::tool_name(app.ctrl.active_tool),
            "toolLocked": app.ctrl.tool_locked,
            "darkMode": app.ctrl.scene.dark_mode,
            "showProperties": app.show_properties,
            "showLibrary": app.show_library,
            "paletteOpen": app.command_palette.open,
            "camera": {
                "scrollX": app.ctrl.scene.camera.scroll_x,
                "scrollY": app.ctrl.scene.camera.scroll_y,
                "zoom": app.ctrl.scene.camera.zoom,
            },
            "file": app.current_file_path.as_ref().map(|p| p.display().to_string()),
        })),
        "ui.set" => {
            if let Some(v) = boolean(p, "properties") {
                app.show_properties = v;
            }
            if let Some(v) = boolean(p, "library") {
                app.show_library = v;
            }
            if let Some(v) = boolean(p, "palette") {
                app.command_palette.open = v;
            }
            if let Some(v) = boolean(p, "darkMode") {
                app.ctrl.scene.dark_mode = v;
                app.ctrl.scene.bump_static_revision();
            }
            Ok(json!({
                "showProperties": app.show_properties,
                "showLibrary": app.show_library,
                "paletteOpen": app.command_palette.open,
                "darkMode": app.ctrl.scene.dark_mode,
            }))
        }
        "ui.pointer" => {
            let (sx, sy) = match (num(p, "sx"), num(p, "sy")) {
                (Some(sx), Some(sy)) => (sx as f32, sy as f32),
                _ => {
                    let x = num(p, "x").ok_or("pass x, y or sx, sy")?;
                    let y = num(p, "y").ok_or("pass x, y or sx, sy")?;
                    app.ctrl.scene.camera.scene_to_screen(x, y)
                }
            };
            let shift = boolean(p, "shift").unwrap_or(false);
            let alt = boolean(p, "alt").unwrap_or(false);
            let cmd = boolean(p, "cmd").unwrap_or(false);
            let kind = str_opt(p, "kind").unwrap_or("click");
            match kind {
                "down" => app.ctrl.pointer_down((sx, sy), shift, alt, cmd),
                "move" | "hover" => app.ctrl.pointer_moved_with_mods((sx, sy), shift, alt, cmd),
                "up" => app.ctrl.pointer_up(),
                "double" => app.ctrl.pointer_double_click((sx, sy)),
                "click" => {
                    app.ctrl.pointer_down((sx, sy), shift, alt, cmd);
                    app.ctrl.pointer_up();
                }
                "drag" => {
                    let to = p
                        .get("to")
                        .and_then(Value::as_array)
                        .ok_or("drag needs `to: [x, y]`")?;
                    let tx = to.first().and_then(f64_of).ok_or("bad `to`")?;
                    let ty = to.get(1).and_then(f64_of).ok_or("bad `to`")?;
                    let (tsx, tsy) = app.ctrl.scene.camera.scene_to_screen(tx, ty);
                    let steps = p
                        .get("steps")
                        .and_then(Value::as_u64)
                        .unwrap_or(8)
                        .clamp(1, 200);
                    app.ctrl.pointer_down((sx, sy), shift, alt, cmd);
                    for i in 1..=steps {
                        let t = i as f32 / steps as f32;
                        app.ctrl.pointer_moved_with_mods(
                            (sx + (tsx - sx) * t, sy + (tsy - sy) * t),
                            shift,
                            alt,
                            cmd,
                        );
                    }
                    app.ctrl.pointer_up();
                }
                other => return Err(format!("unknown pointer kind `{other}`")),
            }
            let mut sel: Vec<&String> = app.ctrl.scene.selected_element_ids.iter().collect();
            sel.sort();
            Ok(json!({
                "selection": sel,
                "tool": Session::tool_name(app.ctrl.active_tool),
            }))
        }
        "ui.key" => {
            let key = str_opt(p, "key").ok_or("`key` required")?;
            let shift = boolean(p, "shift").unwrap_or(false);
            let cmd = boolean(p, "cmd").unwrap_or(false);
            if cmd && key.eq_ignore_ascii_case("z") {
                return with_session(app, |s| {
                    s.execute(if shift { "edit.redo" } else { "edit.undo" }, &json!({}))
                });
            }
            match key {
                "Escape" => with_session(app, |s| s.execute("select.none", &json!({}))),
                "Delete" | "Backspace" => {
                    with_session(app, |s| s.execute("element.delete", &json!({})))
                }
                _ => Err(format!("unsupported key `{key}`")),
            }
        }
        "ui.type" => {
            let text = str_opt(p, "text").ok_or("`text` required")?;
            if app.ctrl.editing_text.is_some() {
                let mut buf = app
                    .ctrl
                    .editing_text
                    .as_ref()
                    .map(|t| t.buffer.clone())
                    .unwrap_or_default();
                buf.push_str(text);
                app.ctrl.update_text_edit(buf);
                Ok(json!({ "ok": true }))
            } else {
                Err("not editing text".into())
            }
        }
        "ui.render" => {
            let scale = num(p, "scale").unwrap_or(1.0).clamp(0.1, 16.0);
            let bg = boolean(p, "background").unwrap_or(true);
            let dm = boolean(p, "darkMode").unwrap_or(app.ctrl.scene.dark_mode);
            let mut cfg = ExportConfig::from_scene(&app.ctrl.scene);
            cfg.export_scale = scale;
            cfg.export_background = bg;
            cfg.export_with_dark_mode = dm;
            let bytes = export_to_png_bytes(&app.ctrl.scene, &cfg)?;
            match str_opt(p, "path") {
                Some(path) => {
                    file_access::write(path, &bytes)?;
                    Ok(json!({ "path": path, "bytes": bytes.len() }))
                }
                None => Ok(json!({
                    "format": "png",
                    "bytes": bytes.len(),
                    "data": base64::engine::general_purpose::STANDARD.encode(&bytes),
                })),
            }
        }
        "agent.folders" => Ok(file_access::folders_answer(roots)),
        "ui.injectPanic" => {
            if boolean(p, "confirm") != Some(true) {
                return Err("`confirm: true` required for ui.injectPanic".into());
            }
            if !cfg!(test) && std::env::var("DRAWCRAFT_ALLOW_FAULT_INJECTION").as_deref() != Ok("1")
            {
                return Err(
                    "fault injection disabled (set DRAWCRAFT_ALLOW_FAULT_INJECTION=1 to enable)"
                        .into(),
                );
            }
            let reason = str_opt(p, "reason")
                .unwrap_or("control protocol fault injection test")
                .to_string();
            app.pending_fault_injection = Some(reason);
            Ok(json!({ "scheduled": true }))
        }
        "app.quit" => {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            Ok(json!({ "ok": true }))
        }
        other => Err(format!("unknown method `{other}`")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crash;

    #[test]
    fn inject_panic_recovers_via_frame_guard_and_writes_logs() {
        let _guard = crash::TEST_LOG_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir =
            std::env::temp_dir().join(format!("drawcraft-inject-panic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        crash::install(Some(dir.clone()));
        let _ = crash::take_last();

        let ctx = egui::Context::default();
        let mut app = DrawCraftDesktopApp::new(None, None, None);
        app.show_export_dialog = true;

        // Without confirm: true it must refuse safely.
        assert!(dispatch_ui(&mut app, &ctx, "ui.injectPanic", &json!({}), None).is_err());
        assert!(app.pending_fault_injection.is_none());

        // Schedule injected panic cleanly, then run inside frame_guard.
        let ack = dispatch_ui(
            &mut app,
            &ctx,
            "ui.injectPanic",
            &json!({ "confirm": true, "reason": "phase3 end-to-end check" }),
            None,
        )
        .expect("schedule injected panic");
        assert_eq!(ack["scheduled"], true);

        app.run_guarded_frame(&ctx, |a| {
            a.maybe_trigger_fault_injection();
        });

        assert!(!app.show_export_dialog);
        assert_eq!(app.consecutive_frame_panics, 1);
        assert!(app
            .crash_banner
            .as_deref()
            .is_some_and(|b| b.contains("phase3 end-to-end check")));
        assert!(crash::recovery_path().is_some_and(|p| p.is_file()));
        let crash_log =
            std::fs::read_to_string(crash::log_path().expect("crash log")).expect("read log");
        assert!(crash_log.contains("phase3 end-to-end check"), "{crash_log}");
        let desktop_log = std::fs::read_to_string(crash::desktop_log_path().expect("desktop log"))
            .expect("read desktop log");
        assert!(desktop_log.contains("FRAME_PANIC"), "{desktop_log}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
