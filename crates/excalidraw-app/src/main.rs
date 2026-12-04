mod interaction;
mod panels;

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui;
use excalidraw_core::text::is_valid_text_container;
use excalidraw_core::zindex::ZOrderAction;
use excalidraw_core::{serialize_scene, MAX_ZOOM, MIN_ZOOM};
use excalidraw_render::{
    export_to_png_bytes, export_to_svg_string, extract_png_excalidraw_metadata,
    extract_svg_excalidraw_metadata, ExportConfig, InteractiveOverlay, Renderer,
    DEFAULT_EXPORT_PADDING,
};
use interaction::{now_ms, EditorController, Interaction, Tool};

const SAMPLE_SCENE_JSON: &str =
    include_str!("../../excalidraw-core/tests/sample_scene.excalidraw");

struct ExcalidrawDesktopApp {
    ctrl: EditorController,
    renderer: Renderer,
    canvas_texture: Option<egui::TextureHandle>,
    initial_file: Option<PathBuf>,
    initialized_viewport: bool,
    last_click_time: Option<f64>,
    last_click_pos: Option<egui::Pos2>,
    show_export_dialog: bool,
    export_background: bool,
    export_dark_mode: bool,
    export_embed_scene: bool,
    export_scale: f64,
    show_properties: bool,
    show_library: bool,
    stroke_palette_open: bool,
    bg_palette_open: bool,
    library_thumbs: HashMap<(String, bool), egui::TextureHandle>,
    last_dark_mode: Option<bool>,
}

impl ExcalidrawDesktopApp {
    fn new(initial_file: Option<PathBuf>) -> Self {
        Self {
            ctrl: EditorController::new(),
            renderer: Renderer::new(),
            canvas_texture: None,
            initial_file,
            initialized_viewport: false,
            last_click_time: None,
            last_click_pos: None,
            show_export_dialog: false,
            export_background: true,
            export_dark_mode: false,
            export_embed_scene: true,
            export_scale: 1.0,
            show_properties: true,
            show_library: false,
            stroke_palette_open: false,
            bg_palette_open: false,
            library_thumbs: HashMap::new(),
            last_dark_mode: None,
        }
    }

    fn load_scene_from_path(&mut self, path: &std::path::Path, viewport_w: f32, viewport_h: f32) {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let json_res: Result<String, String> = match ext.as_str() {
            "png" => std::fs::read(path)
                .map_err(|e| format!("Read failed: {e}"))
                .and_then(|bytes| {
                    extract_png_excalidraw_metadata(&bytes)
                        .ok_or_else(|| "PNG does not contain embedded Excalidraw scene".to_string())
                }),
            "svg" => std::fs::read_to_string(path)
                .map_err(|e| format!("Read failed: {e}"))
                .and_then(|svg| {
                    extract_svg_excalidraw_metadata(&svg)
                        .ok_or_else(|| "SVG does not contain embedded Excalidraw scene".to_string())
                }),
            _ => std::fs::read_to_string(path).map_err(|e| format!("Read failed: {e}")),
        };
        match json_res {
            Ok(json) => match self.ctrl.load_scene_str(&json, viewport_w, viewport_h) {
                Ok(()) => {
                    self.export_dark_mode = self.ctrl.scene.dark_mode;
                    self.ctrl.status_message = Some(format!("Opened {}", path.display()));
                }
                Err(e) => {
                    self.ctrl.status_message = Some(format!("Invalid Excalidraw data: {e}"));
                }
            },
            Err(err) => {
                self.ctrl.status_message = Some(err);
            }
        }
    }

    fn load_initial_if_needed(&mut self, viewport_w: f32, viewport_h: f32) {
        if self.initialized_viewport {
            return;
        }
        self.initialized_viewport = true;
        if let Some(path) = self.initial_file.clone() {
            self.load_scene_from_path(&path, viewport_w, viewport_h);
        } else {
            let _ = self
                .ctrl
                .load_scene_str(SAMPLE_SCENE_JSON, viewport_w, viewport_h);
            self.export_dark_mode = self.ctrl.scene.dark_mode;
            self.ctrl.status_message = Some("Loaded sample_scene.excalidraw".to_string());
        }
    }

    fn open_file_dialog(&mut self, viewport_w: f32, viewport_h: f32) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Excalidraw / Embedded Image", &["excalidraw", "json", "png", "svg"])
            .pick_file()
        {
            self.load_scene_from_path(&path, viewport_w, viewport_h);
        }
    }

    fn open_image_dialog(&mut self, viewport_w: f32, viewport_h: f32) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
            .pick_file()
        {
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("png")
                .to_ascii_lowercase();
            let mime = match ext.as_str() {
                "jpg" | "jpeg" => "image/jpeg",
                "webp" => "image/webp",
                "gif" => "image/gif",
                "bmp" => "image/bmp",
                _ => "image/png",
            };
            match std::fs::read(&path) {
                Ok(bytes) => {
                    if let Err(err) = self
                        .ctrl
                        .insert_image_bytes(mime, &bytes, viewport_w, viewport_h)
                    {
                        self.ctrl.status_message = Some(format!("Image error: {err}"));
                    } else {
                        self.ctrl.status_message = Some(format!("Inserted {}", path.display()));
                    }
                }
                Err(e) => {
                    self.ctrl.status_message = Some(format!("Failed to read image: {e}"));
                }
            }
        }
    }

    fn save_file_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Excalidraw", &["excalidraw"])
            .set_file_name("drawing.excalidraw")
            .save_file()
        {
            let json = serialize_scene(&self.ctrl.scene);
            match std::fs::write(&path, json) {
                Ok(()) => {
                    self.ctrl.status_message = Some(format!("Saved {}", path.display()));
                }
                Err(e) => {
                    self.ctrl.status_message = Some(format!("Save failed: {e}"));
                }
            }
        }
    }

    fn current_export_config(&self) -> ExportConfig {
        ExportConfig {
            export_background: self.export_background,
            export_with_dark_mode: self.export_dark_mode,
            export_embed_scene: self.export_embed_scene,
            export_scale: self.export_scale,
            padding: DEFAULT_EXPORT_PADDING,
        }
    }

    fn export_png_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("PNG Image", &["png"])
            .set_file_name("drawing.excalidraw.png")
            .save_file()
        {
            let cfg = self.current_export_config();
            match export_to_png_bytes(&self.ctrl.scene, &cfg) {
                Ok(bytes) => match std::fs::write(&path, bytes) {
                    Ok(()) => {
                        self.ctrl.status_message = Some(format!("Exported PNG {}", path.display()));
                    }
                    Err(e) => {
                        self.ctrl.status_message = Some(format!("PNG write failed: {e}"));
                    }
                },
                Err(e) => {
                    self.ctrl.status_message = Some(format!("PNG export failed: {e}"));
                }
            }
        }
    }

    fn export_svg_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("SVG Image", &["svg"])
            .set_file_name("drawing.excalidraw.svg")
            .save_file()
        {
            let cfg = self.current_export_config();
            match export_to_svg_string(&self.ctrl.scene, &cfg) {
                Ok(svg) => match std::fs::write(&path, svg) {
                    Ok(()) => {
                        self.ctrl.status_message = Some(format!("Exported SVG {}", path.display()));
                    }
                    Err(e) => {
                        self.ctrl.status_message = Some(format!("SVG write failed: {e}"));
                    }
                },
                Err(e) => {
                    self.ctrl.status_message = Some(format!("SVG export failed: {e}"));
                }
            }
        }
    }

    fn open_library_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Excalidraw Library", &["excalidrawlib", "json"])
            .pick_file()
        {
            match std::fs::read_to_string(&path) {
                Ok(json) => match self.ctrl.load_library_str(&json) {
                    Ok(added) => {
                        self.ctrl.status_message = Some(format!("Added {added} library item(s)"));
                    }
                    Err(e) => {
                        self.ctrl.status_message = Some(format!("Library error: {e}"));
                    }
                },
                Err(e) => {
                    self.ctrl.status_message = Some(format!("Failed to read library: {e}"));
                }
            }
        }
    }

    fn save_library_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Excalidraw Library", &["excalidrawlib"])
            .set_file_name("library.excalidrawlib")
            .save_file()
        {
            let json = self.ctrl.save_library_str();
            match std::fs::write(&path, json) {
                Ok(()) => {
                    self.ctrl.status_message = Some(format!("Saved library {}", path.display()));
                }
                Err(e) => {
                    self.ctrl.status_message = Some(format!("Library save failed: {e}"));
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, viewport_w: f32, viewport_h: f32) {
        if self.ctrl.editing_text.is_some() {
            let (esc, commit) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Escape),
                    (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::Enter),
                )
            });
            if esc || commit {
                self.ctrl.commit_text_edit();
            }
            return;
        }
        if self.ctrl.editing_frame.is_some() {
            let commit = ctx.input(|i| {
                i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter)
            });
            if commit {
                self.ctrl.commit_frame_edit();
            }
            return;
        }

        let open_image_shortcut = ctx.input(|i| {
            !(i.modifiers.ctrl || i.modifiers.command || i.modifiers.alt)
                && i.key_pressed(egui::Key::Num9)
        });
        if open_image_shortcut {
            self.open_image_dialog(viewport_w, viewport_h);
        }

        let mut copy_to_os_clipboard: Option<String> = None;
        let mut paste_from_event: Option<String> = None;
        let mut paste_fallback_requested = false;

        ctx.input(|i| {
            let cmd = i.modifiers.ctrl || i.modifiers.command;
            let shift = i.modifiers.shift;
            let alt = i.modifiers.alt;

            if cmd && !shift && i.key_pressed(egui::Key::Z) {
                self.ctrl.undo();
            }
            if (cmd && shift && i.key_pressed(egui::Key::Z)) || (cmd && i.key_pressed(egui::Key::Y))
            {
                self.ctrl.redo();
            }
            if cmd && i.key_pressed(egui::Key::D) {
                self.ctrl.duplicate_selected(10.0, 10.0);
            }
            for ev in &i.events {
                match ev {
                    egui::Event::Copy => {
                        if let Some(json) = self.ctrl.copy_selected() {
                            copy_to_os_clipboard = Some(json);
                        }
                    }
                    egui::Event::Cut => {
                        if let Some(json) = self.ctrl.cut_selected() {
                            copy_to_os_clipboard = Some(json);
                        }
                    }
                    egui::Event::Paste(text) => {
                        paste_from_event = Some(text.clone());
                    }
                    _ => {}
                }
            }
            if cmd && i.key_pressed(egui::Key::C) && copy_to_os_clipboard.is_none() {
                copy_to_os_clipboard = self.ctrl.copy_selected();
            }
            if cmd && i.key_pressed(egui::Key::X) && copy_to_os_clipboard.is_none() {
                copy_to_os_clipboard = self.ctrl.cut_selected();
            }
            if cmd && i.key_pressed(egui::Key::V) && paste_from_event.is_none() {
                paste_fallback_requested = true;
            }

            if cmd && i.key_pressed(egui::Key::A) {
                self.ctrl.scene.select_all();
            }
            if cmd && !shift && i.key_pressed(egui::Key::G) {
                self.ctrl.group_selected();
            }
            if cmd && shift && i.key_pressed(egui::Key::G) {
                self.ctrl.ungroup_selected();
            }
            if cmd && i.key_pressed(egui::Key::OpenBracket) {
                let act = if shift {
                    ZOrderAction::SendToBack
                } else {
                    ZOrderAction::SendBackward
                };
                self.ctrl.zindex_action(act);
            }
            if cmd && i.key_pressed(egui::Key::CloseBracket) {
                let act = if shift {
                    ZOrderAction::BringToFront
                } else {
                    ZOrderAction::BringForward
                };
                self.ctrl.zindex_action(act);
            }
            if cmd && i.key_pressed(egui::Key::Num0) {
                self.ctrl.scene.camera.zoom = 1.0;
            }
            if cmd && (i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) {
                self.ctrl
                    .scene
                    .camera
                    .zoom_at(1.1, (viewport_w / 2.0, viewport_h / 2.0));
            }
            if cmd && i.key_pressed(egui::Key::Minus) {
                self.ctrl
                    .scene
                    .camera
                    .zoom_at(1.0 / 1.1, (viewport_w / 2.0, viewport_h / 2.0));
            }
            if shift && i.key_pressed(egui::Key::Num1) {
                if let Some(b) = self.ctrl.scene.content_bounds() {
                    self.ctrl.scene.camera.zoom_to_rect(b, viewport_w, viewport_h);
                }
            }
            if alt && shift && i.key_pressed(egui::Key::D) {
                self.ctrl.scene.dark_mode = !self.ctrl.scene.dark_mode;
            }
            if cmd && i.key_pressed(egui::Key::Quote) {
                self.ctrl.scene.toggle_grid_mode();
            }
            if !cmd && alt && i.key_pressed(egui::Key::S) {
                self.ctrl.scene.toggle_objects_snap_mode();
            }
            if !cmd && !alt {
                let mut nx = 0.0;
                let mut ny = 0.0;
                if i.key_pressed(egui::Key::ArrowLeft) {
                    nx -= 1.0;
                }
                if i.key_pressed(egui::Key::ArrowRight) {
                    nx += 1.0;
                }
                if i.key_pressed(egui::Key::ArrowUp) {
                    ny -= 1.0;
                }
                if i.key_pressed(egui::Key::ArrowDown) {
                    ny += 1.0;
                }
                if nx != 0.0 || ny != 0.0 {
                    self.ctrl.nudge_selected(nx, ny, shift);
                }
            }
            if i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace) {
                self.ctrl.delete_selected();
            }
            if i.key_pressed(egui::Key::Enter) {
                if matches!(self.ctrl.interaction, Interaction::CreatingLinear { .. }) {
                    self.ctrl.finish_linear_creation();
                } else if self.ctrl.editing_linear_id.is_some() {
                    self.ctrl.editing_linear_id = None;
                } else {
                    let sel_cid = {
                        let sel = self.ctrl.scene.selected_elements();
                        if sel.len() == 1 && is_valid_text_container(sel[0]) {
                            Some(sel[0].id.clone())
                        } else {
                            None
                        }
                    };
                    if let Some(cid) = sel_cid {
                        self.ctrl.open_bound_text_editor_for_container(&cid);
                    }
                }
            }
            if i.key_pressed(egui::Key::Escape) {
                self.ctrl.finish_linear_creation();
                self.ctrl.snap_lines.clear();
                if self.ctrl.editing_linear_id.is_some() {
                    self.ctrl.editing_linear_id = None;
                } else if self.ctrl.scene.editing_group_id.is_some() {
                    self.ctrl.scene.editing_group_id = None;
                } else {
                    self.ctrl.scene.clear_selection();
                }
                self.ctrl.active_tool = Tool::Selection;
            }
            if !cmd && !alt {
                if i.key_pressed(egui::Key::V) || i.key_pressed(egui::Key::Num1) {
                    self.ctrl.active_tool = Tool::Selection;
                } else if i.key_pressed(egui::Key::H) {
                    self.ctrl.active_tool = Tool::Hand;
                } else if i.key_pressed(egui::Key::R) || i.key_pressed(egui::Key::Num2) {
                    self.ctrl.active_tool = Tool::Rectangle;
                } else if i.key_pressed(egui::Key::D) || i.key_pressed(egui::Key::Num3) {
                    self.ctrl.active_tool = Tool::Diamond;
                } else if i.key_pressed(egui::Key::O) || i.key_pressed(egui::Key::Num4) {
                    self.ctrl.active_tool = Tool::Ellipse;
                } else if i.key_pressed(egui::Key::A) || i.key_pressed(egui::Key::Num5) {
                    self.ctrl.active_tool = Tool::Arrow;
                } else if i.key_pressed(egui::Key::L) || i.key_pressed(egui::Key::Num6) {
                    self.ctrl.active_tool = Tool::Line;
                } else if i.key_pressed(egui::Key::P) || i.key_pressed(egui::Key::Num7) {
                    self.ctrl.active_tool = Tool::Freedraw;
                } else if i.key_pressed(egui::Key::T) || i.key_pressed(egui::Key::Num8) {
                    self.ctrl.active_tool = Tool::Text;
                } else if i.key_pressed(egui::Key::F) {
                    self.ctrl.active_tool = Tool::Frame;
                } else if i.key_pressed(egui::Key::E) || i.key_pressed(egui::Key::Num0) {
                    self.ctrl.active_tool = Tool::Eraser;
                } else if i.key_pressed(egui::Key::K) {
                    self.ctrl.active_tool = Tool::Laser;
                } else if i.key_pressed(egui::Key::Q) {
                    self.ctrl.tool_locked = !self.ctrl.tool_locked;
                }
            }
        });

        if let Some(txt) = copy_to_os_clipboard {
            ctx.copy_text(txt);
        }
        let paste_target = ctx
            .input(|i| i.pointer.hover_pos())
            .map(|p| self.ctrl.scene.camera.screen_to_scene(p.x, p.y))
            .or_else(|| {
                Some(
                    self.ctrl
                        .scene
                        .camera
                        .screen_to_scene(viewport_w / 2.0, viewport_h / 2.0),
                )
            });
        if let Some(pasted) = paste_from_event {
            self.ctrl.paste_text(&pasted, paste_target);
        } else if paste_fallback_requested {
            if let Some(cached) = self.ctrl.clipboard_text.clone() {
                self.ctrl.paste_text(&cached, paste_target);
            }
        }
    }
}

impl eframe::App for ExcalidrawDesktopApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let screen_rect = ctx.screen_rect();
        let viewport_w = screen_rect.width().max(1.0);
        let viewport_h = screen_rect.height().max(1.0);
        let dpr = ctx.pixels_per_point().max(1.0);

        self.load_initial_if_needed(viewport_w, viewport_h);

        // File dialog shortcuts handled outside ctx.input closure
        let (open_pressed, save_pressed, export_pressed) = ctx.input(|i| {
            let cmd = i.modifiers.ctrl || i.modifiers.command;
            (
                cmd && i.key_pressed(egui::Key::O),
                cmd && i.key_pressed(egui::Key::S),
                cmd && i.modifiers.shift && i.key_pressed(egui::Key::E),
            )
        });
        if open_pressed {
            self.open_file_dialog(viewport_w, viewport_h);
        }
        if save_pressed {
            self.save_file_dialog();
        }
        if export_pressed {
            self.export_dark_mode = self.ctrl.scene.dark_mode;
            self.show_export_dialog = !self.show_export_dialog;
        }
        self.handle_shortcuts(ctx, viewport_w, viewport_h);

        if self.last_dark_mode != Some(self.ctrl.scene.dark_mode) {
            ctx.set_visuals(if self.ctrl.scene.dark_mode {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            });
            self.last_dark_mode = Some(self.ctrl.scene.dark_mode);
        }

        let (laser_trails, eraser_trail, trails_animating) =
            self.ctrl.tick_trails(now_ms() as f64);
        if trails_animating {
            ctx.request_repaint();
        }

        // Central canvas panel
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());

                let (space_held, shift, ctrl, alt, middle_down, scroll_delta, zoom_delta, hover_pos, primary_down, primary_released) =
                    ctx.input(|i| {
                        (
                            i.key_down(egui::Key::Space),
                            i.modifiers.shift,
                            i.modifiers.ctrl || i.modifiers.command,
                            i.modifiers.alt,
                            i.pointer.button_down(egui::PointerButton::Middle),
                            i.raw_scroll_delta,
                            i.zoom_delta(),
                            i.pointer.hover_pos(),
                            i.pointer.primary_pressed() || i.pointer.button_pressed(egui::PointerButton::Middle),
                            i.pointer.primary_released() || i.pointer.button_released(egui::PointerButton::Middle),
                        )
                    });

                // Zoom / pan from wheel or trackpad
                if response.hovered() {
                    if let Some(pos) = hover_pos {
                        let local = (pos.x - rect.min.x, pos.y - rect.min.y);
                        if (zoom_delta - 1.0).abs() > 1e-4 {
                            self.ctrl.scene.camera.zoom_at(zoom_delta as f64, local);
                        } else if scroll_delta != egui::Vec2::ZERO {
                            if ctrl {
                                let factor = (1.0 + scroll_delta.y as f64 * 0.002).clamp(0.5, 2.0);
                                self.ctrl.scene.camera.zoom_at(factor, local);
                            } else {
                                let dx = if shift && scroll_delta.x == 0.0 {
                                    scroll_delta.y
                                } else {
                                    scroll_delta.x
                                };
                                let dy = if shift && scroll_delta.x == 0.0 {
                                    0.0
                                } else {
                                    scroll_delta.y
                                };
                                self.ctrl.scene.camera.scroll_x +=
                                    dx as f64 / self.ctrl.scene.camera.zoom;
                                self.ctrl.scene.camera.scroll_y +=
                                    dy as f64 / self.ctrl.scene.camera.zoom;
                            }
                        }
                    }
                }

                if primary_down && response.hovered() {
                    if let Some(pos) = hover_pos {
                        let local = (pos.x - rect.min.x, pos.y - rect.min.y);
                        let now = ctx.input(|i| i.time);
                        let is_dbl = self.last_click_time.is_some_and(|t| now - t < 0.4)
                            && self
                                .last_click_pos
                                .is_some_and(|p| p.distance(pos) < 6.0);
                        self.last_click_time = Some(now);
                        self.last_click_pos = Some(pos);

                        if is_dbl && !middle_down && !space_held {
                            self.ctrl.pointer_double_click(local);
                        } else {
                            self.ctrl
                                .pointer_down(local, space_held || middle_down, shift, ctrl);
                        }
                    }
                }

                if response.hovered()
                    || !matches!(self.ctrl.interaction, interaction::Interaction::None)
                {
                    if let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) {
                        let local = (pos.x - rect.min.x, pos.y - rect.min.y);
                        self.ctrl.pointer_moved_with_mods(local, shift, alt, ctrl);
                    }
                }

                if primary_released && !matches!(self.ctrl.interaction, interaction::Interaction::None)
                {
                    self.ctrl.pointer_up();
                }

                // Render via excalidraw-render (cached static layer + live interactive overlay)
                let overlay = InteractiveOverlay {
                    marquee: self.ctrl.marquee_bounds(),
                    editing_linear_element_id: self.ctrl.editing_linear_id.clone(),
                    highlighted_binding_target_ids: self.ctrl.suggested_binding_target_ids.clone(),
                    snap_lines: self.ctrl.snap_lines.clone(),
                    frame_to_highlight_id: self.ctrl.frame_to_highlight_id.clone(),
                    elements_pending_erasure: self.ctrl.eraser_state.elements_to_erase.clone(),
                    laser_trails,
                    eraser_trail,
                };
                if let Some(pm) = self
                    .renderer
                    .render(&self.ctrl.scene, &overlay, rect.width(), rect.height(), dpr)
                {
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [pm.width() as usize, pm.height() as usize],
                        pm.data(),
                    );
                    let tex = self.canvas_texture.get_or_insert_with(|| {
                        ctx.load_texture(
                            "excalidraw_canvas",
                            image.clone(),
                            egui::TextureOptions::NEAREST,
                        )
                    });
                    tex.set(image, egui::TextureOptions::NEAREST);
                    ui.painter().image(
                        tex.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                }
            });

        // Floating Top Toolbar Island
        egui::Area::new(egui::Id::new("top_toolbar"))
            .anchor(egui::Align2::CENTER_TOP, [0.0, 12.0])
            .show(ctx, |ui| {
                egui::Frame::window(ui.style())
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("Open").clicked() {
                                self.open_file_dialog(viewport_w, viewport_h);
                            }
                            if ui.button("Save").clicked() {
                                self.save_file_dialog();
                            }
                            if ui.button("Export").clicked() {
                                self.export_dark_mode = self.ctrl.scene.dark_mode;
                                self.show_export_dialog = !self.show_export_dialog;
                            }
                            ui.separator();
                            for (tool, label) in [
                                (Tool::Hand, "Hand (H)"),
                                (Tool::Selection, "Select (V)"),
                                (Tool::Rectangle, "Rect (R)"),
                                (Tool::Diamond, "Diamond (D)"),
                                (Tool::Ellipse, "Ellipse (O)"),
                                (Tool::Arrow, "Arrow (A)"),
                                (Tool::Line, "Line (L)"),
                                (Tool::Freedraw, "Draw (P)"),
                                (Tool::Text, "Text (T)"),
                                (Tool::Frame, "Frame (F)"),
                                (Tool::Eraser, "Eraser (E)"),
                                (Tool::Laser, "Laser (K)"),
                            ] {
                                if ui
                                    .selectable_label(self.ctrl.active_tool == tool, label)
                                    .clicked()
                                {
                                    self.ctrl.active_tool = tool;
                                }
                            }
                            if ui.button("Image (9)").clicked() {
                                self.open_image_dialog(viewport_w, viewport_h);
                            }
                            ui.separator();
                            if ui
                                .selectable_label(self.show_properties, "Props")
                                .clicked()
                            {
                                self.show_properties = !self.show_properties;
                            }
                            if ui
                                .selectable_label(self.show_library, "Library")
                                .clicked()
                            {
                                self.show_library = !self.show_library;
                            }
                            if ui
                                .selectable_label(self.ctrl.tool_locked, "Lock (Q)")
                                .clicked()
                            {
                                self.ctrl.tool_locked = !self.ctrl.tool_locked;
                            }
                            if ui
                                .add_enabled(self.ctrl.history.can_undo(), egui::Button::new("Undo"))
                                .clicked()
                            {
                                self.ctrl.undo();
                            }
                            if ui
                                .add_enabled(self.ctrl.history.can_redo(), egui::Button::new("Redo"))
                                .clicked()
                            {
                                self.ctrl.redo();
                            }
                            if ui
                                .add_enabled(
                                    !self.ctrl.scene.selected_element_ids.is_empty(),
                                    egui::Button::new("Dup"),
                                )
                                .clicked()
                            {
                                self.ctrl.duplicate_selected(10.0, 10.0);
                            }
                            if ui.button("Group").clicked() {
                                self.ctrl.group_selected();
                            }
                            if ui.button("Ungroup").clicked() {
                                self.ctrl.ungroup_selected();
                            }
                            if ui.button("Back").clicked() {
                                self.ctrl.zindex_action(ZOrderAction::SendBackward);
                            }
                            if ui.button("Front").clicked() {
                                self.ctrl.zindex_action(ZOrderAction::BringForward);
                            }
                            ui.separator();
                            if ui
                                .selectable_label(self.ctrl.scene.grid_mode_enabled, "Grid")
                                .clicked()
                            {
                                self.ctrl.scene.toggle_grid_mode();
                            }
                            if ui
                                .selectable_label(
                                    self.ctrl.scene.objects_snap_mode_enabled,
                                    "Snap (Alt+S)",
                                )
                                .clicked()
                            {
                                self.ctrl.scene.toggle_objects_snap_mode();
                            }
                            if ui
                                .selectable_label(self.ctrl.scene.dark_mode, "Dark")
                                .clicked()
                            {
                                self.ctrl.scene.dark_mode = !self.ctrl.scene.dark_mode;
                            }
                        });
                    });
            });

        // Contextual Arrow / Label sub-bar below top toolbar when relevant
        let contextual_sel = {
            let sel = self.ctrl.scene.selected_elements();
            if sel.len() == 1 {
                Some((
                    sel[0].id.clone(),
                    sel[0].is_linear(),
                    sel[0].is_arrow(),
                    sel[0].is_elbow_arrow(),
                    sel[0].roundness.is_some(),
                    is_valid_text_container(sel[0]),
                    sel[0].start_arrowhead.clone(),
                    sel[0].end_arrowhead.clone(),
                ))
            } else {
                None
            }
        };
        if self.ctrl.active_tool == Tool::Arrow || contextual_sel.is_some() {
            egui::Area::new(egui::Id::new("context_toolbar"))
                .anchor(egui::Align2::CENTER_TOP, [0.0, 56.0])
                .show(ctx, |ui| {
                    egui::Frame::window(ui.style())
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if self.ctrl.active_tool == Tool::Arrow {
                                    ui.checkbox(&mut self.ctrl.default_arrow_elbowed, "Elbowed Arrow");
                                }
                                if let Some((
                                    sel_id,
                                    is_linear,
                                    is_arrow,
                                    is_elbow,
                                    is_curved,
                                    is_container,
                                    start_ah,
                                    end_ah,
                                )) = contextual_sel
                                {
                                    if is_linear {
                                        if ui
                                            .selectable_label(!is_elbow && !is_curved, "Sharp")
                                            .clicked()
                                        {
                                            self.ctrl.set_selected_arrow_style("sharp");
                                        }
                                        if ui
                                            .selectable_label(!is_elbow && is_curved, "Curved")
                                            .clicked()
                                        {
                                            self.ctrl.set_selected_arrow_style("curved");
                                        }
                                        if is_arrow
                                            && ui.selectable_label(is_elbow, "Elbow").clicked()
                                        {
                                            self.ctrl.set_selected_arrow_style("elbow");
                                        }
                                        if !is_elbow {
                                            let editing = self.ctrl.editing_linear_id.as_deref()
                                                == Some(sel_id.as_str());
                                            if ui.selectable_label(editing, "Edit Pts").clicked() {
                                                self.ctrl.editing_linear_id =
                                                    if editing { None } else { Some(sel_id.clone()) };
                                            }
                                        }
                                        ui.separator();
                                        let sh = start_ah.as_deref().unwrap_or("none");
                                        let eh = end_ah.as_deref().unwrap_or("none");
                                        if ui.button(format!("Start: {sh}")).clicked() {
                                            self.ctrl.toggle_selected_arrowhead(true);
                                        }
                                        if ui.button(format!("End: {eh}")).clicked() {
                                            self.ctrl.toggle_selected_arrowhead(false);
                                        }
                                    }
                                    if is_container {
                                        if is_linear {
                                            ui.separator();
                                        }
                                        if ui.button("Label (Enter)").clicked() {
                                            self.ctrl.open_bound_text_editor_for_container(&sel_id);
                                        }
                                    }
                                }
                            });
                        });
                });
        }

        // Bottom-left Zoom & Cache Telemetry Island
        egui::Area::new(egui::Id::new("bottom_status"))
            .anchor(egui::Align2::LEFT_BOTTOM, [12.0, -12.0])
            .show(ctx, |ui| {
                egui::Frame::window(ui.style())
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("-").clicked() {
                                self.ctrl
                                    .scene
                                    .camera
                                    .zoom_at(1.0 / 1.1, (viewport_w / 2.0, viewport_h / 2.0));
                            }
                            let zoom_pct = (self.ctrl.scene.camera.zoom * 100.0).round() as i32;
                            if ui.button(format!("{zoom_pct}%")).clicked() {
                                self.ctrl.scene.camera.zoom =
                                    1.0f64.clamp(MIN_ZOOM, MAX_ZOOM);
                            }
                            if ui.button("+").clicked() {
                                self.ctrl
                                    .scene
                                    .camera
                                    .zoom_at(1.1, (viewport_w / 2.0, viewport_h / 2.0));
                            }
                            if ui.button("Fit").clicked() {
                                if let Some(b) = self.ctrl.scene.content_bounds() {
                                    self.ctrl.scene.camera.zoom_to_rect(b, viewport_w, viewport_h);
                                }
                            }
                            ui.separator();
                            ui.label(format!(
                                "sel: {} | static renders: {} | cache hits: {}",
                                self.ctrl.scene.selected_element_ids.len(),
                                self.renderer.static_render_count,
                                self.renderer.static_cache_hits
                            ));
                            if let Some(msg) = &self.ctrl.status_message {
                                ui.separator();
                                ui.label(msg);
                            }
                        });
                    });
            });

        // Left Properties Inspector & Right Library Drawer
        if self.show_properties {
            panels::render_properties_panel(
                ctx,
                &mut self.ctrl,
                &mut self.stroke_palette_open,
                &mut self.bg_palette_open,
            );
        }
        if self.show_library {
            let act = panels::render_library_panel(ctx, &self.ctrl, &mut self.library_thumbs);
            if act.open_library {
                self.open_library_dialog();
            }
            if act.save_library {
                self.save_library_dialog();
            }
            if act.add_selection {
                if let Err(err) = self.ctrl.add_selection_to_library() {
                    self.ctrl.status_message = Some(err);
                }
            }
            if let Some(id) = act.insert_id {
                self.ctrl.insert_library_item(&id, viewport_w, viewport_h);
            }
            if let Some(id) = act.delete_id {
                self.ctrl.delete_library_item(&id);
            }
        }

        // Inline Frame Name editor when double-clicking a frame title
        if let Some(fstate) = self.ctrl.editing_frame.clone() {
            if let Some(frame) = self
                .ctrl
                .scene
                .elements
                .iter()
                .find(|e| e.id == fstate.frame_id)
                .cloned()
            {
                let (sx, sy) = self.ctrl.scene.camera.scene_to_screen(frame.x, frame.y);
                let mut buf = fstate.buffer;
                let mut changed = false;
                egui::Area::new(egui::Id::new("inline_frame_editor"))
                    .fixed_pos([sx, (sy - 26.0).max(4.0)])
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        egui::Frame::window(ui.style())
                            .corner_radius(4.0)
                            .inner_margin(egui::Margin::same(2))
                            .show(ui, |ui| {
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut buf)
                                        .desired_width((frame.width as f32 * self.ctrl.scene.camera.zoom as f32).clamp(120.0, 260.0)),
                                );
                                resp.request_focus();
                                if resp.changed() {
                                    changed = true;
                                }
                            });
                    });
                if changed {
                    self.ctrl.update_frame_edit(buf);
                }
            }
        }

        // Floating inline text editor when editing/creating a text element
        if let Some(state) = self.ctrl.editing_text.clone() {
            if let Some(el) = self
                .ctrl
                .scene
                .elements
                .iter()
                .find(|e| e.id == state.element_id)
                .cloned()
            {
                let (sx, sy) = self.ctrl.scene.camera.scene_to_screen(el.x, el.y);
                let px_size = (el.font_size.unwrap_or(20.0) * self.ctrl.scene.camera.zoom)
                    .clamp(10.0, 96.0) as f32;
                let mut buf = state.buffer;
                let mut changed = false;
                egui::Area::new(egui::Id::new("inline_text_editor"))
                    .fixed_pos([sx, sy])
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        egui::Frame::window(ui.style())
                            .corner_radius(4.0)
                            .inner_margin(egui::Margin::same(4))
                            .show(ui, |ui| {
                                let resp = ui.add(
                                    egui::TextEdit::multiline(&mut buf)
                                        .font(egui::FontId::proportional(px_size))
                                        .desired_width((el.width as f32 * self.ctrl.scene.camera.zoom as f32).max(160.0))
                                        .desired_rows(2),
                                );
                                resp.request_focus();
                                if resp.changed() {
                                    changed = true;
                                }
                            });
                    });
                if changed {
                    self.ctrl.update_text_edit(buf);
                }
            }
        }

        // Export Image modal window (PNG & SVG with Background, Dark mode, Embed scene, Scale)
        if self.show_export_dialog {
            let mut open = self.show_export_dialog;
            let mut trig_png = false;
            let mut trig_svg = false;
            egui::Window::new("Export Image (Ctrl+Shift+E)")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.checkbox(&mut self.export_background, "With background");
                    ui.checkbox(&mut self.export_dark_mode, "Dark mode");
                    ui.checkbox(&mut self.export_embed_scene, "Embed scene (.excalidraw metadata)");
                    ui.horizontal(|ui| {
                        ui.label("Scale:");
                        for s in [1.0, 2.0, 3.0] {
                            let active = (self.export_scale - s).abs() < 1e-3;
                            if ui.selectable_label(active, format!("{s:.0}x")).clicked() {
                                self.export_scale = s;
                            }
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Export PNG...").clicked() {
                            trig_png = true;
                        }
                        if ui.button("Export SVG...").clicked() {
                            trig_svg = true;
                        }
                    });
                });
            self.show_export_dialog = open;
            if trig_png {
                self.export_png_dialog();
            }
            if trig_svg {
                self.export_svg_dialog();
            }
        }
    }
}

fn run_headless_render(input_path: &str, output_path: &str) -> Result<(), String> {
    let json = std::fs::read_to_string(input_path).map_err(|e| format!("read {input_path}: {e}"))?;
    let mut ctrl = EditorController::new();
    ctrl.load_scene_str(&json, 1280.0, 800.0)?;
    let mut renderer = Renderer::new();
    let pm = renderer
        .render(&ctrl.scene, &InteractiveOverlay::default(), 1280.0, 800.0, 1.0)
        .ok_or_else(|| "render failed".to_string())?;
    pm.save_png(output_path)
        .map_err(|e| format!("save_png {output_path}: {e}"))?;
    println!(
        "Rendered {} elements from {} -> {} (static_renders={}, cache_hits={})",
        ctrl.scene.elements.len(),
        input_path,
        output_path,
        renderer.static_render_count,
        renderer.static_cache_hits
    );
    Ok(())
}

fn parse_export_flags(flags: &[String], dark_default: bool) -> ExportConfig {
    let mut cfg = ExportConfig {
        export_background: true,
        export_with_dark_mode: dark_default,
        export_embed_scene: false,
        export_scale: 1.0,
        padding: DEFAULT_EXPORT_PADDING,
    };
    for f in flags {
        match f.as_str() {
            "--dark" => cfg.export_with_dark_mode = true,
            "--transparent" => cfg.export_background = false,
            "--embed" => cfg.export_embed_scene = true,
            s if s.starts_with("--scale=") => {
                if let Ok(v) = s.trim_start_matches("--scale=").parse::<f64>() {
                    cfg.export_scale = v.clamp(0.25, 8.0);
                }
            }
            _ => {}
        }
    }
    cfg
}

fn run_headless_export(kind: &str, input_path: &str, output_path: &str, flags: &[String]) -> Result<(), String> {
    let json = std::fs::read_to_string(input_path).map_err(|e| format!("read {input_path}: {e}"))?;
    let mut ctrl = EditorController::new();
    ctrl.load_scene_str(&json, 1280.0, 800.0)?;
    let cfg = parse_export_flags(flags, ctrl.scene.dark_mode);
    match kind {
        "png" => {
            let bytes = export_to_png_bytes(&ctrl.scene, &cfg)?;
            std::fs::write(output_path, &bytes).map_err(|e| format!("write {output_path}: {e}"))?;
            println!("Exported PNG ({} bytes) -> {}", bytes.len(), output_path);
        }
        "svg" => {
            let svg = export_to_svg_string(&ctrl.scene, &cfg)?;
            std::fs::write(output_path, &svg).map_err(|e| format!("write {output_path}: {e}"))?;
            println!("Exported SVG ({} bytes) -> {}", svg.len(), output_path);
        }
        _ => return Err(format!("Unknown export format: {kind}")),
    }
    Ok(())
}

fn main() -> eframe::Result<()> {
    env_logger::init();
    let args: Vec<String> = std::env::args().collect();
    if let Some(cmd) = args.get(1).map(String::as_str) {
        if cmd == "--render" {
            let input = args.get(2).map(String::as_str).unwrap_or("");
            let output = args.get(3).map(String::as_str).unwrap_or("out.png");
            if let Err(e) = run_headless_render(input, output) {
                eprintln!("{e}");
                std::process::exit(1);
            }
            return Ok(());
        } else if cmd == "--export-png" || cmd == "--export-svg" {
            let input = args.get(2).map(String::as_str).unwrap_or("");
            let output = args.get(3).map(String::as_str).unwrap_or("");
            let kind = if cmd == "--export-png" { "png" } else { "svg" };
            if let Err(e) = run_headless_export(kind, input, output, &args[4..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
            return Ok(());
        }
    }

    let initial_file = args.get(1).map(PathBuf::from);
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("Excalidraw (Pure Rust)"),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "Excalidraw (Pure Rust)",
        native_options,
        Box::new(|_cc| Ok(Box::new(ExcalidrawDesktopApp::new(initial_file)))),
    )
}
