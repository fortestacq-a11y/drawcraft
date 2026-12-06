//! Headless backend: hosts an in-process `drawcraft_engine::Session` and CPU-renders via `drawcraft-render`.

use base64::Engine as _;
use drawcraft_engine::file_access;
use drawcraft_engine::inspect::{element_by_id_json, scene_json, InspectOptions};
use drawcraft_engine::params::{boolean, f64_of, num, str_opt};
use drawcraft_engine::{all_commands, Session};
use drawcraft_render::{export_to_png_bytes, ExportConfig};
use serde_json::{json, Value};

use crate::backend::Backend;

pub struct Headless {
    pub session: Session,
}

impl Default for Headless {
    fn default() -> Self {
        Self::new()
    }
}

impl Headless {
    pub fn new() -> Self {
        Self {
            session: Session::new(),
        }
    }

    pub fn with_session(session: Session) -> Self {
        Self { session }
    }

    fn pointer(&mut self, p: &Value) -> Result<Value, String> {
        let zoom = self.session.ctrl.scene.camera.zoom.max(1e-6);
        let (sx, sy) = match (num(p, "sx"), num(p, "sy")) {
            (Some(sx), Some(sy)) => (sx as f32, sy as f32),
            _ => {
                let x = num(p, "x").ok_or("pass x, y (scene coordinates) or sx, sy (screen)")?;
                let y = num(p, "y").ok_or("pass x, y (scene coordinates) or sx, sy (screen)")?;
                self.session.ctrl.scene.camera.scene_to_screen(x, y)
            }
        };
        let shift = boolean(p, "shift").unwrap_or(false);
        let alt = boolean(p, "alt").unwrap_or(false);
        let ctrl_mod = boolean(p, "cmd").unwrap_or(false) || boolean(p, "ctrl").unwrap_or(false);
        let kind = str_opt(p, "kind").unwrap_or("click");

        match kind {
            "down" => {
                self.session
                    .ctrl
                    .pointer_down((sx, sy), shift, alt, ctrl_mod);
            }
            "move" | "hover" => {
                self.session
                    .ctrl
                    .pointer_moved_with_mods((sx, sy), shift, alt, ctrl_mod);
            }
            "up" => {
                self.session.ctrl.pointer_up();
            }
            "double" | "doubleclick" | "dblclick" => {
                self.session.ctrl.pointer_double_click((sx, sy));
            }
            "click" => {
                self.session
                    .ctrl
                    .pointer_down((sx, sy), shift, alt, ctrl_mod);
                self.session.ctrl.pointer_up();
            }
            "drag" => {
                let to = p
                    .get("to")
                    .and_then(Value::as_array)
                    .ok_or("drag needs `to: [x, y]`")?;
                let tx = to
                    .first()
                    .and_then(f64_of)
                    .ok_or("bad `to`: expected [x, y]")?;
                let ty = to
                    .get(1)
                    .and_then(f64_of)
                    .ok_or("bad `to`: expected [x, y]")?;
                let (tsx, tsy) = if p.get("sx").is_some() && p.get("sy").is_some() {
                    (tx as f32, ty as f32)
                } else {
                    self.session.ctrl.scene.camera.scene_to_screen(tx, ty)
                };
                let steps = p
                    .get("steps")
                    .and_then(Value::as_u64)
                    .unwrap_or(8)
                    .clamp(1, 200);
                self.session
                    .ctrl
                    .pointer_down((sx, sy), shift, alt, ctrl_mod);
                for i in 1..=steps {
                    let t = i as f32 / steps as f32;
                    self.session.ctrl.pointer_moved_with_mods(
                        (sx + (tsx - sx) * t, sy + (tsy - sy) * t),
                        shift,
                        alt,
                        ctrl_mod,
                    );
                }
                self.session.ctrl.pointer_up();
            }
            other => {
                return Err(format!(
                    "unknown pointer kind `{other}` (down|move|up|click|double|hover|drag)"
                ))
            }
        }
        let mut sel: Vec<&String> = self
            .session
            .ctrl
            .scene
            .selected_element_ids
            .iter()
            .collect();
        sel.sort();
        Ok(json!({
            "selection": sel,
            "tool": Session::tool_name(self.session.ctrl.active_tool),
            "zoom": zoom,
        }))
    }

    fn key(&mut self, p: &Value) -> Result<Value, String> {
        let key = str_opt(p, "key").ok_or("`key` is required")?;
        let shift = boolean(p, "shift").unwrap_or(false);
        let cmd = boolean(p, "cmd").unwrap_or(false) || boolean(p, "ctrl").unwrap_or(false);
        let alt = boolean(p, "alt").unwrap_or(false);

        if cmd {
            match key.to_ascii_lowercase().as_str() {
                "z" if shift => return self.session.execute("edit.redo", &json!({})),
                "z" => return self.session.execute("edit.undo", &json!({})),
                "a" => return self.session.execute("select.all", &json!({})),
                "d" => return self.session.execute("element.duplicate", &json!({})),
                "g" if shift => return self.session.execute("group.ungroup", &json!({})),
                "g" => return self.session.execute("group.create", &json!({})),
                _ => {}
            }
        }
        match key {
            "Escape" => return self.session.execute("select.none", &json!({})),
            "Delete" | "Backspace" => return self.session.execute("element.delete", &json!({})),
            "ArrowLeft" => {
                return self
                    .session
                    .execute("edit.nudge", &json!({"dx": -1, "dy": 0, "big": shift}))
            }
            "ArrowRight" => {
                return self
                    .session
                    .execute("edit.nudge", &json!({"dx": 1, "dy": 0, "big": shift}))
            }
            "ArrowUp" => {
                return self
                    .session
                    .execute("edit.nudge", &json!({"dx": 0, "dy": -1, "big": shift}))
            }
            "ArrowDown" => {
                return self
                    .session
                    .execute("edit.nudge", &json!({"dx": 0, "dy": 1, "big": shift}))
            }
            "1" if !cmd && !alt => {
                return self
                    .session
                    .execute("tool.set", &json!({"tool": "selection"}))
            }
            "2" if !cmd && !alt => {
                return self
                    .session
                    .execute("tool.set", &json!({"tool": "rectangle"}))
            }
            "3" if !cmd && !alt => {
                return self
                    .session
                    .execute("tool.set", &json!({"tool": "diamond"}))
            }
            "4" if !cmd && !alt => {
                return self
                    .session
                    .execute("tool.set", &json!({"tool": "ellipse"}))
            }
            "5" if !cmd && !alt => {
                return self.session.execute("tool.set", &json!({"tool": "arrow"}))
            }
            "6" if !cmd && !alt => {
                return self.session.execute("tool.set", &json!({"tool": "line"}))
            }
            "7" if !cmd && !alt => {
                return self
                    .session
                    .execute("tool.set", &json!({"tool": "freedraw"}))
            }
            "8" if !cmd && !alt => {
                return self.session.execute("tool.set", &json!({"tool": "text"}))
            }
            "0" if !cmd && !alt => {
                return self.session.execute("tool.set", &json!({"tool": "eraser"}))
            }
            "h" | "H" if !cmd && !alt => {
                return self.session.execute("tool.set", &json!({"tool": "hand"}))
            }
            "f" | "F" if !cmd && !alt => {
                return self.session.execute("tool.set", &json!({"tool": "frame"}))
            }
            "k" | "K" if !cmd && !alt => {
                return self.session.execute("tool.set", &json!({"tool": "laser"}))
            }
            _ => {}
        }
        Err(format!("no shortcut for `{key}` with these modifiers"))
    }

    fn render_to(&mut self, p: &Value) -> Result<Value, String> {
        let scale = num(p, "scale").unwrap_or(1.0);
        let bg = boolean(p, "background").unwrap_or(true);
        let dm = boolean(p, "darkMode");
        let bytes = self.render_png(scale, bg, dm)?;
        let (w, h) = crate::png_size(&bytes).unwrap_or((0, 0));
        match str_opt(p, "path") {
            Some(path) => {
                file_access::write(path, &bytes)?;
                Ok(json!({ "path": path, "width": w, "height": h, "bytes": bytes.len() }))
            }
            None => Ok(json!({
                "format": "png",
                "width": w,
                "height": h,
                "data": base64::engine::general_purpose::STANDARD.encode(&bytes),
            })),
        }
    }

    fn inspect_ui(&self) -> Value {
        json!({
            "backend": "headless",
            "tool": Session::tool_name(self.session.ctrl.active_tool),
            "toolLocked": self.session.ctrl.tool_locked,
            "darkMode": self.session.ctrl.scene.dark_mode,
            "gridModeEnabled": self.session.ctrl.scene.grid_mode_enabled,
            "objectsSnapModeEnabled": self.session.ctrl.scene.objects_snap_mode_enabled,
            "camera": {
                "scrollX": self.session.ctrl.scene.camera.scroll_x,
                "scrollY": self.session.ctrl.scene.camera.scroll_y,
                "zoom": self.session.ctrl.scene.camera.zoom,
            },
            "statusMessage": self.session.ctrl.status_message,
        })
    }
}

impl Backend for Headless {
    fn call(&mut self, method: &str, p: Value) -> Result<Value, String> {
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
                self.session.execute(cmd, &params)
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
                let opts = InspectOptions::parse(&p)?;
                Ok(scene_json(&self.session, &opts))
            }
            "node.get" => {
                let id = str_opt(&p, "id").ok_or("`id` required (an element id)")?;
                let opts = InspectOptions::parse(&p)?;
                element_by_id_json(&self.session.ctrl.scene, id, &opts)
            }
            "ui.inspect" => Ok(self.inspect_ui()),
            "ui.pointer" => self.pointer(&p),
            "ui.key" => self.key(&p),
            "ui.type" => {
                let text = str_opt(&p, "text").ok_or("`text` required")?;
                if self.session.ctrl.editing_text.is_some() {
                    let mut buf = self
                        .session
                        .ctrl
                        .editing_text
                        .as_ref()
                        .map(|t| t.buffer.clone())
                        .unwrap_or_default();
                    buf.push_str(text);
                    self.session.ctrl.update_text_edit(buf);
                    Ok(json!({ "ok": true }))
                } else {
                    Err("not editing text: double-click a text/shape element first".into())
                }
            }
            "ui.render" => self.render_to(&p),
            "ui.screenshot" => {
                let bytes = self.screenshot_png()?;
                let (w, h) = crate::png_size(&bytes).unwrap_or((0, 0));
                match str_opt(&p, "path") {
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
            }
            "agent.folders" => self.agent_folders(),
            "app.quit" => Ok(json!({ "ok": true })),
            other => Err(format!("unknown method `{other}`")),
        }
    }

    fn has_ui(&self) -> bool {
        false
    }

    fn describe(&self) -> String {
        "headless (in-process DrawCraft engine; no window)".into()
    }

    fn render_png(
        &mut self,
        scale: f64,
        background: bool,
        dark_mode: Option<bool>,
    ) -> Result<Vec<u8>, String> {
        let mut cfg = ExportConfig::from_scene(&self.session.ctrl.scene);
        cfg.export_scale = if scale.is_finite() && scale > 0.0 {
            scale.clamp(0.1, 16.0)
        } else {
            1.0
        };
        cfg.export_background = background;
        if let Some(dm) = dark_mode {
            cfg.export_with_dark_mode = dm;
        }
        export_to_png_bytes(&self.session.ctrl.scene, &cfg)
    }

    fn screenshot_png(&mut self) -> Result<Vec<u8>, String> {
        let scale = if let Some(b) = self.session.ctrl.scene.content_bounds() {
            let side = (b[2] - b[0]).max(b[3] - b[1]).max(1.0);
            (1600.0 / side).min(2.0)
        } else {
            1.0
        };
        self.render_png(scale, true, None)
    }

    fn agent_folders(&mut self) -> Result<Value, String> {
        Ok(file_access::folders_answer(
            file_access::current().as_deref(),
        ))
    }
}
