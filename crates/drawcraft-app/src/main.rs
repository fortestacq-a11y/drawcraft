mod command_palette;
mod icons;
mod interaction;
mod panels;
mod theme;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use command_palette::{render_command_palette, CommandPaletteState, PaletteAction};
use eframe::egui::{self, Color32, CornerRadius, FontId, Margin, Sense, Stroke};
use drawcraft_core::text::{
    get_line_height, get_line_height_in_px, get_line_width, is_valid_text_container,
    normalize_text, DEFAULT_FONT_FAMILY, DEFAULT_FONT_SIZE,
};
use drawcraft_core::zindex::ZOrderAction;
use drawcraft_core::{serialize_scene, MAX_ZOOM, MIN_ZOOM};
use drawcraft_render::{
    export_to_png_bytes, export_to_svg_string, extract_png_scene_metadata,
    extract_svg_scene_metadata, ExportConfig, InteractiveOverlay, Renderer,
    DEFAULT_EXPORT_PADDING,
};
use icons::{icon_tile_button, seg_button, tool_dock_button, IconCache, IconId};
use interaction::{now_ms, EditorController, Interaction, Tool};
use panels::{ColorPickerState, ColorTarget};
use theme::{ThemePalette, UiMetrics, TITLE_BAR_HEIGHT};

const SAMPLE_SCENE_JSON: &str =
    include_str!("../../drawcraft-core/tests/sample_scene.drawcraft");
const APP_ICON_256_PNG: &[u8] = include_bytes!("../assets/app_icon_256.png");

fn load_app_icon_data() -> egui::IconData {
    let decoded = image::load_from_memory(APP_ICON_256_PNG)
        .expect("embedded app_icon_256.png is valid PNG")
        .into_rgba8();
    let (width, height) = decoded.dimensions();
    egui::IconData {
        rgba: decoded.into_raw(),
        width,
        height,
    }
}

struct DrawCraftDesktopApp {
    ctrl: EditorController,
    renderer: Renderer,
    canvas_texture: Option<egui::TextureHandle>,
    last_canvas_rgba: Option<(u32, u32, Vec<u8>)>,
    initial_file: Option<PathBuf>,
    current_file_path: Option<PathBuf>,
    saved_static_revision: u64,
    last_synced_title: Option<String>,
    text_cursor_id: Option<String>,
    text_cursor_pos: usize,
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
    show_menu_popover: bool,
    show_shortcuts_dialog: bool,
    color_picker: ColorPickerState,
    library_thumbs: HashMap<(String, bool), egui::TextureHandle>,
    export_preview_tex: Option<((bool, bool, u64), egui::TextureHandle)>,
    app_logo_tex: Option<egui::TextureHandle>,
    icons: IconCache,
    command_palette: CommandPaletteState,
    last_dark_mode: Option<bool>,
}

impl DrawCraftDesktopApp {
    fn new(initial_file: Option<PathBuf>) -> Self {
        Self {
            ctrl: EditorController::new(),
            renderer: Renderer::new(),
            canvas_texture: None,
            last_canvas_rgba: None,
            initial_file,
            current_file_path: None,
            saved_static_revision: 0,
            last_synced_title: None,
            text_cursor_id: None,
            text_cursor_pos: 0,
            initialized_viewport: false,
            last_click_time: None,
            last_click_pos: None,
            show_export_dialog: false,
            export_background: true,
            export_dark_mode: false,
            export_embed_scene: true,
            export_scale: 2.0,
            show_properties: true,
            show_library: false,
            show_menu_popover: false,
            show_shortcuts_dialog: false,
            color_picker: ColorPickerState::default(),
            library_thumbs: HashMap::new(),
            export_preview_tex: None,
            app_logo_tex: None,
            icons: IconCache::default(),
            command_palette: CommandPaletteState::default(),
            last_dark_mode: None,
        }
    }

    fn app_logo_texture(&mut self, ctx: &egui::Context) -> &egui::TextureHandle {
        self.app_logo_tex.get_or_insert_with(|| {
            let icon = load_app_icon_data();
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            );
            ctx.load_texture("drawcraft_app_logo", img, egui::TextureOptions::LINEAR)
        })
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
                    extract_png_scene_metadata(&bytes)
                        .ok_or_else(|| "PNG does not contain embedded DrawCraft scene".to_string())
                }),
            "svg" => std::fs::read_to_string(path)
                .map_err(|e| format!("Read failed: {e}"))
                .and_then(|svg| {
                    extract_svg_scene_metadata(&svg)
                        .ok_or_else(|| "SVG does not contain embedded DrawCraft scene".to_string())
                }),
            _ => std::fs::read_to_string(path).map_err(|e| format!("Read failed: {e}")),
        };
        match json_res {
            Ok(json) => match self.ctrl.load_scene_str(&json, viewport_w, viewport_h) {
                Ok(()) => {
                    self.export_dark_mode = self.ctrl.scene.dark_mode;
                    self.current_file_path = Some(path.to_path_buf());
                    self.saved_static_revision = self.ctrl.scene.static_revision;
                    self.ctrl.status_message = Some(format!("Opened {}", path.display()));
                }
                Err(e) => {
                    self.ctrl.status_message = Some(format!("Invalid DrawCraft data: {e}"));
                }
            },
            Err(err) => {
                self.ctrl.status_message = Some(err);
            }
        }
    }

    fn display_file_name(&self) -> String {
        self.current_file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| "Untitled".to_string())
    }

    fn has_unsaved_changes(&self) -> bool {
        self.ctrl.scene.static_revision != self.saved_static_revision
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
            self.current_file_path = None;
            self.saved_static_revision = self.ctrl.scene.static_revision;
            self.ctrl.status_message = Some("Loaded sample scene".to_string());
        }
    }

    fn open_file_dialog(&mut self, viewport_w: f32, viewport_h: f32) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "DrawCraft / Excalidraw",
                &["drawcraft", "excalidraw", "json", "png", "svg"],
            )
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

    fn write_scene_to_path(&mut self, path: &std::path::Path) {
        let json = serialize_scene(&self.ctrl.scene);
        match std::fs::write(path, json) {
            Ok(()) => {
                self.current_file_path = Some(path.to_path_buf());
                self.saved_static_revision = self.ctrl.scene.static_revision;
                self.ctrl.status_message = Some(format!("Saved {}", path.display()));
            }
            Err(e) => {
                self.ctrl.status_message = Some(format!("Save failed: {e}"));
            }
        }
    }

    fn save_current_or_dialog(&mut self) {
        if let Some(path) = self.current_file_path.clone() {
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if ext == "drawcraft" || ext == "excalidraw" || ext == "json" {
                self.write_scene_to_path(&path);
                return;
            }
        }
        self.save_file_dialog();
    }

    fn save_file_dialog(&mut self) {
        let default_name = self
            .current_file_path
            .as_ref()
            .and_then(|p| p.file_stem().or_else(|| p.file_name()))
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .map(|stem| format!("{stem}.drawcraft"))
            .unwrap_or_else(|| "drawing.drawcraft".to_string());
        if let Some(mut path) = rfd::FileDialog::new()
            .add_filter("DrawCraft", &["drawcraft"])
            .set_file_name(&default_name)
            .save_file()
        {
            if path.extension().is_none() {
                path.set_extension("drawcraft");
            }
            self.write_scene_to_path(&path);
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
        let default_png = self
            .current_file_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .map(|stem| format!("{stem}.drawcraft.png"))
            .unwrap_or_else(|| "drawing.drawcraft.png".to_string());
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("PNG Image", &["png"])
            .set_file_name(&default_png)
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
        let default_svg = self
            .current_file_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .map(|stem| format!("{stem}.drawcraft.svg"))
            .unwrap_or_else(|| "drawing.drawcraft.svg".to_string());
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("SVG Image", &["svg"])
            .set_file_name(&default_svg)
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
            .add_filter("DrawCraft / Excalidraw Library", &["drawcraftlib", "excalidrawlib", "json"])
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
            .add_filter("DrawCraft Library", &["drawcraftlib"])
            .set_file_name("library.drawcraftlib")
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

    fn execute_palette_action(
        &mut self,
        ctx: &egui::Context,
        action: PaletteAction,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        match action {
            PaletteAction::SelectTool(t) => self.ctrl.active_tool = t,
            PaletteAction::InsertImage => self.open_image_dialog(viewport_w, viewport_h),
            PaletteAction::ToggleToolLock => self.ctrl.tool_locked = !self.ctrl.tool_locked,
            PaletteAction::ToggleDarkMode => self.ctrl.scene.dark_mode = !self.ctrl.scene.dark_mode,
            PaletteAction::ToggleLibrary => self.show_library = !self.show_library,
            PaletteAction::ToggleProperties => self.show_properties = !self.show_properties,
            PaletteAction::ToggleGrid => self.ctrl.scene.toggle_grid_mode(),
            PaletteAction::ToggleSnap => self.ctrl.scene.toggle_objects_snap_mode(),
            PaletteAction::ZoomToFit => {
                if let Some(b) = self.ctrl.scene.content_bounds() {
                    self.ctrl.scene.camera.zoom_to_rect(b, viewport_w, viewport_h);
                }
            }
            PaletteAction::ResetZoom => {
                self.ctrl.scene.camera.zoom = 1.0f64.clamp(MIN_ZOOM, MAX_ZOOM);
            }
            PaletteAction::ZoomIn => {
                self.ctrl
                    .scene
                    .camera
                    .zoom_at(1.1, (viewport_w / 2.0, viewport_h / 2.0));
            }
            PaletteAction::ZoomOut => {
                self.ctrl
                    .scene
                    .camera
                    .zoom_at(1.0 / 1.1, (viewport_w / 2.0, viewport_h / 2.0));
            }
            PaletteAction::Undo => {
                self.ctrl.undo();
            }
            PaletteAction::Redo => {
                self.ctrl.redo();
            }
            PaletteAction::SelectAll => {
                self.ctrl.scene.select_all();
            }
            PaletteAction::Duplicate => {
                self.ctrl.duplicate_selected(10.0, 10.0);
            }
            PaletteAction::Group => {
                self.ctrl.group_selected();
            }
            PaletteAction::Ungroup => {
                self.ctrl.ungroup_selected();
            }
            PaletteAction::ZOrder(act) => {
                self.ctrl.zindex_action(act);
            }
            PaletteAction::DeleteSelected => {
                self.ctrl.delete_selected();
            }
            PaletteAction::ClearCanvas => {
                self.ctrl.scene.select_all();
                self.ctrl.delete_selected();
            }
            PaletteAction::OpenShortcutsHelp => {
                self.show_shortcuts_dialog = true;
            }
            PaletteAction::OpenExportDialog => {
                self.export_dark_mode = self.ctrl.scene.dark_mode;
                self.show_export_dialog = true;
            }
            PaletteAction::SaveScene => self.save_current_or_dialog(),
            PaletteAction::OpenScene => self.open_file_dialog(viewport_w, viewport_h),
            PaletteAction::ExportPngQuick => {
                self.export_dark_mode = self.ctrl.scene.dark_mode;
                self.export_png_dialog();
            }
            PaletteAction::CopyAsSvg => {
                let mut cfg = self.current_export_config();
                cfg.export_with_dark_mode = self.ctrl.scene.dark_mode;
                match export_to_svg_string(&self.ctrl.scene, &cfg) {
                    Ok(svg) => {
                        ctx.copy_text(svg);
                        self.ctrl.status_message = Some("Copied scene as SVG".into());
                    }
                    Err(e) => {
                        self.ctrl.status_message = Some(format!("SVG copy failed: {e}"));
                    }
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, viewport_w: f32, viewport_h: f32) {
        if self.command_palette.open {
            return;
        }
        if self.show_export_dialog || self.show_shortcuts_dialog {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.show_export_dialog = false;
                self.show_shortcuts_dialog = false;
            }
            return;
        }
        if self.show_menu_popover && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.show_menu_popover = false;
            return;
        }
        if self.color_picker.open_target.is_some() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.color_picker.open_target = None;
                self.color_picker.eyedropper_target = None;
                return;
            }
            // Do not hijack single-letter tool shortcuts while typing or picking in color popover
            if !ctx.input(|i| i.modifiers.ctrl || i.modifiers.command || i.modifiers.alt) {
                return;
            }
        }
        if let Some(state) = self.ctrl.editing_text.clone() {
            let commit_or_cancel = ctx.input(|i| {
                i.key_pressed(egui::Key::Escape)
                    || ((i.modifiers.ctrl || i.modifiers.command)
                        && i.key_pressed(egui::Key::Enter))
            });
            if commit_or_cancel {
                self.ctrl.commit_text_edit();
                self.text_cursor_id = None;
                self.text_cursor_pos = 0;
                return;
            }

            if self.text_cursor_id.as_deref() != Some(state.element_id.as_str()) {
                self.text_cursor_id = Some(state.element_id.clone());
                self.text_cursor_pos = state.buffer.chars().count();
            }
            let mut buf = state.buffer;
            let mut cursor = self.text_cursor_pos.min(buf.chars().count());
            let mut buf_changed = false;

            let events = ctx.input(|i| i.events.clone());
            for ev in events {
                match ev {
                    egui::Event::Text(text) => {
                        let cmd = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command || i.modifiers.alt);
                        if !cmd && !text.is_empty() && text.chars().all(|c| !c.is_control()) {
                            let byte_idx = char_to_byte_idx(&buf, cursor);
                            buf.insert_str(byte_idx, &text);
                            cursor += text.chars().count();
                            buf_changed = true;
                        }
                    }
                    egui::Event::Paste(text) => {
                        let clean = text.replace("\r\n", "\n").replace('\r', "\n");
                        if !clean.is_empty() {
                            let byte_idx = char_to_byte_idx(&buf, cursor);
                            buf.insert_str(byte_idx, &clean);
                            cursor += clean.chars().count();
                            buf_changed = true;
                        }
                    }
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        let cmd = modifiers.ctrl || modifiers.command;
                        let char_len = buf.chars().count();
                        match key {
                            egui::Key::Enter if !cmd => {
                                let byte_idx = char_to_byte_idx(&buf, cursor);
                                buf.insert(byte_idx, '\n');
                                cursor += 1;
                                buf_changed = true;
                            }
                            egui::Key::Backspace if cursor > 0 => {
                                let new_cursor = if cmd {
                                    prev_word_char_idx(&buf, cursor)
                                } else {
                                    cursor - 1
                                };
                                let start_b = char_to_byte_idx(&buf, new_cursor);
                                let end_b = char_to_byte_idx(&buf, cursor);
                                buf.replace_range(start_b..end_b, "");
                                cursor = new_cursor;
                                buf_changed = true;
                            }
                            egui::Key::Delete if cursor < char_len => {
                                let start_b = char_to_byte_idx(&buf, cursor);
                                let end_b = char_to_byte_idx(&buf, cursor + 1);
                                buf.replace_range(start_b..end_b, "");
                                buf_changed = true;
                            }
                            egui::Key::ArrowLeft => {
                                cursor = if cmd {
                                    prev_word_char_idx(&buf, cursor)
                                } else {
                                    cursor.saturating_sub(1)
                                };
                            }
                            egui::Key::ArrowRight => {
                                cursor = (cursor + 1).min(char_len);
                            }
                            egui::Key::ArrowUp => {
                                cursor = move_cursor_vertical(&buf, cursor, -1);
                            }
                            egui::Key::ArrowDown => {
                                cursor = move_cursor_vertical(&buf, cursor, 1);
                            }
                            egui::Key::Home => {
                                cursor = line_start_char_idx(&buf, cursor);
                            }
                            egui::Key::End => {
                                cursor = line_end_char_idx(&buf, cursor);
                            }
                            egui::Key::A if cmd => {
                                cursor = char_len;
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }

            self.text_cursor_pos = cursor.min(buf.chars().count());
            if buf_changed {
                self.ctrl.update_text_edit(buf);
            }
            return;
        }
        self.text_cursor_id = None;
        self.text_cursor_pos = 0;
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
            let zoom_in_ev = cmd
                && (i.key_pressed(egui::Key::Plus)
                    || i.key_pressed(egui::Key::Equals)
                    || i.events.iter().any(|e| matches!(e, egui::Event::Text(s) if s == "+" || s == "=")));
            let zoom_out_ev = cmd
                && (i.key_pressed(egui::Key::Minus)
                    || i.events.iter().any(|e| matches!(e, egui::Event::Text(s) if s == "-" || s == "_")));
            let zoom_reset_ev = cmd && i.key_pressed(egui::Key::Num0);
            if zoom_reset_ev {
                self.ctrl.scene.camera.zoom = 1.0f64.clamp(MIN_ZOOM, MAX_ZOOM);
            }
            if zoom_in_ev {
                self.ctrl
                    .scene
                    .camera
                    .zoom_at(1.1, (viewport_w / 2.0, viewport_h / 2.0));
            }
            if zoom_out_ev {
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
                if i.key_pressed(egui::Key::Questionmark)
                    || i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Text(s) if s == "?"))
                {
                    self.show_shortcuts_dialog = !self.show_shortcuts_dialog;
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

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(idx, _)| idx)
        .unwrap_or(s.len())
}

fn prev_word_char_idx(s: &str, cursor: usize) -> usize {
    let chars: Vec<char> = s.chars().take(cursor).collect();
    let mut i = chars.len();
    while i > 0 && chars[i - 1].is_whitespace() {
        i -= 1;
    }
    while i > 0 && !chars[i - 1].is_whitespace() {
        i -= 1;
    }
    i
}

fn line_start_char_idx(s: &str, cursor: usize) -> usize {
    let chars: Vec<char> = s.chars().collect();
    let mut i = cursor.min(chars.len());
    while i > 0 && chars[i - 1] != '\n' {
        i -= 1;
    }
    i
}

fn line_end_char_idx(s: &str, cursor: usize) -> usize {
    let chars: Vec<char> = s.chars().collect();
    let mut i = cursor.min(chars.len());
    while i < chars.len() && chars[i] != '\n' {
        i += 1;
    }
    i
}

fn move_cursor_vertical(s: &str, cursor: usize, delta: isize) -> usize {
    let chars: Vec<char> = s.chars().collect();
    let cur = cursor.min(chars.len());
    let cur_start = line_start_char_idx(s, cur);
    let col = cur - cur_start;

    if delta < 0 {
        if cur_start == 0 {
            return 0;
        }
        let prev_end = cur_start - 1;
        let prev_start = line_start_char_idx(s, prev_end);
        (prev_start + col).min(prev_end)
    } else {
        let cur_end = line_end_char_idx(s, cur);
        if cur_end >= chars.len() {
            return chars.len();
        }
        let next_start = cur_end + 1;
        let next_end = line_end_char_idx(s, next_start);
        (next_start + col).min(next_end)
    }
}

fn draw_in_place_text_caret(
    ui: &egui::Ui,
    ctx: &egui::Context,
    ctrl: &EditorController,
    canvas_rect: egui::Rect,
    cursor_char_pos: usize,
) {
    let Some(state) = &ctrl.editing_text else {
        return;
    };
    let Some(el) = ctrl.scene.elements.iter().find(|e| e.id == state.element_id) else {
        return;
    };

    let ff = el.font_family.unwrap_or(DEFAULT_FONT_FAMILY);
    let fs = el.font_size.unwrap_or(DEFAULT_FONT_SIZE);
    let lh = el.line_height.unwrap_or_else(|| get_line_height(ff));
    let line_height_px = get_line_height_in_px(fs, lh);
    let align = el.text_align.as_deref().unwrap_or("left");

    let raw = state.buffer.replace("\r\n", "\n").replace('\r', "\n");
    let before: String = raw.chars().take(cursor_char_pos).collect();
    let line_idx = before.matches('\n').count();
    let col_prefix = before.rsplit('\n').next().unwrap_or("");
    let norm_full = normalize_text(&raw);
    let full_line = norm_full.split('\n').nth(line_idx).unwrap_or("");
    let full_line_w = get_line_width(full_line, ff, fs);
    let prefix_w = get_line_width(&normalize_text(col_prefix), ff, fs);

    let line_start_x = match align {
        "center" => (el.width - full_line_w) / 2.0,
        "right" => el.width - full_line_w,
        _ => 0.0,
    };

    let mut local_x = el.x + line_start_x + prefix_w;
    let mut local_y = el.y + (line_idx as f64) * line_height_px;
    if el.angle.abs() > 1e-6 {
        let cx = el.x + el.width / 2.0;
        let cy = el.y + el.height / 2.0;
        let (sin_a, cos_a) = el.angle.sin_cos();
        let dx = local_x - cx;
        let dy = local_y - cy;
        local_x = cx + dx * cos_a - dy * sin_a;
        local_y = cy + dx * sin_a + dy * cos_a;
    }

    let (sx, sy) = ctrl.scene.camera.scene_to_screen(local_x, local_y);
    let caret_h = ((line_height_px * ctrl.scene.camera.zoom) as f32).clamp(12.0, 140.0);
    let caret_x = canvas_rect.min.x + sx;
    let caret_y = canvas_rect.min.y + sy;

    let time = ctx.input(|i| i.time);
    ctx.request_repaint_after(std::time::Duration::from_millis(250));
    if (time * 2.0) as u64 % 2 == 0 {
        let color = if ctrl.scene.dark_mode {
            Color32::from_rgb(244, 244, 249)
        } else {
            Color32::from_rgb(30, 30, 36)
        };
        ui.painter().line_segment(
            [
                egui::pos2(caret_x, caret_y + 1.5),
                egui::pos2(caret_x, (caret_y + caret_h - 1.5).max(caret_y + 6.0)),
            ],
            Stroke::new(1.5_f32, color),
        );
    }
}

impl DrawCraftDesktopApp {
    fn render_custom_title_bar(&self, ctx: &egui::Context) -> f32 {
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let file_name = self.display_file_name();
        let dirty = self.has_unsaved_changes();

        // GNOME Adwaita-inspired dark headerbar styling matching the earlier window controls
        let bar_bg = Color32::from_rgb(34, 34, 38);
        let bar_border = Color32::from_rgb(48, 48, 56);
        let title_color = Color32::from_rgb(236, 236, 242);
        let dirty_color = Color32::from_rgb(168, 165, 255);
        let pill_idle = Color32::from_rgb(52, 52, 58);
        let pill_hover = Color32::from_rgb(68, 68, 76);
        let close_hover = Color32::from_rgb(208, 66, 70);
        let icon_col = Color32::from_rgb(236, 236, 242);

        egui::TopBottomPanel::top("custom_title_bar")
            .exact_height(TITLE_BAR_HEIGHT)
            .frame(egui::Frame {
                fill: bar_bg,
                stroke: Stroke::new(1.0_f32, bar_border),
                inner_margin: Margin::ZERO,
                ..Default::default()
            })
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let btn_slot_w = 32.0;
                let right_pad = 10.0;
                let controls_left = (rect.right() - right_pad - btn_slot_w * 3.0).max(rect.left());

                // Allocate empty title strip first so it acts as a full-width window drag handle
                let drag_rect = egui::Rect::from_min_max(
                    rect.min,
                    egui::pos2(controls_left - 4.0, rect.max.y),
                );
                let drag_resp = ui.interact(
                    drag_rect,
                    egui::Id::new("title_bar_drag_strip"),
                    Sense::click_and_drag(),
                );
                if drag_resp.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                } else if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                // Adwaita-style circular window controls on the right (minimize, maximize, close)
                for (idx, kind) in [0u8, 1u8, 2u8].into_iter().enumerate() {
                    let x0 = controls_left + idx as f32 * btn_slot_w;
                    let slot_rect = egui::Rect::from_min_max(
                        egui::pos2(x0, rect.top()),
                        egui::pos2(x0 + btn_slot_w, rect.bottom()),
                    );
                    let resp = ui.interact(
                        slot_rect,
                        egui::Id::new(("title_bar_btn", idx)),
                        Sense::click(),
                    );
                    let c = slot_rect.center();
                    let circle_bg = if resp.hovered() {
                        if kind == 2 {
                            close_hover
                        } else {
                            pill_hover
                        }
                    } else {
                        pill_idle
                    };
                    ui.painter().circle_filled(c, 11.5, circle_bg);
                    let glyph_col = if kind == 2 && resp.hovered() {
                        Color32::WHITE
                    } else {
                        icon_col
                    };
                    match kind {
                        0 => {
                            // Minimize bar
                            ui.painter().line_segment(
                                [egui::pos2(c.x - 4.0, c.y + 2.5), egui::pos2(c.x + 4.0, c.y + 2.5)],
                                Stroke::new(1.5_f32, glyph_col),
                            );
                            if resp.clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                            }
                        }
                        1 => {
                            // Maximize / Restore square
                            if is_maximized {
                                let back = egui::Rect::from_center_size(
                                    egui::pos2(c.x + 1.5, c.y - 1.5),
                                    egui::vec2(6.5, 6.5),
                                );
                                let front = egui::Rect::from_center_size(
                                    egui::pos2(c.x - 1.0, c.y + 1.0),
                                    egui::vec2(6.5, 6.5),
                                );
                                ui.painter().rect_stroke(
                                    back,
                                    CornerRadius::same(1),
                                    Stroke::new(1.2_f32, glyph_col),
                                    egui::StrokeKind::Middle,
                                );
                                ui.painter().rect_filled(front, CornerRadius::same(1), circle_bg);
                                ui.painter().rect_stroke(
                                    front,
                                    CornerRadius::same(1),
                                    Stroke::new(1.2_f32, glyph_col),
                                    egui::StrokeKind::Middle,
                                );
                            } else {
                                let sq = egui::Rect::from_center_size(c, egui::vec2(8.0, 8.0));
                                ui.painter().rect_stroke(
                                    sq,
                                    CornerRadius::same(1),
                                    Stroke::new(1.4_f32, glyph_col),
                                    egui::StrokeKind::Middle,
                                );
                            }
                            if resp.clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                            }
                        }
                        _ => {
                            // Close cross
                            ui.painter().line_segment(
                                [egui::pos2(c.x - 3.6, c.y - 3.6), egui::pos2(c.x + 3.6, c.y + 3.6)],
                                Stroke::new(1.5_f32, glyph_col),
                            );
                            ui.painter().line_segment(
                                [egui::pos2(c.x + 3.6, c.y - 3.6), egui::pos2(c.x - 3.6, c.y + 3.6)],
                                Stroke::new(1.5_f32, glyph_col),
                            );
                            if resp.clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                    }
                }

                // Draw centered filename + optional unsaved dot without blocking buttons or dragging
                let max_center_half_w = ((controls_left - 16.0) - rect.center().x).max(40.0);
                let clip_rect = egui::Rect::from_min_max(
                    egui::pos2((rect.center().x - max_center_half_w).max(rect.left() + 12.0), rect.top()),
                    egui::pos2((rect.center().x + max_center_half_w).min(controls_left - 8.0), rect.bottom()),
                );
                let painter = ui.painter().with_clip_rect(clip_rect);
                if dirty {
                    let full_label = format!("{file_name} •");
                    let galley = painter.layout_no_wrap(
                        full_label,
                        FontId::proportional(13.5),
                        title_color,
                    );
                    let text_pos = egui::pos2(
                        rect.center().x - galley.size().x / 2.0,
                        rect.center().y - galley.size().y / 2.0,
                    );
                    let name_galley = painter.layout_no_wrap(
                        format!("{file_name} "),
                        FontId::proportional(13.5),
                        title_color,
                    );
                    let dot_x = text_pos.x + name_galley.size().x;
                    painter.galley(text_pos, name_galley, title_color);
                    painter.text(
                        egui::pos2(dot_x, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        "•",
                        FontId::proportional(15.0),
                        dirty_color,
                    );
                } else {
                    painter.text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        &file_name,
                        FontId::proportional(13.5),
                        title_color,
                    );
                }
            });

        ctx.available_rect().top()
    }
}

impl eframe::App for DrawCraftDesktopApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Lock UI chrome scale so Ctrl++/Ctrl+-/Ctrl+0 only zoom the canvas, never the UI.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        if (ctx.zoom_factor() - 1.0).abs() > 1e-4 {
            ctx.set_zoom_factor(1.0);
        }
        self.color_picker.opened_or_toggled_this_frame = false;

        let screen_rect = ctx.screen_rect();
        let viewport_w = screen_rect.width().max(1.0);
        let viewport_h = screen_rect.height().max(1.0);
        let dpr = ctx.pixels_per_point().max(1.0);

        self.load_initial_if_needed(viewport_w, viewport_h);

        let window_title = if self.has_unsaved_changes() {
            format!("{} • — DrawCraft", self.display_file_name())
        } else {
            format!("{} — DrawCraft", self.display_file_name())
        };
        if self.last_synced_title.as_deref() != Some(window_title.as_str()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title.clone()));
            self.last_synced_title = Some(window_title);
        }

        // File dialog & Command Palette shortcuts handled outside handle_shortcuts
        let (open_pressed, save_pressed, save_as_pressed, export_pressed, palette_pressed) =
            ctx.input(|i| {
                let cmd = i.modifiers.ctrl || i.modifiers.command;
                let slash_pressed = i.key_pressed(egui::Key::Slash)
                    || i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Text(s) if s == "/"));
                (
                    cmd && i.key_pressed(egui::Key::O),
                    cmd && !i.modifiers.shift && i.key_pressed(egui::Key::S),
                    cmd && i.modifiers.shift && i.key_pressed(egui::Key::S),
                    cmd && i.modifiers.shift && i.key_pressed(egui::Key::E),
                    cmd && !i.modifiers.alt && slash_pressed,
                )
            });
        if palette_pressed {
            self.show_menu_popover = false;
            self.command_palette.toggle();
        }
        if open_pressed && !self.command_palette.open {
            self.open_file_dialog(viewport_w, (viewport_h - TITLE_BAR_HEIGHT).max(1.0));
        }
        if save_as_pressed && !self.command_palette.open {
            self.save_file_dialog();
        } else if save_pressed && !self.command_palette.open {
            self.save_current_or_dialog();
        }
        if export_pressed && !self.command_palette.open {
            self.export_dark_mode = self.ctrl.scene.dark_mode;
            self.show_export_dialog = !self.show_export_dialog;
        }
        self.handle_shortcuts(
            ctx,
            viewport_w,
            (viewport_h - TITLE_BAR_HEIGHT).max(1.0),
        );

        let palette = ThemePalette::for_dark_mode(self.ctrl.scene.dark_mode);
        if self.last_dark_mode != Some(self.ctrl.scene.dark_mode) {
            palette.apply_to_ctx(ctx);
            self.last_dark_mode = Some(self.ctrl.scene.dark_mode);
        }

        let top_offset = self.render_custom_title_bar(ctx);
        let metrics = UiMetrics::compute(viewport_w, top_offset);
        let mut canvas_rect = egui::Rect::from_min_max(
            egui::pos2(0.0, top_offset),
            screen_rect.max,
        );
        if self.color_picker.eyedropper_target.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        }

        let modal_blocking =
            self.command_palette.open || self.show_export_dialog || self.show_shortcuts_dialog;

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
                canvas_rect = rect;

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
                if !modal_blocking && response.hovered() {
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

                if !modal_blocking && primary_down && response.hovered() {
                    self.show_menu_popover = false;
                    if let Some(eye_target) = self.color_picker.eyedropper_target {
                        if let Some(pos) = hover_pos {
                            if let Some((cw, ch, rgba)) = &self.last_canvas_rgba {
                                let px = (((pos.x - rect.min.x) * dpr).round() as isize)
                                    .clamp(0, (*cw as isize - 1).max(0)) as usize;
                                let py = (((pos.y - rect.min.y) * dpr).round() as isize)
                                    .clamp(0, (*ch as isize - 1).max(0)) as usize;
                                let idx = (py * (*cw as usize) + px) * 4;
                                if idx + 3 < rgba.len() {
                                    let hex = format!(
                                        "#{:02x}{:02x}{:02x}",
                                        rgba[idx], rgba[idx + 1], rgba[idx + 2]
                                    );
                                    match eye_target {
                                        ColorTarget::Stroke => {
                                            self.ctrl.update_selected_stroke_color(&hex);
                                        }
                                        ColorTarget::Background => {
                                            self.ctrl.update_selected_background_color(&hex);
                                        }
                                    }
                                    self.color_picker.record_custom_color(&hex);
                                    self.color_picker.sync_from_color(&hex);
                                    self.ctrl.status_message = Some(format!("Sampled {hex}"));
                                }
                            }
                        }
                        self.color_picker.eyedropper_target = None;
                        self.color_picker.opened_or_toggled_this_frame = true;
                    } else if self.color_picker.open_target.is_none() {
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
                }

                if !modal_blocking
                    && self.color_picker.eyedropper_target.is_none()
                    && (response.hovered()
                        || !matches!(self.ctrl.interaction, interaction::Interaction::None))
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

                // Render via drawcraft-render (cached static layer + live interactive overlay)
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
                    self.last_canvas_rgba =
                        Some((pm.width(), pm.height(), pm.data().to_vec()));
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [pm.width() as usize, pm.height() as usize],
                        pm.data(),
                    );
                    let tex = self.canvas_texture.get_or_insert_with(|| {
                        ctx.load_texture(
                            "drawcraft_canvas",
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

                draw_in_place_text_caret(ui, ctx, &self.ctrl, rect, self.text_cursor_pos);
            });

        // 1. Top-Left Island: Menu, Props toggle, Grid toggle, Snap toggle
        let top_btn_h = metrics.top_btn_h;
        let top_icon_sz = metrics.top_icon_size;
        let chrome_s = metrics.chrome_scale;
        egui::Area::new(egui::Id::new("top_left_island"))
            .anchor(egui::Align2::LEFT_TOP, [16.0, metrics.island_top])
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                palette
                    .island_frame(10, Margin::same(6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if icon_tile_button(
                                ui,
                                &mut self.icons,
                                &palette,
                                IconId::Menu,
                                self.show_menu_popover,
                                egui::vec2(top_btn_h, top_btn_h),
                                top_icon_sz,
                                true,
                            )
                            .on_hover_text("Main menu")
                            .clicked()
                            {
                                self.show_menu_popover = !self.show_menu_popover;
                            }
                            if seg_button(
                                ui,
                                &mut self.icons,
                                &palette,
                                None,
                                "Props",
                                self.show_properties,
                                false,
                                egui::vec2((56.0 * chrome_s).round(), top_btn_h),
                            )
                            .on_hover_text("Toggle Properties panel")
                            .clicked()
                            {
                                self.show_properties = !self.show_properties;
                            }
                            if icon_tile_button(
                                ui,
                                &mut self.icons,
                                &palette,
                                IconId::Grid,
                                self.ctrl.scene.grid_mode_enabled,
                                egui::vec2(top_btn_h, top_btn_h),
                                top_icon_sz,
                                false,
                            )
                            .on_hover_text("Toggle grid (Ctrl+')")
                            .clicked()
                            {
                                self.ctrl.scene.toggle_grid_mode();
                            }
                            if seg_button(
                                ui,
                                &mut self.icons,
                                &palette,
                                Some(IconId::Magnet),
                                "Snap",
                                self.ctrl.scene.objects_snap_mode_enabled,
                                false,
                                egui::vec2((68.0 * chrome_s).round(), top_btn_h),
                            )
                            .on_hover_text("Snap to objects (Alt+S)")
                            .clicked()
                            {
                                self.ctrl.scene.toggle_objects_snap_mode();
                            }
                        });
                    });
            });

        // Menu Popover dropdown anchored below Top-Left Menu button
        if self.show_menu_popover {
            let mut close_menu = false;
            let logo_tex_id = self.app_logo_texture(ctx).id();
            egui::Area::new(egui::Id::new("main_menu_popover"))
                .anchor(egui::Align2::LEFT_TOP, [16.0, metrics.panel_top])
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    palette.modal_frame(Margin::same(10)).show(ui, |ui| {
                        ui.set_width(236.0);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            ui.add(egui::Image::new((logo_tex_id, egui::vec2(30.0, 30.0))));
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(
                                    egui::RichText::new("DrawCraft")
                                        .size(15.0)
                                        .strong()
                                        .color(palette.text),
                                );
                                ui.label(
                                    egui::RichText::new("Pure-Rust Whiteboard")
                                        .size(11.0)
                                        .color(palette.muted),
                                );
                            });
                        });
                        ui.add_space(2.0);
                        ui.separator();
                        ui.add_space(2.0);
                        for (icon, label, sc, act) in [
                            (IconId::LoadFolder, "Open scene...", "Ctrl+O", PaletteAction::OpenScene),
                            (IconId::SaveFloppy, "Save scene...", "Ctrl+S", PaletteAction::SaveScene),
                            (IconId::ExportImage, "Export image...", "Ctrl+Shift+E", PaletteAction::OpenExportDialog),
                            (IconId::Search, "Command palette", "Ctrl+/", PaletteAction::OpenShortcutsHelp),
                            (IconId::Bolt, "Keyboard shortcuts", "?", PaletteAction::OpenShortcutsHelp),
                            (
                                if self.ctrl.scene.dark_mode { IconId::Sun } else { IconId::Moon },
                                if self.ctrl.scene.dark_mode { "Light mode" } else { "Dark mode" },
                                "Shift+Alt+D",
                                PaletteAction::ToggleDarkMode,
                            ),
                            (IconId::Trash, "Clear canvas", "", PaletteAction::ClearCanvas),
                        ] {
                            let (rect, resp) =
                                ui.allocate_exact_size(egui::vec2(216.0, 32.0), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(6),
                                    palette.btn_bg,
                                );
                            }
                            self.icons.draw(
                                ui,
                                icon,
                                egui::pos2(rect.left() + 16.0, rect.center().y),
                                15.0,
                                palette.text,
                            );
                            ui.painter().text(
                                egui::pos2(rect.left() + 34.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                label,
                                FontId::proportional(12.5),
                                palette.text,
                            );
                            if !sc.is_empty() {
                                ui.painter().text(
                                    egui::pos2(rect.right() - 8.0, rect.center().y),
                                    egui::Align2::RIGHT_CENTER,
                                    sc,
                                    FontId::proportional(10.5),
                                    palette.muted,
                                );
                            }
                            if resp.clicked() {
                                close_menu = true;
                                if label == "Command palette" {
                                    self.command_palette.open_palette();
                                } else {
                                    self.execute_palette_action(ctx, act, viewport_w, viewport_h);
                                }
                            }
                        }
                    });
                });
            if close_menu {
                self.show_menu_popover = false;
            }
        }

        // 2. Top-Center Floating DrawCraft Tool Dock
        egui::Area::new(egui::Id::new("top_toolbar"))
            .anchor(egui::Align2::CENTER_TOP, [0.0, metrics.island_top])
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                palette
                    .island_frame(12, Margin::same(6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = metrics.tool_gap;
                            if tool_dock_button(
                                ui,
                                &mut self.icons,
                                &palette,
                                if self.ctrl.tool_locked { IconId::Lock } else { IconId::Unlock },
                                "Q",
                                self.ctrl.tool_locked,
                                metrics.tool_btn_size,
                                metrics.tool_icon_size,
                                metrics.tool_hint_size,
                            )
                            .on_hover_text("Keep selected tool active (Q)")
                            .clicked()
                            {
                                self.ctrl.tool_locked = !self.ctrl.tool_locked;
                            }

                            let (div1, _) = ui.allocate_exact_size(
                                egui::vec2(1.0, (metrics.tool_btn_size * 0.62).round()),
                                Sense::hover(),
                            );
                            ui.painter().rect_filled(div1, CornerRadius::ZERO, palette.border);

                            for (tool, icon, hint, tip) in [
                                (Tool::Hand, IconId::Hand, "H", "Hand (panning tool) — H"),
                                (Tool::Selection, IconId::Select, "1", "Selection — V or 1"),
                                (Tool::Rectangle, IconId::Rect, "2", "Rectangle — R or 2"),
                                (Tool::Diamond, IconId::Diamond, "3", "Diamond — D or 3"),
                                (Tool::Ellipse, IconId::Ellipse, "4", "Ellipse — O or 4"),
                                (Tool::Arrow, IconId::Arrow, "5", "Arrow — A or 5"),
                                (Tool::Line, IconId::Line, "6", "Line — L or 6"),
                                (Tool::Freedraw, IconId::Draw, "7", "Draw — P or 7"),
                                (Tool::Text, IconId::Text, "8", "Text — T or 8"),
                            ] {
                                if tool_dock_button(
                                    ui,
                                    &mut self.icons,
                                    &palette,
                                    icon,
                                    hint,
                                    self.ctrl.active_tool == tool,
                                    metrics.tool_btn_size,
                                    metrics.tool_icon_size,
                                    metrics.tool_hint_size,
                                )
                                .on_hover_text(tip)
                                .clicked()
                                {
                                    self.ctrl.active_tool = tool;
                                }
                            }

                            if tool_dock_button(
                                ui,
                                &mut self.icons,
                                &palette,
                                IconId::Image,
                                "9",
                                false,
                                metrics.tool_btn_size,
                                metrics.tool_icon_size,
                                metrics.tool_hint_size,
                            )
                            .on_hover_text("Insert image — 9")
                            .clicked()
                            {
                                self.open_image_dialog(viewport_w, viewport_h);
                            }

                            let (div2, _) = ui.allocate_exact_size(
                                egui::vec2(1.0, (metrics.tool_btn_size * 0.62).round()),
                                Sense::hover(),
                            );
                            ui.painter().rect_filled(div2, CornerRadius::ZERO, palette.border);

                            for (tool, icon, hint, tip) in [
                                (Tool::Frame, IconId::Frame, "F", "Frame tool — F"),
                                (Tool::Eraser, IconId::Eraser, "0", "Eraser — E or 0"),
                                (Tool::Laser, IconId::Laser, "K", "Laser pointer — K"),
                            ] {
                                if tool_dock_button(
                                    ui,
                                    &mut self.icons,
                                    &palette,
                                    icon,
                                    hint,
                                    self.ctrl.active_tool == tool,
                                    metrics.tool_btn_size,
                                    metrics.tool_icon_size,
                                    metrics.tool_hint_size,
                                )
                                .on_hover_text(tip)
                                .clicked()
                                {
                                    self.ctrl.active_tool = tool;
                                }
                            }
                        });
                    });
            });

        // 3. Top-Right Island: Export (primary), Theme toggle (Moon/Sun), Library
        egui::Area::new(egui::Id::new("top_right_island"))
            .anchor(egui::Align2::RIGHT_TOP, [-16.0, metrics.island_top])
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                palette
                    .island_frame(10, Margin::same(6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if seg_button(
                                ui,
                                &mut self.icons,
                                &palette,
                                Some(IconId::ExportImage),
                                "Export",
                                false,
                                true,
                                egui::vec2((82.0 * chrome_s).round(), top_btn_h),
                            )
                            .on_hover_text("Export PNG / SVG (Ctrl+Shift+E)")
                            .clicked()
                            {
                                self.export_dark_mode = self.ctrl.scene.dark_mode;
                                self.show_export_dialog = !self.show_export_dialog;
                            }
                            if icon_tile_button(
                                ui,
                                &mut self.icons,
                                &palette,
                                if self.ctrl.scene.dark_mode { IconId::Sun } else { IconId::Moon },
                                false,
                                egui::vec2(top_btn_h, top_btn_h),
                                top_icon_sz,
                                false,
                            )
                            .on_hover_text("Toggle light/dark theme (Shift+Alt+D)")
                            .clicked()
                            {
                                self.ctrl.scene.dark_mode = !self.ctrl.scene.dark_mode;
                            }
                            if seg_button(
                                ui,
                                &mut self.icons,
                                &palette,
                                Some(IconId::Library),
                                "Library",
                                self.show_library,
                                false,
                                egui::vec2((82.0 * chrome_s).round(), top_btn_h),
                            )
                            .on_hover_text("Toggle Library drawer")
                            .clicked()
                            {
                                self.show_library = !self.show_library;
                            }
                        });
                    });
            });

        // 4. Contextual Arrow / Label sub-bar below top toolbar when relevant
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
                .anchor(egui::Align2::CENTER_TOP, [0.0, metrics.panel_top])
                .order(egui::Order::Middle)
                .show(ctx, |ui| {
                    palette
                        .island_frame(8, Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if self.ctrl.active_tool == Tool::Arrow
                                    && seg_button(
                                        ui,
                                        &mut self.icons,
                                        &palette,
                                        None,
                                        "Elbowed Arrow",
                                        self.ctrl.default_arrow_elbowed,
                                        false,
                                        egui::vec2(96.0, 26.0),
                                    )
                                    .clicked()
                                {
                                    self.ctrl.default_arrow_elbowed =
                                        !self.ctrl.default_arrow_elbowed;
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
                                        if seg_button(
                                            ui,
                                            &mut self.icons,
                                            &palette,
                                            None,
                                            "Sharp",
                                            !is_elbow && !is_curved,
                                            false,
                                            egui::vec2(52.0, 26.0),
                                        )
                                        .clicked()
                                        {
                                            self.ctrl.set_selected_arrow_style("sharp");
                                        }
                                        if seg_button(
                                            ui,
                                            &mut self.icons,
                                            &palette,
                                            None,
                                            "Curved",
                                            !is_elbow && is_curved,
                                            false,
                                            egui::vec2(56.0, 26.0),
                                        )
                                        .clicked()
                                        {
                                            self.ctrl.set_selected_arrow_style("curved");
                                        }
                                        if is_arrow
                                            && seg_button(
                                                ui,
                                                &mut self.icons,
                                                &palette,
                                                None,
                                                "Elbow",
                                                is_elbow,
                                                false,
                                                egui::vec2(52.0, 26.0),
                                            )
                                            .clicked()
                                        {
                                            self.ctrl.set_selected_arrow_style("elbow");
                                        }
                                        if !is_elbow {
                                            let editing = self.ctrl.editing_linear_id.as_deref()
                                                == Some(sel_id.as_str());
                                            if seg_button(
                                                ui,
                                                &mut self.icons,
                                                &palette,
                                                None,
                                                "Edit Pts",
                                                editing,
                                                false,
                                                egui::vec2(62.0, 26.0),
                                            )
                                            .clicked()
                                            {
                                                self.ctrl.editing_linear_id =
                                                    if editing { None } else { Some(sel_id.clone()) };
                                            }
                                        }
                                        let sh = start_ah.as_deref().unwrap_or("none");
                                        let eh = end_ah.as_deref().unwrap_or("none");
                                        if seg_button(
                                            ui,
                                            &mut self.icons,
                                            &palette,
                                            None,
                                            &format!("Start: {sh}"),
                                            false,
                                            false,
                                            egui::vec2(76.0, 26.0),
                                        )
                                        .clicked()
                                        {
                                            self.ctrl.toggle_selected_arrowhead(true);
                                        }
                                        if seg_button(
                                            ui,
                                            &mut self.icons,
                                            &palette,
                                            None,
                                            &format!("End: {eh}"),
                                            false,
                                            false,
                                            egui::vec2(72.0, 26.0),
                                        )
                                        .clicked()
                                        {
                                            self.ctrl.toggle_selected_arrowhead(false);
                                        }
                                    }
                                    if is_container
                                        && seg_button(
                                            ui,
                                            &mut self.icons,
                                            &palette,
                                            None,
                                            "Label (Enter)",
                                            false,
                                            false,
                                            egui::vec2(88.0, 26.0),
                                        )
                                        .clicked()
                                    {
                                        self.ctrl.open_bound_text_editor_for_container(&sel_id);
                                    }
                                }
                            });
                        });
                });
        }

        // 5. Bottom-Left Split Islands: Zoom Controls + Undo/Redo
        let btm_h = metrics.bottom_btn_h;
        let btm_icon_sz = (btm_h * 0.46).round().clamp(14.0, 20.0);
        let zoom_resp = egui::Area::new(egui::Id::new("bottom_zoom_island"))
            .anchor(egui::Align2::LEFT_BOTTOM, [16.0, -16.0])
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                palette
                    .island_frame(10, Margin::same(5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            if icon_tile_button(
                                ui,
                                &mut self.icons,
                                &palette,
                                IconId::ZoomOut,
                                false,
                                egui::vec2(btm_h - 2.0, btm_h),
                                btm_icon_sz,
                                false,
                            )
                            .on_hover_text("Zoom out (Ctrl+-)")
                            .clicked()
                            {
                                self.ctrl
                                    .scene
                                    .camera
                                    .zoom_at(1.0 / 1.1, (viewport_w / 2.0, viewport_h / 2.0));
                            }
                            let zoom_pct = (self.ctrl.scene.camera.zoom * 100.0).round() as i32;
                            if seg_button(
                                ui,
                                &mut self.icons,
                                &palette,
                                None,
                                &format!("{zoom_pct}%"),
                                false,
                                false,
                                egui::vec2((54.0 * chrome_s).round(), btm_h),
                            )
                            .on_hover_text("Reset zoom to 100% (Ctrl+0)")
                            .clicked()
                            {
                                self.ctrl.scene.camera.zoom =
                                    1.0f64.clamp(MIN_ZOOM, MAX_ZOOM);
                            }
                            if icon_tile_button(
                                ui,
                                &mut self.icons,
                                &palette,
                                IconId::ZoomIn,
                                false,
                                egui::vec2(btm_h - 2.0, btm_h),
                                btm_icon_sz,
                                false,
                            )
                            .on_hover_text("Zoom in (Ctrl++)")
                            .clicked()
                            {
                                self.ctrl
                                    .scene
                                    .camera
                                    .zoom_at(1.1, (viewport_w / 2.0, viewport_h / 2.0));
                            }
                            if icon_tile_button(
                                ui,
                                &mut self.icons,
                                &palette,
                                IconId::ZoomReset,
                                false,
                                egui::vec2(btm_h, btm_h),
                                btm_icon_sz,
                                false,
                            )
                            .on_hover_text("Zoom to fit scene (Shift+1)")
                            .clicked()
                            {
                                if let Some(b) = self.ctrl.scene.content_bounds() {
                                    self.ctrl.scene.camera.zoom_to_rect(b, viewport_w, viewport_h);
                                }
                            }
                        });
                    });
            });

        let history_x = (zoom_resp.response.rect.right() + 12.0).max(200.0);
        egui::Area::new(egui::Id::new("bottom_history_island"))
            .anchor(egui::Align2::LEFT_BOTTOM, [history_x, -16.0])
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                palette
                    .island_frame(10, Margin::same(5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.add_enabled_ui(self.ctrl.history.can_undo(), |ui| {
                                if icon_tile_button(
                                    ui,
                                    &mut self.icons,
                                    &palette,
                                    IconId::Undo,
                                    false,
                                    egui::vec2(btm_h, btm_h),
                                    btm_icon_sz,
                                    false,
                                )
                                .on_hover_text("Undo (Ctrl+Z)")
                                .clicked()
                                {
                                    self.ctrl.undo();
                                }
                            });
                            ui.add_enabled_ui(self.ctrl.history.can_redo(), |ui| {
                                if icon_tile_button(
                                    ui,
                                    &mut self.icons,
                                    &palette,
                                    IconId::Redo,
                                    false,
                                    egui::vec2(btm_h, btm_h),
                                    btm_icon_sz,
                                    false,
                                )
                                .on_hover_text("Redo (Ctrl+Shift+Z)")
                                .clicked()
                                {
                                    self.ctrl.redo();
                                }
                            });
                        });
                    });
            });

        // 6. Bottom-Right Help & Telemetry Capsule
        egui::Area::new(egui::Id::new("bottom_right_help"))
            .anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -16.0])
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                palette
                    .island_frame(10, Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let summary = if let Some(msg) = &self.ctrl.status_message {
                                msg.clone()
                            } else {
                                format!(
                                    "{} sel · {} hits",
                                    self.ctrl.scene.selected_element_ids.len(),
                                    self.renderer.static_cache_hits
                                )
                            };
                            ui.label(
                                egui::RichText::new(summary)
                                    .size(12.5)
                                    .color(palette.muted),
                            );
                            if icon_tile_button(
                                ui,
                                &mut self.icons,
                                &palette,
                                IconId::Help,
                                self.show_shortcuts_dialog,
                                egui::vec2(btm_h - 4.0, btm_h - 4.0),
                                btm_icon_sz,
                                false,
                            )
                            .on_hover_text("Keyboard shortcuts (?) · Command palette (Ctrl+/)")
                            .clicked()
                            {
                                self.show_shortcuts_dialog = !self.show_shortcuts_dialog;
                            }
                        });
                    });
            });

        // Left Properties Inspector & Right Library Drawer
        if self.show_properties {
            panels::render_properties_panel(
                ctx,
                &mut self.ctrl,
                &mut self.icons,
                &palette,
                &metrics,
                &mut self.color_picker,
            );
        } else {
            self.color_picker.open_target = None;
            self.color_picker.eyedropper_target = None;
        }

        // Close color picker popover on any click outside popover and its trigger swatch row
        if self.color_picker.open_target.is_some()
            && !self.color_picker.opened_or_toggled_this_frame
            && self.color_picker.eyedropper_target.is_none()
        {
            let primary_pressed = ctx.input(|i| i.pointer.primary_pressed());
            if primary_pressed {
                let click_pos = ctx.input(|i| i.pointer.hover_pos().or_else(|| i.pointer.latest_pos()));
                let in_popover = click_pos.is_some_and(|p| {
                    self.color_picker
                        .last_popover_rect
                        .is_some_and(|r| r.contains(p))
                });
                let in_trigger = click_pos.is_some_and(|p| {
                    self.color_picker
                        .last_trigger_rect
                        .is_some_and(|r| r.contains(p))
                });
                if !in_popover && !in_trigger {
                    self.color_picker.open_target = None;
                }
            }
        }

        if self.show_library {
            let act = panels::render_library_panel(
                ctx,
                &self.ctrl,
                &mut self.icons,
                &palette,
                &metrics,
                &mut self.library_thumbs,
            );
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
                    .fixed_pos([
                        canvas_rect.min.x + sx,
                        (canvas_rect.min.y + sy - 26.0).max(top_offset + 4.0),
                    ])
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        palette
                            .island_frame(4, Margin::same(2))
                            .show(ui, |ui| {
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut buf).desired_width(
                                        (frame.width as f32 * self.ctrl.scene.camera.zoom as f32)
                                            .clamp(120.0, 260.0),
                                    ),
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

        // Styled Export Image Modal (matching FigCraft Screen 3)
        if self.show_export_dialog {
            let mut trig_png = false;
            let mut trig_svg = false;
            let mut close_export = false;
            let mut clicked_outside = false;
            egui::Area::new(egui::Id::new("export_modal_backdrop"))
                .fixed_pos(screen_rect.min)
                .order(egui::Order::Middle)
                .show(ctx, |ui| {
                    let (rect, resp) = ui.allocate_exact_size(screen_rect.size(), Sense::click());
                    ui.painter().rect_filled(rect, CornerRadius::ZERO, palette.backdrop);
                    if resp.clicked() {
                        clicked_outside = true;
                    }
                });
            if clicked_outside {
                self.show_export_dialog = false;
            } else {
                let preview_key = (
                    self.export_background,
                    self.export_dark_mode,
                    self.ctrl.scene.static_revision,
                );
                let needs_regen = self
                    .export_preview_tex
                    .as_ref()
                    .is_none_or(|(k, _)| *k != preview_key);
                if needs_regen {
                    let mut preview_scene = self.ctrl.scene.clone();
                    preview_scene.dark_mode = self.export_dark_mode;
                    if !self.export_background {
                        preview_scene.view_background_color = "transparent".to_string();
                    }
                    if let Some(b) = preview_scene.content_bounds() {
                        preview_scene.camera.zoom_to_rect(b, 380.0, 120.0);
                    }
                    let mut preview_renderer = Renderer::new();
                    let img = if let Some(pm) = preview_renderer.render(
                        &preview_scene,
                        &InteractiveOverlay::default(),
                        380.0,
                        120.0,
                        1.0,
                    ) {
                        egui::ColorImage::from_rgba_unmultiplied(
                            [pm.width() as usize, pm.height() as usize],
                            pm.data(),
                        )
                    } else {
                        egui::ColorImage::new([1, 1], Color32::TRANSPARENT)
                    };
                    let handle = ctx.load_texture(
                        "export_live_preview",
                        img,
                        egui::TextureOptions::LINEAR,
                    );
                    self.export_preview_tex = Some((preview_key, handle));
                }

                egui::Area::new(egui::Id::new("export_modal_card"))
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        palette.modal_frame(Margin::same(20)).show(ui, |ui| {
                            ui.set_width(380.0);
                            ui.spacing_mut().item_spacing.y = 12.0;

                            ui.horizontal(|ui| {
                                let (ir, _) = ui.allocate_exact_size(
                                    egui::vec2(20.0, 20.0),
                                    Sense::hover(),
                                );
                                self.icons.draw(
                                    ui,
                                    IconId::ExportImage,
                                    ir.center(),
                                    18.0,
                                    palette.primary,
                                );
                                ui.label(
                                    egui::RichText::new("Export Image (Ctrl+Shift+E)")
                                        .size(16.0)
                                        .strong()
                                        .color(palette.text),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if seg_button(
                                            ui,
                                            &mut self.icons,
                                            &palette,
                                            None,
                                            "Esc",
                                            false,
                                            false,
                                            egui::vec2(34.0, 24.0),
                                        )
                                        .clicked()
                                        {
                                            close_export = true;
                                        }
                                    },
                                );
                            });

                            egui::Frame {
                                inner_margin: Margin::same(4),
                                corner_radius: CornerRadius::same(8),
                                fill: palette.island_alt,
                                stroke: Stroke::new(1.0_f32, palette.border),
                                ..Default::default()
                            }
                            .show(ui, |ui| {
                                let (pr, _) = ui.allocate_exact_size(
                                    egui::vec2(370.0, 120.0),
                                    Sense::hover(),
                                );
                                if let Some((_, tex)) = &self.export_preview_tex {
                                    ui.painter().image(
                                        tex.id(),
                                        pr,
                                        egui::Rect::from_min_max(
                                            egui::pos2(0.0, 0.0),
                                            egui::pos2(1.0, 1.0),
                                        ),
                                        Color32::WHITE,
                                    );
                                }
                            });

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 20.0;
                                render_styled_checkbox(
                                    ui,
                                    &mut self.icons,
                                    &palette,
                                    &mut self.export_background,
                                    "With background",
                                );
                                render_styled_checkbox(
                                    ui,
                                    &mut self.icons,
                                    &palette,
                                    &mut self.export_dark_mode,
                                    "Dark mode",
                                );
                            });
                            render_styled_checkbox(
                                ui,
                                &mut self.icons,
                                &palette,
                                &mut self.export_embed_scene,
                                "Embed scene (.drawcraft PNG / SVG metadata)",
                            );

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.label(
                                    egui::RichText::new("Scale:")
                                        .size(12.0)
                                        .strong()
                                        .color(palette.muted),
                                );
                                for s in [1.0, 2.0, 3.0] {
                                    let active = (self.export_scale - s).abs() < 1e-3;
                                    if seg_button(
                                        ui,
                                        &mut self.icons,
                                        &palette,
                                        None,
                                        &format!("{s:.0}x"),
                                        active,
                                        false,
                                        egui::vec2(44.0, 28.0),
                                    )
                                    .clicked()
                                    {
                                        self.export_scale = s;
                                    }
                                }
                            });

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                if seg_button(
                                    ui,
                                    &mut self.icons,
                                    &palette,
                                    Some(IconId::Download),
                                    "Export PNG...",
                                    false,
                                    true,
                                    egui::vec2(132.0, 34.0),
                                )
                                .clicked()
                                {
                                    trig_png = true;
                                }
                                if seg_button(
                                    ui,
                                    &mut self.icons,
                                    &palette,
                                    Some(IconId::ExportImage),
                                    "Export SVG...",
                                    false,
                                    false,
                                    egui::vec2(120.0, 34.0),
                                )
                                .clicked()
                                {
                                    trig_svg = true;
                                }
                            });
                        });
                    });
                if close_export {
                    self.show_export_dialog = false;
                }
                if trig_png {
                    self.export_png_dialog();
                }
                if trig_svg {
                    self.export_svg_dialog();
                }
            }
        }

        // Keyboard Shortcuts Help Modal
        if self.show_shortcuts_dialog {
            let mut close_help = false;
            egui::Area::new(egui::Id::new("shortcuts_backdrop"))
                .fixed_pos(screen_rect.min)
                .order(egui::Order::Middle)
                .show(ctx, |ui| {
                    let (rect, resp) = ui.allocate_exact_size(screen_rect.size(), Sense::click());
                    ui.painter().rect_filled(rect, CornerRadius::ZERO, palette.backdrop);
                    if resp.clicked() {
                        close_help = true;
                    }
                });
            if close_help {
                self.show_shortcuts_dialog = false;
            } else {
                egui::Area::new(egui::Id::new("shortcuts_modal"))
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        palette.modal_frame(Margin::same(20)).show(ui, |ui| {
                            ui.set_width(440.0);
                            ui.spacing_mut().item_spacing.y = 10.0;
                            ui.horizontal(|ui| {
                                let (ir, _) = ui.allocate_exact_size(
                                    egui::vec2(18.0, 18.0),
                                    Sense::hover(),
                                );
                                self.icons.draw(
                                    ui,
                                    IconId::Bolt,
                                    ir.center(),
                                    16.0,
                                    palette.primary,
                                );
                                ui.label(
                                    egui::RichText::new("Keyboard Shortcuts")
                                        .size(16.0)
                                        .strong()
                                        .color(palette.text),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if seg_button(
                                            ui,
                                            &mut self.icons,
                                            &palette,
                                            None,
                                            "Esc",
                                            false,
                                            false,
                                            egui::vec2(34.0, 24.0),
                                        )
                                        .clicked()
                                        {
                                            close_help = true;
                                        }
                                    },
                                );
                            });
                            for (action, keys) in [
                                ("Command palette", "Ctrl+/"),
                                ("Tools (Select..Image)", "1..9 / V,R,D,O,A,L,P,T"),
                                ("Frame / Eraser / Laser", "F / 0 (E) / K"),
                                ("Keep tool active / Pan", "Q / H (Space+Drag)"),
                                ("Undo / Redo", "Ctrl+Z / Ctrl+Shift+Z"),
                                ("Group / Ungroup", "Ctrl+G / Ctrl+Shift+G"),
                                ("Order (Forward / Front)", "Ctrl+] / Ctrl+Shift+]"),
                                ("Grid / Snap / Dark mode", "Ctrl+' / Alt+S / Shift+Alt+D"),
                                ("Zoom to fit / Reset zoom", "Shift+1 / Ctrl+0"),
                                ("Open / Save / Export", "Ctrl+O / Ctrl+S / Ctrl+Shift+E"),
                            ] {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(action)
                                            .size(12.5)
                                            .color(palette.text),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            egui::Frame {
                                                inner_margin: Margin::symmetric(6, 2),
                                                corner_radius: CornerRadius::same(4),
                                                fill: palette.primary_soft,
                                                ..Default::default()
                                            }
                                            .show(ui, |ui| {
                                                ui.label(
                                                    egui::RichText::new(keys)
                                                        .size(11.0)
                                                        .color(palette.text),
                                                );
                                            });
                                        },
                                    );
                                });
                            }
                        });
                    });
                if close_help {
                    self.show_shortcuts_dialog = false;
                }
            }
        }

        // Ctrl+/ Command Palette (rendered topmost)
        if let Some(action) = render_command_palette(
            ctx,
            &mut self.command_palette,
            &mut self.icons,
            &palette,
        ) {
            self.execute_palette_action(ctx, action, viewport_w, viewport_h);
        }
    }
}

fn render_styled_checkbox(
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    t: &ThemePalette,
    value: &mut bool,
    label: &str,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), Sense::click());
        let painter = ui.painter();
        painter.rect_filled(
            rect,
            CornerRadius::same(4),
            if *value { t.primary } else { t.island_alt },
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.2_f32, if *value { t.primary } else { t.border }),
            egui::StrokeKind::Inside,
        );
        if *value {
            icons.draw(ui, IconId::Check, rect.center(), 11.0, t.on_primary);
        }
        let lbl_resp = ui.add(
            egui::Label::new(egui::RichText::new(label).size(12.0).color(t.text))
                .sense(Sense::click()),
        );
        if resp.clicked() || lbl_resp.clicked() {
            *value = !*value;
        }
    });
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
            .with_decorations(false)
            .with_resizable(true)
            .with_app_id("drawcraft")
            .with_icon(Arc::new(load_app_icon_data()))
            .with_title("DrawCraft"),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "DrawCraft",
        native_options,
        Box::new(|_cc| Ok(Box::new(DrawCraftDesktopApp::new(initial_file)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_icon_assets_decode_cleanly() {
        let icon = load_app_icon_data();
        assert_eq!(icon.width, 256);
        assert_eq!(icon.height, 256);
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        // Outer rounded-corner region is transparent
        assert_eq!(&icon.rgba[0..4], &[0, 0, 0, 0]);
        // Inner white rounded-square background
        let bg_idx = (64 * 256 + 64) * 4;
        assert_eq!(&icon.rgba[bg_idx..bg_idx + 4], &[255, 255, 255, 255]);
        // Dark center spider silhouette
        let mid_idx = (128 * 256 + 128) * 4;
        assert!(icon.rgba[mid_idx] < 40 && icon.rgba[mid_idx + 3] == 255);
    }
}
