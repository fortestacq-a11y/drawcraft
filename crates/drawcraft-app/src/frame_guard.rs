//! Per-frame panic guard around `DrawCraftDesktopApp::update`.
//!
//! If any panel, modal, or canvas gesture panics mid-frame, the guard catches the unwind,
//! snapshots the open scene atomically to `recovery.drawcraft`, resets transient UI modals and
//! active pointer interaction, and displays a dismissible banner pointing to the crash log.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use drawcraft_core::try_serialize_scene;
use eframe::egui::{self, CornerRadius, Margin, Sense, Stroke};

use crate::crash;
use crate::interaction::Interaction;
use crate::theme::ThemePalette;
use crate::DrawCraftDesktopApp;

const MAX_PANICKING_FRAMES: u32 = 3;

impl DrawCraftDesktopApp {
    /// Deliberate test/verification fault injection scheduled via `ui.injectPanic`.
    // Required for the intentional fault-injection verification command; never reachable otherwise.
    #[allow(clippy::panic)]
    pub(crate) fn maybe_trigger_fault_injection(&mut self) {
        if let Some(reason) = self.pending_fault_injection.take() {
            crash::log_desktop("WARN", &format!("triggering injected UI fault: {reason}"));
            panic!("injected UI fault: {reason}");
        }
    }

    /// Run `f` inside `catch_unwind`; on panic, recover state and snapshot unsaved work.
    pub(crate) fn run_guarded_frame(
        &mut self,
        ctx: &egui::Context,
        f: impl FnOnce(&mut DrawCraftDesktopApp),
    ) {
        let res = catch_unwind(AssertUnwindSafe(|| f(self)));
        match res {
            Ok(()) => {
                self.consecutive_frame_panics = 0;
            }
            Err(payload) => {
                let msg = payload
                    .downcast_ref::<&str>()
                    .map(|s| (*s).to_string())
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .or_else(crash::take_last)
                    .unwrap_or_else(|| "internal UI error".to_string());
                self.after_frame_panic(ctx, &msg);
            }
        }
    }

    fn after_frame_panic(&mut self, ctx: &egui::Context, message: &str) {
        crash::log_desktop("FRAME_PANIC", message);
        self.consecutive_frame_panics = self.consecutive_frame_panics.saturating_add(1);
        let saved_recovery = self.autosave_recovery();

        // Reset transient UI state so the next frame cannot get trapped in the crashing widget.
        self.ctrl.interaction = Interaction::None;
        self.command_palette.open = false;
        self.show_export_dialog = false;
        self.show_menu_popover = false;
        self.show_shortcuts_dialog = false;
        self.show_about_dialog = false;
        self.color_picker.eyedropper_target = None;
        if let Some(pending) = self.pending_screenshot.take() {
            pending.state.cancel_if_open();
            let _ = pending.reply.send(crate::control::ControlReply {
                id: pending.id,
                result: Err("frame panicked before screenshot could be captured".to_string()),
            });
        }

        if self.consecutive_frame_panics >= MAX_PANICKING_FRAMES {
            crash::record(&format!(
                "Aborting after {MAX_PANICKING_FRAMES} consecutive panicking frames: {message}"
            ));
            std::panic::resume_unwind(Box::new(message.to_string()));
        }

        let log_hint = crash::log_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "stderr".to_string());
        let recovery_hint = if saved_recovery {
            " Unsaved work was backed up to recovery.drawcraft."
        } else {
            ""
        };
        self.crash_banner = Some(format!(
            "Recovered from an error: {message}.{recovery_hint} Log: {log_hint}"
        ));
        ctx.request_repaint();
    }

    /// Atomically write the current scene to `recovery.drawcraft` inside the log/state dir.
    pub(crate) fn autosave_recovery(&self) -> bool {
        let Some(path) = crash::recovery_path() else {
            return false;
        };
        write_scene_atomic(&self.ctrl.scene, &path)
    }

    /// Render a dismissible recovery banner if a frame panic or startup fallback occurred.
    pub(crate) fn render_crash_banner(&mut self, ctx: &egui::Context, palette: &ThemePalette) {
        let Some(msg) = self.crash_banner.clone() else {
            return;
        };
        let mut dismiss = false;
        egui::Area::new(egui::Id::unique("drawcraft_crash_banner"))
            .anchor(egui::Align2::LEFT_BOTTOM, [14.0, -54.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame {
                    inner_margin: Margin::symmetric(12, 8),
                    corner_radius: CornerRadius::same(crate::theme::RADIUS_PANEL),
                    fill: palette.island,
                    stroke: Stroke::new(crate::theme::BORDER_WIDTH, palette.danger),
                    shadow: palette.island_shadow(),
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.set_max_width(520.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(&msg)
                                .size(crate::theme::FONT_BODY)
                                .color(palette.text),
                        );
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("Dismiss")
                                        .size(crate::theme::FONT_CAPTION)
                                        .color(palette.btn_text),
                                )
                                .sense(Sense::click()),
                            )
                            .clicked()
                        {
                            dismiss = true;
                        }
                    });
                });
            });
        if dismiss {
            self.crash_banner = None;
        }
    }
}

fn write_scene_atomic(scene: &drawcraft_core::Scene, dest: &Path) -> bool {
    if let Some(parent) = dest.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    let Ok(json) = try_serialize_scene(scene) else {
        return false;
    };
    let tmp = dest.with_extension("drawcraft.tmp");
    if std::fs::write(&tmp, json.as_bytes()).is_err() {
        return false;
    }
    std::fs::rename(&tmp, dest).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_guard_catches_panic_resets_modals_and_saves_recovery() {
        let _guard = crash::TEST_LOG_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir =
            std::env::temp_dir().join(format!("drawcraft-frame-guard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        crash::install(Some(dir.clone()));

        let ctx = egui::Context::default();
        let mut app = DrawCraftDesktopApp::new(None, None, None);
        let (tx, _rx) = std::sync::mpsc::channel();
        app.pending_screenshot = Some(crate::control::PendingScreenshot {
            id: serde_json::json!(1),
            path: None,
            reply: tx,
            state: crate::control::RequestGate::new(),
            roots: None,
            captured: std::sync::Arc::new(std::sync::Mutex::new(None)),
        });
        app.command_palette.open = true;
        app.show_export_dialog = true;

        app.run_guarded_frame(&ctx, |_| {
            panic!("simulated UI panel panic");
        });

        assert!(app.pending_screenshot.is_none());
        assert!(!app.command_palette.open);
        assert!(!app.show_export_dialog);
        assert_eq!(app.consecutive_frame_panics, 1);
        assert!(app
            .crash_banner
            .as_deref()
            .is_some_and(|b| b.contains("simulated UI panel panic")));
        assert!(crash::recovery_path().is_some_and(|p| p.is_file()));

        // A clean frame resets the consecutive panic counter.
        app.run_guarded_frame(&ctx, |_| {});
        assert_eq!(app.consecutive_frame_panics, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
