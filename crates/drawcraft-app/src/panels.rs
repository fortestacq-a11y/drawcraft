use std::collections::HashMap;

use drawcraft_core::zindex::ZOrderAction;
use drawcraft_core::{
    get_common_bounds, get_frame_like_title, is_transparent, FillStyle, Scene, StrokeStyle,
    COLOR_BLUE, COLOR_BRONZE, COLOR_CYAN, COLOR_GRAPE, COLOR_GRAY, COLOR_GREEN, COLOR_ORANGE,
    COLOR_PALETTE_BLACK, COLOR_PALETTE_WHITE, COLOR_PINK, COLOR_RED, COLOR_TEAL, COLOR_VIOLET,
    COLOR_YELLOW, DEFAULT_CANVAS_BACKGROUND_PICKS, DEFAULT_ELEMENT_BACKGROUND_PICKS,
    DEFAULT_ELEMENT_STROKE_PICKS, FONT_FAMILY_CASCADIA, FONT_FAMILY_COMIC_SHANNS,
    FONT_FAMILY_EXCALIFONT, FONT_FAMILY_HELVETICA, FONT_FAMILY_LILITA_ONE, FONT_FAMILY_NUNITO,
    FONT_FAMILY_VIRGIL, FULL_COLOR_FAMILIES,
};
use drawcraft_render::color::parse_hex_color;
use drawcraft_render::{InteractiveOverlay, Renderer};
use eframe::egui::{self, Color32, CornerRadius, FontId, Margin, Sense, Stroke};

use crate::icons::{icon_tile_button, paint_chip_chrome, seg_button, IconCache, IconId};
use crate::interaction::{EditorController, Tool};
use crate::theme::{
    ThemePalette, UiMetrics, BORDER_WIDTH, CHIP_CORNER_RADIUS, FONT_BODY, FONT_CAPTION,
    FONT_HEADING, FONT_KEYCAP, RADIUS_INPUT, RADIUS_KEYCAP, RADIUS_PANEL, RADIUS_WIDGET,
};

pub type LibraryThumbCache = HashMap<(String, bool, u32), Option<egui::TextureHandle>>;

pub struct LibraryUiAction {
    pub open_library: bool,
    pub save_library: bool,
    pub add_selection: bool,
    pub insert_id: Option<String>,
    pub delete_id: Option<String>,
    pub rename_item: Option<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct LibraryPanelState {
    pub search_query: String,
    pub renaming_id: Option<String>,
    pub rename_buf: String,
    pub request_rename_focus: bool,
    /// Set when a library item fails to render; shown as a graceful error
    /// state instead of crashing, so one bad item can never take down the app.
    pub render_error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorTarget {
    Stroke,
    Background,
}

#[derive(Clone, Debug)]
pub struct ColorPickerState {
    pub open_target: Option<ColorTarget>,
    pub hex_input: String,
    pub synced_hex: String,
    pub active_family_idx: usize,
    pub recent_custom_colors: Vec<String>,
    pub eyedropper_target: Option<ColorTarget>,
    pub last_popover_rect: Option<egui::Rect>,
    pub last_trigger_rect: Option<egui::Rect>,
    pub opened_or_toggled_this_frame: bool,
}

impl Default for ColorPickerState {
    fn default() -> Self {
        Self {
            open_target: None,
            hex_input: "1e1e1e".to_string(),
            synced_hex: "#1e1e1e".to_string(),
            active_family_idx: 6, // Cyan default when no family matched
            recent_custom_colors: vec!["#000000".to_string()],
            eyedropper_target: None,
            last_popover_rect: None,
            last_trigger_rect: None,
            opened_or_toggled_this_frame: false,
        }
    }
}

impl ColorPickerState {
    pub fn record_custom_color(&mut self, hex: &str) {
        if is_transparent(hex) {
            return;
        }
        let normalized = hex.trim().to_ascii_lowercase();
        if !normalized.starts_with('#') || normalized.len() != 7 {
            return;
        }
        self.recent_custom_colors
            .retain(|c| !c.eq_ignore_ascii_case(&normalized));
        self.recent_custom_colors.insert(0, normalized);
        self.recent_custom_colors.truncate(5);
    }

    pub fn sync_from_color(&mut self, current: &str) {
        if !self.synced_hex.eq_ignore_ascii_case(current) {
            self.synced_hex = current.to_string();
            self.hex_input = if is_transparent(current) {
                "transparent".to_string()
            } else {
                current.trim_start_matches('#').to_string()
            };
        }
        if let Some(fam_idx) = find_family_index_for_color(current) {
            self.active_family_idx = fam_idx;
        }
    }
}

const POPOVER_GRID: [(&str, &str, usize); 15] = [
    ("transparent", "q", 0),
    (COLOR_PALETTE_WHITE, "w", 0),
    (COLOR_GRAY[2], "e", 0),
    (COLOR_PALETTE_BLACK, "r", 0),
    (COLOR_BRONZE[2], "t", 11),
    (COLOR_CYAN[2], "a", 6),
    (COLOR_BLUE[2], "s", 5),
    (COLOR_VIOLET[2], "d", 4),
    (COLOR_GRAPE[2], "f", 3),
    (COLOR_PINK[2], "g", 2),
    (COLOR_GREEN[2], "z", 8),
    (COLOR_TEAL[2], "x", 7),
    (COLOR_YELLOW[2], "c", 9),
    (COLOR_ORANGE[2], "v", 10),
    (COLOR_RED[2], "b", 1),
];

fn find_family_index_for_color(hex: &str) -> Option<usize> {
    if is_transparent(hex)
        || hex.eq_ignore_ascii_case(COLOR_PALETTE_WHITE)
        || hex.eq_ignore_ascii_case(COLOR_PALETTE_BLACK)
        || hex.eq_ignore_ascii_case("#000000")
    {
        return Some(0);
    }
    for (idx, (_, shades)) in FULL_COLOR_FAMILIES.iter().enumerate() {
        if shades.iter().any(|s| s.eq_ignore_ascii_case(hex)) {
            return Some(idx);
        }
    }
    None
}

fn hex_to_color32(hex: &str) -> Color32 {
    if is_transparent(hex) {
        return Color32::TRANSPARENT;
    }
    if let Some(c) = parse_hex_color(hex) {
        let u = c.to_color_u8();
        Color32::from_rgba_unmultiplied(u.red(), u.green(), u.blue(), u.alpha())
    } else {
        Color32::BLACK
    }
}

fn swatch_hint_text_color(hex: &str) -> Color32 {
    if is_transparent(hex) {
        return Color32::from_rgb(38, 38, 46);
    }
    let c = hex_to_color32(hex);
    let luma = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    if luma < 132.0 {
        Color32::from_rgba_unmultiplied(255, 255, 255, 230)
    } else {
        Color32::from_rgba_unmultiplied(32, 32, 40, 225)
    }
}

fn paint_transparent_checker(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: CornerRadius,
    t: &ThemePalette,
) {
    painter.rect_filled(rect, radius, t.island);
    let cells = 3;
    let step_x = rect.width() / cells as f32;
    let step_y = rect.height() / cells as f32;
    let check_col = t.checker_cell;
    for r in 0..cells {
        for c in 0..cells {
            if (r + c) % 2 == 0 {
                let cell = egui::Rect::from_min_max(
                    egui::pos2(
                        rect.left() + c as f32 * step_x + 1.0,
                        rect.top() + r as f32 * step_y + 1.0,
                    ),
                    egui::pos2(
                        (rect.left() + (c + 1) as f32 * step_x - 0.5).min(rect.right() - 1.0),
                        (rect.top() + (r + 1) as f32 * step_y - 0.5).min(rect.bottom() - 1.0),
                    ),
                );
                if cell.is_positive() {
                    painter.rect_filled(cell, CornerRadius::same(2), check_col);
                }
            }
        }
    }
}

fn color_swatch_button(
    ui: &mut egui::Ui,
    t: &ThemePalette,
    hex: &str,
    selected: bool,
    size: f32,
    hint: Option<&str>,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), Sense::click());
    let painter = ui.painter();
    let r = CornerRadius::same((size * 0.22).round().clamp(4.0, 8.0) as u8);
    if is_transparent(hex) {
        paint_transparent_checker(painter, rect, r, t);
    } else {
        painter.rect_filled(rect, r, hex_to_color32(hex));
    }

    let border = if selected {
        Stroke::new(2.2_f32, t.primary)
    } else if resp.hovered() {
        Stroke::new(1.6_f32, t.muted)
    } else {
        Stroke::new(1.0_f32, t.border)
    };
    painter.rect_stroke(rect, r, border, egui::StrokeKind::Inside);

    if let Some(hint_str) = hint {
        let font_sz = (size * 0.34).clamp(8.5, 11.5);
        painter.text(
            egui::pos2(rect.right() - 3.5, rect.bottom() - 2.0),
            egui::Align2::RIGHT_BOTTOM,
            hint_str,
            FontId::proportional(font_sz),
            swatch_hint_text_color(hex),
        );
    }
    resp.on_hover_text(hex)
}

fn vertical_divider(ui: &mut egui::Ui, t: &ThemePalette, h: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(1.0, h), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, t.border);
}

fn section_label_sized(ui: &mut egui::Ui, t: &ThemePalette, label: &str, size: f32) {
    ui.label(
        egui::RichText::new(label)
            .size(size)
            .strong()
            .color(t.muted),
    );
}

fn normalize_hex_input(raw: &str) -> Option<String> {
    let s = raw.trim().trim_start_matches('#');
    if s.eq_ignore_ascii_case("transparent") {
        return Some("transparent".to_string());
    }
    if s.len() == 3 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        let mut out = String::with_capacity(7);
        out.push('#');
        for ch in s.chars() {
            let lc = ch.to_ascii_lowercase();
            out.push(lc);
            out.push(lc);
        }
        return Some(out);
    }
    if s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(format!("#{}", s.to_ascii_lowercase()));
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn color_picker_row(
    ui: &mut egui::Ui,
    t: &ThemePalette,
    target: ColorTarget,
    picks: &[&str],
    current: &str,
    swatch_size: f32,
    gap_x: f32,
    picker: &mut ColorPickerState,
    on_pick: &mut dyn FnMut(&str),
) {
    let is_open = picker.open_target == Some(target);

    let h_resp = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap_x;
        for &hex in picks {
            let active = hex.eq_ignore_ascii_case(current);
            if color_swatch_button(ui, t, hex, active, swatch_size, None).clicked() {
                on_pick(hex);
                if is_open {
                    picker.sync_from_color(hex);
                    picker.opened_or_toggled_this_frame = true;
                } else {
                    picker.open_target = None;
                }
            }
        }
        vertical_divider(ui, t, (swatch_size - 4.0).max(14.0));
        let trigger_resp = color_swatch_button(ui, t, current, is_open, swatch_size, None)
            .on_hover_text("More colors");
        if trigger_resp.clicked() {
            if is_open {
                picker.open_target = None;
                picker.eyedropper_target = None;
            } else {
                picker.open_target = Some(target);
                picker.eyedropper_target = None;
                picker.synced_hex.clear();
                picker.sync_from_color(current);
            }
            picker.opened_or_toggled_this_frame = true;
        }
    });
    if picker.open_target == Some(target) {
        picker.last_trigger_rect = Some(h_resp.response.rect);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_color_popover(
    ctx: &egui::Context,
    icons: &mut IconCache,
    t: &ThemePalette,
    target: ColorTarget,
    current: &str,
    popover_x: f32,
    popover_y: f32,
    picker: &mut ColorPickerState,
    on_pick: &mut dyn FnMut(&str),
) {
    picker.sync_from_color(current);

    let fam_idx = picker.active_family_idx.min(FULL_COLOR_FAMILIES.len() - 1);
    let (_, active_shades) = FULL_COLOR_FAMILIES[fam_idx];

    let max_y = (ctx.available_rect().bottom() - 410.0).max(popover_y.min(60.0));
    let clamped_y = popover_y.min(max_y).max(ctx.available_rect().top() + 8.0);

    let area_resp = egui::Area::new(egui::Id::new("drawcraft_color_picker_popover"))
        .fixed_pos([popover_x, clamped_y])
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let frame_resp = t.modal_frame(Margin::same(14)).show(ui, |ui| {
                ui.set_width(214.0);
                ui.spacing_mut().item_spacing.y = 8.0;

                // 1. Most used custom colors
                ui.label(
                    egui::RichText::new("Most used custom colors")
                        .size(FONT_HEADING)
                        .strong()
                        .color(t.text),
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    let recents = picker.recent_custom_colors.clone();
                    for (idx, hex) in recents.iter().enumerate() {
                        let hint = format!("{}", idx + 1);
                        let active = hex.eq_ignore_ascii_case(current);
                        if color_swatch_button(ui, t, hex, active, 36.0, Some(&hint)).clicked() {
                            on_pick(hex);
                            picker.sync_from_color(hex);
                        }
                    }
                });

                ui.add_space(2.0);

                // 2. Colors 3x5 grid with shortcut letters
                ui.label(
                    egui::RichText::new("Colors")
                        .size(FONT_HEADING)
                        .strong()
                        .color(t.text),
                );
                let mut hex_focused = false;
                for row in 0..3 {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.0;
                        for col in 0..5 {
                            let (hex, key_hint, fam) = POPOVER_GRID[row * 5 + col];
                            let is_selected = hex.eq_ignore_ascii_case(current)
                                || (fam == fam_idx
                                    && fam_idx > 0
                                    && active_shades
                                        .iter()
                                        .any(|s| s.eq_ignore_ascii_case(current)));
                            if color_swatch_button(ui, t, hex, is_selected, 36.0, Some(key_hint))
                                .clicked()
                            {
                                picker.active_family_idx = fam;
                                on_pick(hex);
                                picker.record_custom_color(hex);
                                picker.sync_from_color(hex);
                            }
                        }
                    });
                }

                ui.add_space(2.0);

                // 3. Shades row
                ui.label(
                    egui::RichText::new("Shades")
                        .size(FONT_HEADING)
                        .strong()
                        .color(t.text),
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    for (idx, shade_hex) in active_shades.iter().enumerate() {
                        let hint = format!("S{}", idx + 1);
                        let active = shade_hex.eq_ignore_ascii_case(current);
                        if color_swatch_button(ui, t, shade_hex, active, 36.0, Some(&hint))
                            .clicked()
                        {
                            on_pick(shade_hex);
                            picker.record_custom_color(shade_hex);
                            picker.sync_from_color(shade_hex);
                        }
                    }
                });

                ui.add_space(2.0);

                // 4. Hex code field + Eyedropper button
                ui.label(
                    egui::RichText::new("Hex code")
                        .size(FONT_HEADING)
                        .strong()
                        .color(t.text),
                );
                t.input_frame(Margin::symmetric(10, 6), t.island_alt)
                .show(ui, |ui| {
                    ui.set_width(194.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(egui::RichText::new("#").size(14.5).strong().color(t.muted));
                        let edit_resp = ui.add(
                            egui::TextEdit::singleline(&mut picker.hex_input)
                                .frame(false)
                                .font(FontId::proportional(14.5))
                                .desired_width(116.0),
                        );
                        hex_focused = edit_resp.has_focus();
                        if edit_resp.changed() {
                            if let Some(valid) = normalize_hex_input(&picker.hex_input) {
                                picker.synced_hex = valid.clone();
                                on_pick(&valid);
                                picker.record_custom_color(&valid);
                                if let Some(fi) = find_family_index_for_color(&valid) {
                                    picker.active_family_idx = fi;
                                }
                            }
                        }
                        vertical_divider(ui, t, 20.0);
                        let eye_active = picker.eyedropper_target == Some(target);
                        if icon_tile_button(
                            ui,
                            icons,
                            t,
                            IconId::Eyedropper,
                            eye_active,
                            egui::vec2(28.0, 26.0),
                            16.0,
                            !eye_active,
                        )
                        .on_hover_text("Pick color from canvas")
                        .clicked()
                        {
                            picker.eyedropper_target = if eye_active { None } else { Some(target) };
                        }
                    });
                });

                // Support letter shortcuts (q..b) and digit shortcuts while popover open & hex unfocused
                if !hex_focused {
                    let typed: Option<String> = ctx.input(|i| {
                        if i.modifiers.ctrl || i.modifiers.command || i.modifiers.alt {
                            return None;
                        }
                        i.events.iter().find_map(|e| match e {
                            egui::Event::Text(s) if s.len() == 1 => Some(s.to_ascii_lowercase()),
                            _ => None,
                        })
                    });
                    if let Some(ch) = typed {
                        if let Some(&(hex, _, fam)) =
                            POPOVER_GRID.iter().find(|&&(_, k, _)| k == ch)
                        {
                            picker.active_family_idx = fam;
                            on_pick(hex);
                            picker.record_custom_color(hex);
                            picker.sync_from_color(hex);
                        } else if let Ok(num) = ch.parse::<usize>() {
                            if (1..=5).contains(&num) {
                                let shift_down = ctx.input(|i| i.modifiers.shift);
                                if shift_down {
                                    let shade = active_shades[num - 1];
                                    on_pick(shade);
                                    picker.record_custom_color(shade);
                                    picker.sync_from_color(shade);
                                } else if let Some(recent) =
                                    picker.recent_custom_colors.get(num - 1).cloned()
                                {
                                    on_pick(&recent);
                                    picker.sync_from_color(&recent);
                                }
                            }
                        }
                    }
                }
            });
            frame_resp.response.rect
        });

    let pop_rect = area_resp.inner;
    picker.last_popover_rect = Some(pop_rect);

    // Draw subtle left-edge pointer triangle connecting to the Props panel row
    let tip_y = (popover_y + 18.0).clamp(pop_rect.top() + 18.0, pop_rect.bottom() - 18.0);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("color_picker_caret"),
    ));
    let tri = vec![
        egui::pos2(pop_rect.left() + 1.0, tip_y - 7.0),
        egui::pos2(pop_rect.left() - 7.0, tip_y),
        egui::pos2(pop_rect.left() + 1.0, tip_y + 7.0),
    ];
    painter.add(egui::Shape::convex_polygon(
        tri,
        t.island,
        Stroke::new(1.0_f32, t.border),
    ));
}

fn stroke_width_tile(
    ui: &mut egui::Ui,
    t: &ThemePalette,
    bar_height: f32,
    tile_w: f32,
    tile_h: f32,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(tile_w, tile_h), Sense::click());
    let bg = if active {
        t.primary_soft
    } else if resp.hovered() {
        t.btn_hover
    } else {
        t.btn_bg
    };
    let fg = if active { t.primary } else { t.btn_text };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(CHIP_CORNER_RADIUS), bg);
    if active {
        painter.rect_stroke(
            rect,
            CornerRadius::same(CHIP_CORNER_RADIUS),
            Stroke::new(1.0_f32, t.selected_outline),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        painter.rect_stroke(
            rect,
            CornerRadius::same(CHIP_CORNER_RADIUS),
            Stroke::new(1.0_f32, t.hover_outline),
            egui::StrokeKind::Inside,
        );
    }
    let bar = egui::Rect::from_center_size(
        rect.center(),
        egui::vec2((tile_w * 0.28).clamp(14.0, 24.0), bar_height),
    );
    painter.rect_filled(bar, CornerRadius::same((bar_height * 0.5).ceil() as u8), fg);
    resp.on_hover_text(tooltip)
}

#[allow(clippy::too_many_arguments)]
pub fn render_properties_panel(
    ctx: &egui::Context,
    ctrl: &mut EditorController,
    icons: &mut IconCache,
    t: &ThemePalette,
    metrics: &UiMetrics,
    picker: &mut ColorPickerState,
) {
    let sel_snapshot: Vec<drawcraft_core::Element> = ctrl
        .scene
        .selected_elements()
        .into_iter()
        .cloned()
        .collect();
    let has_sel = !sel_snapshot.is_empty();
    let first = sel_snapshot.first();

    let eff_stroke = first
        .map(|e| e.stroke_color.clone())
        .unwrap_or_else(|| ctrl.current_stroke_color.clone());
    let eff_bg = first
        .map(|e| e.background_color.clone())
        .unwrap_or_else(|| ctrl.current_background_color.clone());
    let eff_fill = first
        .map(|e| e.fill_style)
        .unwrap_or(ctrl.current_fill_style);
    let eff_sw = first
        .map(|e| e.stroke_width)
        .unwrap_or(ctrl.current_stroke_width);
    let eff_ss = first
        .map(|e| e.stroke_style)
        .unwrap_or(ctrl.current_stroke_style);
    let eff_rough = first.map(|e| e.roughness).unwrap_or(ctrl.current_roughness);
    let eff_opacity = first.map(|e| e.opacity).unwrap_or(ctrl.current_opacity);
    let eff_rounded = first
        .map(|e| e.roundness.is_some())
        .unwrap_or(!ctrl.current_roundness_sharp);

    let show_text = ctrl.active_tool == Tool::Text
        || sel_snapshot.iter().any(|e| {
            e.is_text()
                || e.bound_elements
                    .as_ref()
                    .is_some_and(|b| b.iter().any(|be| be.kind == "text"))
        });
    let eff_ff = sel_snapshot
        .iter()
        .find_map(|e| {
            if e.is_text() {
                e.font_family
            } else {
                drawcraft_core::get_bound_text_element(e, &ctrl.scene.elements)
                    .and_then(|bt| bt.font_family)
            }
        })
        .unwrap_or(ctrl.current_font_family);
    let eff_fs = sel_snapshot
        .iter()
        .find_map(|e| {
            if e.is_text() {
                e.font_size
            } else {
                drawcraft_core::get_bound_text_element(e, &ctrl.scene.elements)
                    .and_then(|bt| bt.font_size)
            }
        })
        .unwrap_or(ctrl.current_font_size);
    let eff_align = sel_snapshot
        .iter()
        .find_map(|e| {
            if e.is_text() {
                e.text_align.clone()
            } else {
                drawcraft_core::get_bound_text_element(e, &ctrl.scene.elements)
                    .and_then(|bt| bt.text_align.clone())
            }
        })
        .unwrap_or_else(|| ctrl.current_text_align.clone());

    let selected_frame = if sel_snapshot.len() == 1 && sel_snapshot[0].is_frame_like() {
        Some(sel_snapshot[0].clone())
    } else {
        None
    };

    let selected_linear: Vec<&drawcraft_core::Element> = sel_snapshot
        .iter()
        .filter(|e| e.is_linear())
        .collect();
    let show_linear = ctrl.active_tool == Tool::Arrow
        || ctrl.active_tool == Tool::Line
        || !selected_linear.is_empty();
    let linear_has_arrow = ctrl.active_tool == Tool::Arrow
        || selected_linear.iter().any(|e| e.is_arrow());
    let single_arrow_label_id = if sel_snapshot.len() == 1
        && sel_snapshot[0].is_arrow()
        && drawcraft_core::is_valid_text_container(&sel_snapshot[0])
    {
        Some(sel_snapshot[0].id.clone())
    } else {
        None
    };
    let eff_linear_style = if let Some(el) = selected_linear.first() {
        if el.is_elbow_arrow() {
            "elbow"
        } else if el.roundness.is_some() {
            "curved"
        } else {
            "sharp"
        }
    } else if ctrl.active_tool == Tool::Arrow && ctrl.default_arrow_elbowed {
        "elbow"
    } else if ctrl.default_linear_curved {
        "curved"
    } else {
        "sharp"
    };
    let eff_start_ah = selected_linear
        .first()
        .map(|e| e.start_arrowhead.clone())
        .unwrap_or_else(|| ctrl.default_start_arrowhead.clone());
    let eff_end_ah = selected_linear
        .first()
        .map(|e| e.end_arrowhead.clone())
        .unwrap_or_else(|| ctrl.default_end_arrowhead.clone());

    // Scale Props cleanly ~1.4x on spacious screens while fitting vertically on smaller windows with zero scrollbar
    let panel_y = metrics.panel_top;
    let avail_h = (ctx.available_rect().bottom() - panel_y - 72.0).max(200.0);
    let mut base_est_h = 450.0_f32;
    if selected_frame.is_some() {
        base_est_h += 76.0;
    }
    if show_linear {
        base_est_h += if linear_has_arrow { 170.0 } else { 52.0 };
    }
    if show_text {
        base_est_h += 148.0;
    }
    if has_sel {
        base_est_h += 128.0;
    }
    let desired_scale = metrics.chrome_scale;
    let max_fit_scale = avail_h / base_est_h;
    let scale = desired_scale.min(max_fit_scale).clamp(0.55, 1.45);

    let h_scale = metrics.chrome_scale;
    let panel_w = (202.0 * h_scale).round().clamp(210.0, 286.0);
    let pad_x = (10.0 * h_scale).round().clamp(10.0, 15.0) as i8;
    let pad_y = (10.0 * scale).round().clamp(6.0, 14.0) as i8;
    let gap_x = (6.0 * h_scale).round().clamp(5.0, 8.0);
    let gap_y = (5.0 * scale).clamp(2.0, 7.5);
    let lbl_sz = (11.0 * scale).clamp(9.5, 15.0);
    let btn_h = (28.0 * scale).round().clamp(19.0, 40.0);
    let small_btn_h = (25.0 * scale).round().clamp(17.0, 35.0);
    let swatch_sz = (23.0 * scale).round().clamp(16.0, 32.0);
    let swatch_fit_w = ((panel_w - gap_x * 6.0 - 4.0) / 6.0).floor();
    let swatch_sz = swatch_sz.min(swatch_fit_w);
    let icon_sz = (15.0 * scale).round().clamp(11.5, 21.0);

    let col3_w = ((panel_w - gap_x * 2.0) / 3.0).floor();
    let col2_w = ((panel_w - gap_x) / 2.0).floor();
    let col4_w = ((panel_w - gap_x * 3.0) / 4.0).floor();
    let col6_w = ((panel_w - gap_x * 5.0) / 6.0).floor();

    let mut stroke_row_y = panel_y;
    let mut bg_row_y = panel_y + 62.0;

    let props_area = egui::Area::new(egui::Id::new("properties_panel"))
        .fixed_pos([16.0, panel_y])
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            t.island_frame(RADIUS_PANEL, Margin::symmetric(pad_x, pad_y))
                .show(ui, |ui| {
                    ui.set_width(panel_w);
                    ui.spacing_mut().item_spacing.y = gap_y;

                    if let Some(frame) = &selected_frame {
                        section_label_sized(ui, t, "Frame", lbl_sz);
                        let mut name_buf = get_frame_like_title(frame).to_string();
                        if ui.text_edit_singleline(&mut name_buf).changed() {
                            ctrl.set_selected_frame_name(&name_buf);
                        }
                        if seg_button(
                            ui,
                            icons,
                            t,
                            None,
                            "Remove children",
                            false,
                            false,
                            egui::vec2(panel_w, small_btn_h),
                        )
                        .clicked()
                        {
                            ctrl.remove_all_children_from_selected_frame();
                        }
                    }

                    section_label_sized(ui, t, "Stroke", lbl_sz);
                    stroke_row_y = ui.cursor().top();
                    color_picker_row(
                        ui,
                        t,
                        ColorTarget::Stroke,
                        &DEFAULT_ELEMENT_STROKE_PICKS,
                        &eff_stroke,
                        swatch_sz,
                        gap_x,
                        picker,
                        &mut |hex| ctrl.update_selected_stroke_color(hex),
                    );

                    section_label_sized(ui, t, "Background", lbl_sz);
                    bg_row_y = ui.cursor().top();
                    color_picker_row(
                        ui,
                        t,
                        ColorTarget::Background,
                        &DEFAULT_ELEMENT_BACKGROUND_PICKS,
                        &eff_bg,
                        swatch_sz,
                        gap_x,
                        picker,
                        &mut |hex| ctrl.update_selected_background_color(hex),
                    );

                    section_label_sized(ui, t, "Fill", lbl_sz);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap_x;
                        for (fill, icon, tip) in [
                            (FillStyle::Hachure, IconId::Hachure, "Hachure"),
                            (FillStyle::CrossHatch, IconId::CrossHatch, "Cross-hatch"),
                            (FillStyle::Solid, IconId::SolidFill, "Solid"),
                        ] {
                            if icon_tile_button(
                                ui,
                                icons,
                                t,
                                icon,
                                eff_fill == fill,
                                egui::vec2(col3_w, btn_h),
                                icon_sz,
                                false,
                            )
                            .on_hover_text(tip)
                            .clicked()
                            {
                                ctrl.update_selected_fill_style(fill);
                            }
                        }
                    });

                    section_label_sized(ui, t, "Stroke width", lbl_sz);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap_x;
                        for (w, bar_h, tip) in [
                            (1.0, 1.5 * scale.max(1.0), "Thin (1px)"),
                            (2.0, 3.0 * scale.max(1.0), "Bold (2px)"),
                            (4.0, 4.5 * scale.max(1.0), "Extra bold (4px)"),
                        ] {
                            if stroke_width_tile(
                                ui,
                                t,
                                bar_h.clamp(1.5, 6.5),
                                col3_w,
                                btn_h,
                                (eff_sw - w).abs() < 0.1,
                                tip,
                            )
                            .clicked()
                            {
                                ctrl.update_selected_stroke_width(w);
                            }
                        }
                    });

                    section_label_sized(ui, t, "Stroke style", lbl_sz);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap_x;
                        for (s, icon, tip) in [
                            (StrokeStyle::Solid, IconId::StrokeSolid, "Solid"),
                            (StrokeStyle::Dashed, IconId::StrokeDashed, "Dashed"),
                            (StrokeStyle::Dotted, IconId::StrokeDotted, "Dotted"),
                        ] {
                            if icon_tile_button(
                                ui,
                                icons,
                                t,
                                icon,
                                eff_ss == s,
                                egui::vec2(col3_w, btn_h),
                                icon_sz,
                                false,
                            )
                            .on_hover_text(tip)
                            .clicked()
                            {
                                ctrl.update_selected_stroke_style(s);
                            }
                        }
                    });

                    section_label_sized(ui, t, "Sloppiness", lbl_sz);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap_x;
                        for (r, icon, tip) in [
                            (0, IconId::SloppinessArch, "Architect (clean)"),
                            (1, IconId::SloppinessArtist, "Artist"),
                            (2, IconId::SloppinessComic, "Cartoonist"),
                        ] {
                            if icon_tile_button(
                                ui,
                                icons,
                                t,
                                icon,
                                eff_rough == r,
                                egui::vec2(col3_w, btn_h),
                                (icon_sz + 2.0).min(23.0),
                                false,
                            )
                            .on_hover_text(tip)
                            .clicked()
                            {
                                ctrl.update_selected_roughness(r);
                            }
                        }
                    });

                    section_label_sized(ui, t, "Edges", lbl_sz);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap_x;
                        if icon_tile_button(
                            ui,
                            icons,
                            t,
                            IconId::EdgeSharp,
                            !eff_rounded,
                            egui::vec2(col2_w, btn_h),
                            icon_sz,
                            false,
                        )
                        .on_hover_text("Sharp")
                        .clicked()
                        {
                            ctrl.update_selected_roundness(false);
                        }
                        if icon_tile_button(
                            ui,
                            icons,
                            t,
                            IconId::EdgeRound,
                            eff_rounded,
                            egui::vec2(col2_w, btn_h),
                            icon_sz,
                            false,
                        )
                        .on_hover_text("Round")
                        .clicked()
                        {
                            ctrl.update_selected_roundness(true);
                        }
                    });

                    ui.horizontal(|ui| {
                        section_label_sized(ui, t, "Opacity", lbl_sz);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(format!("{eff_opacity}%"))
                                    .size(lbl_sz)
                                    .strong()
                                    .color(t.text),
                            );
                        });
                    });
                    let mut op = eff_opacity as i32;
                    ui.spacing_mut().slider_width = panel_w - 6.0;
                    if ui
                        .add(egui::Slider::new(&mut op, 0..=100).show_value(false))
                        .changed()
                    {
                        ctrl.update_selected_opacity(op as i64);
                    }

                    if show_linear {
                        section_label_sized(
                            ui,
                            t,
                            if linear_has_arrow {
                                "Arrow type"
                            } else {
                                "Line type"
                            },
                            lbl_sz,
                        );
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap_x;
                            let type_w = if linear_has_arrow { col3_w } else { col2_w };
                            for (style_id, icon, tip) in [
                                ("sharp", IconId::ArrowSharp, "Sharp"),
                                ("curved", IconId::ArrowCurved, "Curved"),
                            ] {
                                if icon_tile_button(
                                    ui,
                                    icons,
                                    t,
                                    icon,
                                    eff_linear_style == style_id,
                                    egui::vec2(type_w, btn_h),
                                    icon_sz,
                                    false,
                                )
                                .on_hover_text(tip)
                                .clicked()
                                {
                                    ctrl.set_linear_style(style_id);
                                }
                            }
                            if linear_has_arrow
                                && icon_tile_button(
                                    ui,
                                    icons,
                                    t,
                                    IconId::ArrowElbow,
                                    eff_linear_style == "elbow",
                                    egui::vec2(type_w, btn_h),
                                    icon_sz,
                                    false,
                                )
                                .on_hover_text("Elbow")
                                .clicked()
                            {
                                ctrl.set_linear_style("elbow");
                            }
                        });

                        if linear_has_arrow {
                            section_label_sized(ui, t, "Start arrowhead", lbl_sz);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap_x;
                                for (head, icon, tip) in [
                                    (None, IconId::HeadNone, "None"),
                                    (Some("arrow"), IconId::HeadArrowStart, "Arrow"),
                                    (Some("triangle"), IconId::HeadTriangleStart, "Triangle"),
                                    (Some("bar"), IconId::HeadBarStart, "Bar"),
                                    (Some("circle"), IconId::HeadCircleStart, "Circle"),
                                    (Some("diamond"), IconId::HeadDiamondStart, "Diamond"),
                                ] {
                                    if icon_tile_button(
                                        ui,
                                        icons,
                                        t,
                                        icon,
                                        eff_start_ah.as_deref() == head,
                                        egui::vec2(col6_w, small_btn_h),
                                        (icon_sz * 0.9).clamp(11.0, 18.0),
                                        false,
                                    )
                                    .on_hover_text(tip)
                                    .clicked()
                                    {
                                        ctrl.set_arrowhead(true, head);
                                    }
                                }
                            });

                            section_label_sized(ui, t, "End arrowhead", lbl_sz);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap_x;
                                for (head, icon, tip) in [
                                    (None, IconId::HeadNone, "None"),
                                    (Some("arrow"), IconId::HeadArrowEnd, "Arrow"),
                                    (Some("triangle"), IconId::HeadTriangleEnd, "Triangle"),
                                    (Some("bar"), IconId::HeadBarEnd, "Bar"),
                                    (Some("circle"), IconId::HeadCircleEnd, "Circle"),
                                    (Some("diamond"), IconId::HeadDiamondEnd, "Diamond"),
                                ] {
                                    if icon_tile_button(
                                        ui,
                                        icons,
                                        t,
                                        icon,
                                        eff_end_ah.as_deref() == head,
                                        egui::vec2(col6_w, small_btn_h),
                                        (icon_sz * 0.9).clamp(11.0, 18.0),
                                        false,
                                    )
                                    .on_hover_text(tip)
                                    .clicked()
                                    {
                                        ctrl.set_arrowhead(false, head);
                                    }
                                }
                            });
                        }

                        if let Some(cid) = &single_arrow_label_id {
                            let (lbl_rect, lbl_resp) =
                                ui.allocate_exact_size(egui::vec2(panel_w, small_btn_h), Sense::click());
                            let fg = paint_chip_chrome(
                                ui,
                                lbl_rect,
                                &lbl_resp,
                                t,
                                RADIUS_WIDGET,
                                false,
                                false,
                                false,
                            );
                            let btn_font = (small_btn_h * 0.38).clamp(10.5, FONT_BODY);
                            ui.painter().text(
                                egui::pos2(lbl_rect.left() + 10.0, lbl_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                "Label",
                                FontId::proportional(btn_font),
                                fg,
                            );
                            let hint_galley = ui.painter().layout_no_wrap(
                                "Enter".to_string(),
                                FontId::proportional((FONT_KEYCAP * scale).clamp(8.5, FONT_KEYCAP)),
                                t.muted,
                            );
                            let chip_w = hint_galley.size().x + 10.0;
                            let chip_h = (small_btn_h * 0.68).clamp(14.0, 19.0);
                            let chip_rect = egui::Rect::from_min_size(
                                egui::pos2(
                                    lbl_rect.right() - 6.0 - chip_w,
                                    lbl_rect.center().y - chip_h * 0.5,
                                ),
                                egui::vec2(chip_w, chip_h),
                            );
                            ui.painter().rect_filled(
                                chip_rect,
                                CornerRadius::same(RADIUS_KEYCAP),
                                t.island,
                            );
                            ui.painter().rect_stroke(
                                chip_rect,
                                CornerRadius::same(RADIUS_KEYCAP),
                                Stroke::new(BORDER_WIDTH, t.border),
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().galley(
                                egui::pos2(
                                    chip_rect.center().x - hint_galley.size().x * 0.5,
                                    chip_rect.center().y - hint_galley.size().y * 0.5,
                                ),
                                hint_galley,
                                t.muted,
                            );
                            if lbl_resp
                                .on_hover_text("Add or edit label (Enter)")
                                .clicked()
                            {
                                ctrl.open_bound_text_editor_for_container(cid);
                            }
                        }
                    }

                    if show_text {
                        section_label_sized(ui, t, "Font family", lbl_sz);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing =
                                egui::vec2(gap_x, (gap_y * 0.8).max(2.0));
                            for (ff, lbl) in [
                                (FONT_FAMILY_EXCALIFONT, "Excalifont"),
                                (FONT_FAMILY_NUNITO, "Nunito"),
                                (FONT_FAMILY_LILITA_ONE, "Lilita"),
                                (FONT_FAMILY_COMIC_SHANNS, "Comic"),
                                (FONT_FAMILY_VIRGIL, "Virgil"),
                                (FONT_FAMILY_HELVETICA, "Sans"),
                                (FONT_FAMILY_CASCADIA, "Code"),
                            ] {
                                if seg_button(
                                    ui,
                                    icons,
                                    t,
                                    None,
                                    lbl,
                                    eff_ff == ff,
                                    false,
                                    egui::vec2(col3_w, small_btn_h),
                                )
                                .clicked()
                                {
                                    ctrl.update_selected_font_family(ff);
                                }
                            }
                        });
                        section_label_sized(ui, t, "Font size", lbl_sz);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap_x;
                            for (sz, lbl) in [(16.0, "S"), (20.0, "M"), (28.0, "L"), (36.0, "XL")] {
                                if seg_button(
                                    ui,
                                    icons,
                                    t,
                                    None,
                                    lbl,
                                    (eff_fs - sz).abs() < 0.5,
                                    false,
                                    egui::vec2(col4_w, small_btn_h),
                                )
                                .clicked()
                                {
                                    ctrl.update_selected_font_size(sz);
                                }
                            }
                        });
                        section_label_sized(ui, t, "Text align", lbl_sz);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap_x;
                            for align in ["left", "center", "right"] {
                                if seg_button(
                                    ui,
                                    icons,
                                    t,
                                    None,
                                    align,
                                    eff_align == align,
                                    false,
                                    egui::vec2(col3_w, small_btn_h),
                                )
                                .clicked()
                                {
                                    ctrl.update_selected_text_align(align);
                                }
                            }
                        });
                    }

                    if has_sel {
                        section_label_sized(ui, t, "Layers", lbl_sz);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap_x;
                            for (act, icon, tip) in [
                                (
                                    ZOrderAction::SendToBack,
                                    IconId::SendToBack,
                                    "Send to back (Ctrl+Shift+[)",
                                ),
                                (
                                    ZOrderAction::SendBackward,
                                    IconId::SendBackward,
                                    "Send backward (Ctrl+[)",
                                ),
                                (
                                    ZOrderAction::BringForward,
                                    IconId::BringForward,
                                    "Bring forward (Ctrl+])",
                                ),
                                (
                                    ZOrderAction::BringToFront,
                                    IconId::BringToFront,
                                    "Bring to front (Ctrl+Shift+])",
                                ),
                            ] {
                                if icon_tile_button(
                                    ui,
                                    icons,
                                    t,
                                    icon,
                                    false,
                                    egui::vec2(col4_w, btn_h),
                                    icon_sz,
                                    false,
                                )
                                .on_hover_text(tip)
                                .clicked()
                                {
                                    ctrl.zindex_action(act);
                                }
                            }
                        });

                        section_label_sized(ui, t, "Actions", lbl_sz);
                        let locked = sel_snapshot.iter().all(|e| e.locked);
                        let can_ungroup = sel_snapshot.iter().any(|e| !e.group_ids.is_empty());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap_x;
                            if icon_tile_button(
                                ui,
                                icons,
                                t,
                                IconId::Duplicate,
                                false,
                                egui::vec2(col4_w, btn_h),
                                icon_sz,
                                false,
                            )
                            .on_hover_text("Duplicate (Ctrl+D)")
                            .clicked()
                            {
                                ctrl.duplicate_selected(10.0, 10.0);
                            }
                            if can_ungroup {
                                if icon_tile_button(
                                    ui,
                                    icons,
                                    t,
                                    IconId::Ungroup,
                                    true,
                                    egui::vec2(col4_w, btn_h),
                                    icon_sz,
                                    false,
                                )
                                .on_hover_text("Ungroup (Ctrl+Shift+G)")
                                .clicked()
                                {
                                    ctrl.ungroup_selected();
                                }
                            } else if icon_tile_button(
                                ui,
                                icons,
                                t,
                                IconId::Group,
                                false,
                                egui::vec2(col4_w, btn_h),
                                icon_sz,
                                false,
                            )
                            .on_hover_text("Group (Ctrl+G)")
                            .clicked()
                            {
                                ctrl.group_selected();
                            }
                            if icon_tile_button(
                                ui,
                                icons,
                                t,
                                if locked { IconId::Lock } else { IconId::Unlock },
                                locked,
                                egui::vec2(col4_w, btn_h),
                                icon_sz,
                                false,
                            )
                            .on_hover_text(if locked { "Unlock" } else { "Lock" })
                            .clicked()
                            {
                                ctrl.toggle_selected_locked();
                            }
                            if icon_tile_button(
                                ui,
                                icons,
                                t,
                                IconId::Trash,
                                false,
                                egui::vec2(col4_w, btn_h),
                                icon_sz,
                                false,
                            )
                            .on_hover_text("Delete (Del)")
                            .clicked()
                            {
                                ctrl.delete_selected();
                            }
                        });

                        if seg_button(
                            ui,
                            icons,
                            t,
                            None,
                            "+ Add selection to library",
                            true,
                            false,
                            egui::vec2(panel_w, small_btn_h),
                        )
                        .clicked()
                        {
                            if let Err(err) = ctrl.add_selection_to_library() {
                                ctrl.status_message = Some(err);
                            }
                        }
                    }

                    section_label_sized(ui, t, "Canvas background", lbl_sz);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap_x;
                        for &hex in &DEFAULT_CANVAS_BACKGROUND_PICKS {
                            let active = ctrl.scene.view_background_color.eq_ignore_ascii_case(hex);
                            if color_swatch_button(
                                ui,
                                t,
                                hex,
                                active,
                                (swatch_sz - 1.0).max(16.0),
                                None,
                            )
                            .clicked()
                            {
                                ctrl.scene.view_background_color = hex.to_string();
                                ctrl.scene.bump_static_revision();
                            }
                        }
                    });
                });
        });

    let popover_x = props_area.response.rect.right() + 14.0;
    match picker.open_target {
        Some(ColorTarget::Stroke) => {
            render_color_popover(
                ctx,
                icons,
                t,
                ColorTarget::Stroke,
                &eff_stroke,
                popover_x,
                stroke_row_y - 14.0,
                picker,
                &mut |hex| ctrl.update_selected_stroke_color(hex),
            );
        }
        Some(ColorTarget::Background) => {
            render_color_popover(
                ctx,
                icons,
                t,
                ColorTarget::Background,
                &eff_bg,
                popover_x,
                bg_row_y - 14.0,
                picker,
                &mut |hex| ctrl.update_selected_background_color(hex),
            );
        }
        None => {
            picker.last_popover_rect = None;
            picker.last_trigger_rect = None;
        }
    }
}

pub fn render_library_panel(
    ctx: &egui::Context,
    ctrl: &EditorController,
    icons: &mut IconCache,
    t: &ThemePalette,
    metrics: &UiMetrics,
    state: &mut LibraryPanelState,
    thumb_cache: &mut LibraryThumbCache,
) -> LibraryUiAction {
    let mut act = LibraryUiAction {
        open_library: false,
        save_library: false,
        add_selection: false,
        insert_id: None,
        delete_id: None,
        rename_item: None,
    };

    let avail = ctx.available_rect();
    let lib_y = metrics.panel_top;
    let h_scale = metrics.chrome_scale;
    let lib_s = (h_scale / 1.40).clamp(0.58, 1.05);
    let panel_outer_w = (380.0 * lib_s)
        .min((avail.width() * 0.36).max(240.0))
        .round()
        .clamp(240.0, 396.0);
    let eff_s = (panel_outer_w / 380.0).clamp(0.58, 1.05);
    // Match Props panel padding, spacing, section labels, and control heights.
    let pad_x = (10.0 * h_scale).round().clamp(10.0, 15.0) as i8;
    let pad_y = (10.0 * h_scale).round().clamp(8.0, 14.0) as i8;
    let inner_w = (panel_outer_w - pad_x as f32 * 2.0).max(180.0);
    let gap_x = (6.0 * h_scale).round().clamp(5.0, 8.0);
    let gap_y = gap_x;
    let lbl_sz = (11.0 * h_scale).clamp(9.5, 15.0);
    let btn_h = (30.0 * h_scale)
        .round()
        .clamp(24.0, metrics.cluster.chip_height);
    let max_h = (avail.bottom() - lib_y - 72.0).clamp(240.0, 740.0);
    let target_h = (690.0 * eff_s).min(max_h).max(240.0);

    egui::Area::new(egui::Id::new("library_panel"))
        .anchor(egui::Align2::RIGHT_TOP, [-16.0, lib_y])
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            t.island_frame(RADIUS_PANEL, Margin::symmetric(pad_x, pad_y))
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.set_min_height((target_h - pad_y as f32 * 2.0).max(190.0));
                    ui.spacing_mut().item_spacing.y = gap_y;

                    section_label_sized(ui, t, "Library", lbl_sz);
                    render_library_top_bar(
                        ui, icons, t, state, inner_w, btn_h, gap_x, h_scale, &mut act,
                    );

                    let selected_count = ctrl.scene.selected_element_ids.len();
                    if selected_count > 0 {
                        render_selection_save_strip(
                            ui,
                            icons,
                            t,
                            inner_w,
                            btn_h,
                            selected_count,
                            &mut act,
                        );
                    }

                    let query = state.search_query.trim().to_ascii_lowercase();
                    // Defensive filter: a malformed item (empty elements, only
                    // deleted elements, or an empty id) must never reach tile
                    // rendering. Such items are skipped here and reported once.
                    let valid_items: Vec<(usize, &drawcraft_core::library::LibraryItem)> = ctrl
                        .library_items
                        .iter()
                        .enumerate()
                        .filter(|(idx, item)| {
                            let usable = !item.id.trim().is_empty()
                                && item.elements.iter().any(|el| !el.is_deleted);
                            if !usable && state.render_error.is_none() {
                                state.render_error = Some(format!(
                                    "Skipped a damaged library item ('{}'). It was left out of the list; the rest of your library is unaffected.",
                                    library_item_display_name(item, *idx)
                                ));
                            }
                            usable
                        })
                        .collect();
                    let indexed_items: Vec<(usize, &drawcraft_core::library::LibraryItem)> = valid_items
                        .iter()
                        .copied()
                        .filter(|(idx, item)| {
                            if query.is_empty() {
                                return true;
                            }
                            let name = library_item_display_name(item, *idx).to_ascii_lowercase();
                            if name.contains(&query) {
                                return true;
                            }
                            item.elements.iter().any(|el| {
                                el.text
                                    .as_deref()
                                    .is_some_and(|txt| txt.to_ascii_lowercase().contains(&query))
                            })
                        })
                        .collect();

                    let used_top = lbl_sz
                        + gap_y
                        + btn_h
                        + if selected_count > 0 {
                            btn_h + gap_y
                        } else {
                            0.0
                        }
                        + gap_y * 3.0
                        + lbl_sz;
                    let body_max_h = (max_h - pad_y as f32 * 2.0 - used_top).max(130.0);

                    if let Some(err) = &state.render_error {
                        ui.label(
                            egui::RichText::new(err.clone())
                                .size((FONT_CAPTION * eff_s).clamp(9.5, FONT_BODY))
                                .color(t.danger),
                        );
                        ui.add_space((4.0 * eff_s).round());
                    }

                    if indexed_items.is_empty()
                        && (state.render_error.is_some() || !valid_items.is_empty())
                    {
                        render_library_error_state(
                            ui,
                            icons,
                            t,
                            inner_w,
                            btn_h,
                            eff_s,
                            body_max_h.min(340.0 * eff_s),
                            &mut state.render_error,
                        );
                    } else if indexed_items.is_empty() {
                        render_library_empty_state(
                            ui,
                            icons,
                            t,
                            inner_w,
                            btn_h,
                            eff_s,
                            body_max_h.min(340.0 * eff_s),
                            selected_count > 0,
                            !ctrl.library_items.is_empty(),
                            state,
                            &mut act,
                        );
                    } else {
                        section_label_sized(
                            ui,
                            t,
                            &format!("Saved items ({})", indexed_items.len()),
                            lbl_sz,
                        );
                        render_library_tile_grid(
                            ctx,
                            ui,
                            icons,
                            t,
                            ctrl.scene.dark_mode,
                            eff_s,
                            gap_x,
                            body_max_h,
                            &indexed_items,
                            state,
                            thumb_cache,
                            &mut act,
                        );
                    }
                });
        });

    act
}

fn library_action_button(
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    t: &ThemePalette,
    label: &str,
    size: egui::Vec2,
    primary_filled: bool,
) -> egui::Response {
    seg_button(ui, icons, t, None, label, false, primary_filled, size)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[allow(clippy::too_many_arguments)]
fn render_library_top_bar(
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    t: &ThemePalette,
    state: &mut LibraryPanelState,
    inner_w: f32,
    btn_h: f32,
    gap: f32,
    h_scale: f32,
    act: &mut LibraryUiAction,
) {
    let open_w = (48.0 * h_scale).round().clamp(44.0, 72.0);
    let save_w = open_w;
    let (row_rect, _) = ui.allocate_exact_size(egui::vec2(inner_w, btn_h), Sense::hover());
    let save_rect = egui::Rect::from_min_size(
        egui::pos2(row_rect.right() - save_w, row_rect.top()),
        egui::vec2(save_w, btn_h),
    );
    let open_rect = egui::Rect::from_min_size(
        egui::pos2(save_rect.left() - gap - open_w, row_rect.top()),
        egui::vec2(open_w, btn_h),
    );
    let search_rect = egui::Rect::from_min_max(
        row_rect.min,
        egui::pos2(
            (open_rect.left() - gap).max(row_rect.left() + 80.0),
            row_rect.bottom(),
        ),
    );

    let icon_sz = (14.0 * (h_scale / 1.15)).clamp(12.0, 16.0);
    let pad_x = (10.0 * (h_scale / 1.15)).round().clamp(8.0, 12.0);
    let edit_id = ui.id().with("library_search_input");
    let is_focused = ui.ctx().memory(|m| m.has_focus(edit_id));
    ui.painter()
        .rect_filled(search_rect, CornerRadius::same(RADIUS_INPUT), t.island_alt);
    ui.painter().rect_stroke(
        search_rect,
        CornerRadius::same(RADIUS_INPUT),
        Stroke::new(
            BORDER_WIDTH,
            if is_focused {
                t.selected_outline
            } else {
                t.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    if is_focused {
        t.paint_focus_ring(ui.painter(), search_rect, RADIUS_INPUT);
    }
    icons.draw(
        ui,
        IconId::Search,
        egui::pos2(
            search_rect.left() + pad_x + icon_sz * 0.5,
            search_rect.center().y,
        ),
        icon_sz,
        t.muted,
    );

    let has_query = !state.search_query.is_empty();
    let clear_w = if has_query {
        (18.0 * (h_scale / 1.15)).round().clamp(16.0, 22.0)
    } else {
        0.0
    };
    let edit_left = search_rect.left() + pad_x + icon_sz + (7.0 * (h_scale / 1.15)).round();
    let edit_right = (search_rect.right() - pad_x * 0.6 - clear_w).max(edit_left + 20.0);
    let font_sz = (btn_h * 0.36).clamp(11.0, 15.0);
    let edit_rect = egui::Rect::from_min_max(
        egui::pos2(edit_left, search_rect.center().y - font_sz * 0.72),
        egui::pos2(edit_right, search_rect.center().y + font_sz * 0.72),
    );
    let mut edit_ui = ui.new_child(egui::UiBuilder::new().max_rect(edit_rect));
    edit_ui.add_sized(
        edit_rect.size(),
        egui::TextEdit::singleline(&mut state.search_query)
            .id(edit_id)
            .frame(false)
            .font(FontId::proportional(font_sz))
            .hint_text(
                egui::RichText::new("Search library...")
                    .size(font_sz)
                    .color(t.muted),
            ),
    );

    if has_query {
        let clear_rect = egui::Rect::from_center_size(
            egui::pos2(
                search_rect.right() - pad_x * 0.6 - clear_w * 0.4,
                search_rect.center().y,
            ),
            egui::vec2(clear_w, clear_w),
        );
        let clear_resp = ui
            .interact(
                clear_rect,
                ui.id().with("library_search_clear"),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Clear search");
        let col = if clear_resp.hovered() {
            t.text
        } else {
            t.muted
        };
        paint_close_glyph(
            ui.painter(),
            clear_rect.center(),
            (3.6 * (h_scale / 1.15)).clamp(3.2, 4.4),
            Stroke::new(1.4_f32, col),
        );
        if clear_resp.clicked() {
            state.search_query.clear();
        }
    }

    let mut open_ui = ui.new_child(egui::UiBuilder::new().max_rect(open_rect));
    if library_action_button(&mut open_ui, icons, t, "Open", open_rect.size(), false)
        .on_hover_text("Open library (.drawcraftlib / .excalidrawlib)")
        .clicked()
    {
        act.open_library = true;
    }

    let mut save_ui = ui.new_child(egui::UiBuilder::new().max_rect(save_rect));
    if library_action_button(&mut save_ui, icons, t, "Save", save_rect.size(), false)
        .on_hover_text("Save library (.drawcraftlib)")
        .clicked()
    {
        act.save_library = true;
    }
}

fn render_selection_save_strip(
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    t: &ThemePalette,
    inner_w: f32,
    btn_h: f32,
    selected_count: usize,
    act: &mut LibraryUiAction,
) {
    let label = if selected_count == 1 {
        "+ Save selected shape to library".to_string()
    } else {
        format!("+ Save {selected_count} selected shapes to library")
    };
    if seg_button(
        ui,
        icons,
        t,
        None,
        &label,
        true,
        false,
        egui::vec2(inner_w, btn_h),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .clicked()
    {
        act.add_selection = true;
    }
}

#[allow(clippy::too_many_arguments)]
/// Graceful error/empty state shared by the damaged-library path: explains
/// what happened in plain words and offers a way back, instead of crashing.
fn render_library_error_state(
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    t: &ThemePalette,
    inner_w: f32,
    btn_h: f32,
    eff_s: f32,
    area_h: f32,
    render_error: &mut Option<String>,
) {
    ui.vertical(|ui| {
        ui.set_width(inner_w);
        ui.add_space((area_h * 0.24).max(16.0));
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = (8.0 * eff_s).round();
            ui.label(
                egui::RichText::new("Library problem")
                    .size((FONT_HEADING * eff_s).clamp(11.0, 14.5))
                    .strong()
                    .color(t.danger),
            );
            let detail = render_error
                .clone()
                .unwrap_or_else(|| "No usable items were found.".to_string());
            ui.label(
                egui::RichText::new(detail)
                    .size((FONT_CAPTION * eff_s).clamp(9.5, FONT_BODY))
                    .color(t.muted),
            );
            ui.label(
                egui::RichText::new("Close the panel and keep working \u{2014} the rest of the app is unaffected. You can also try opening a different library file.")
                    .size((FONT_CAPTION * eff_s).clamp(9.5, FONT_BODY))
                    .color(t.muted),
            );
            ui.add_space(4.0);
            if library_action_button(
                ui,
                icons,
                t,
                "Dismiss",
                egui::vec2((104.0 * eff_s).round(), btn_h),
                false,
            )
            .clicked()
            {
                *render_error = None;
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn render_library_empty_state(
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    t: &ThemePalette,
    inner_w: f32,
    btn_h: f32,
    eff_s: f32,
    area_h: f32,
    can_add: bool,
    has_items_total: bool,
    state: &mut LibraryPanelState,
    act: &mut LibraryUiAction,
) {
    ui.vertical(|ui| {
        ui.set_width(inner_w);
        ui.add_space((area_h * 0.24).max(16.0));
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = (8.0 * eff_s).round();
            if has_items_total {
                ui.label(
                    egui::RichText::new("No matching items")
                        .size((FONT_HEADING * eff_s).clamp(11.0, 14.5))
                        .strong()
                        .color(t.text),
                );
                ui.label(
                    egui::RichText::new("Try a different search term")
                        .size((FONT_CAPTION * eff_s).clamp(10.0, FONT_BODY))
                        .color(t.muted),
                );
                ui.add_space(4.0);
                if library_action_button(
                    ui,
                    icons,
                    t,
                    "Clear search",
                    egui::vec2((104.0 * eff_s).round(), btn_h),
                    false,
                )
                .clicked()
                {
                    state.search_query.clear();
                }
            } else {
                // Subtle dotted-tile mini preview vignette
                let vig_w = (116.0 * eff_s).round();
                let vig_h = (74.0 * eff_s).round();
                let (vig_rect, _) =
                    ui.allocate_exact_size(egui::vec2(vig_w, vig_h), Sense::hover());
                paint_empty_tile_vignette(ui.painter(), vig_rect, t, eff_s);
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new("No saved items yet")
                        .size((FONT_HEADING * eff_s).clamp(11.0, 14.5))
                        .strong()
                        .color(t.text),
                );
                ui.label(
                    egui::RichText::new("Select shapes on canvas to save, or open a pack")
                        .size((FONT_CAPTION * eff_s).clamp(9.5, FONT_BODY))
                        .color(t.muted),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let open_btn_w = (96.0 * eff_s).round();
                    let save_sel_w = (126.0 * eff_s).round();
                    let total_w = if can_add {
                        save_sel_w + (8.0 * eff_s) + open_btn_w
                    } else {
                        open_btn_w
                    };
                    let lead = ((ui.available_width() - total_w) * 0.5).max(0.0);
                    ui.add_space(lead);
                    if can_add
                        && library_action_button(
                            ui,
                            icons,
                            t,
                            "+ Save selection",
                            egui::vec2(save_sel_w, btn_h),
                            true,
                        )
                        .clicked()
                    {
                        act.add_selection = true;
                    }
                    if library_action_button(
                        ui,
                        icons,
                        t,
                        "Open file...",
                        egui::vec2(open_btn_w, btn_h),
                        false,
                    )
                    .clicked()
                    {
                        act.open_library = true;
                    }
                });
            }
        });
    });
}

fn paint_empty_tile_vignette(
    painter: &egui::Painter,
    rect: egui::Rect,
    t: &ThemePalette,
    eff_s: f32,
) {
    painter.rect_filled(rect, CornerRadius::same(RADIUS_PANEL), t.card_well);
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_PANEL),
        Stroke::new(BORDER_WIDTH, t.border),
        egui::StrokeKind::Inside,
    );
    paint_tile_dot_grid(
        &painter.with_clip_rect(rect),
        rect,
        t.card_dot,
        (14.0 * eff_s).clamp(10.0, 16.0),
    );

    // Tiny neutral wireframe diagram silhouettes inside the dotted vignette
    let wire_stroke = Stroke::new(1.3_f32, t.muted.gamma_multiply(0.55));
    let rect_a = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 18.0 * eff_s, rect.top() + 16.0 * eff_s),
        egui::vec2(30.0 * eff_s, 18.0 * eff_s),
    );
    painter.rect_filled(rect_a, CornerRadius::same(4), t.island.gamma_multiply(0.85));
    painter.rect_stroke(
        rect_a,
        CornerRadius::same(4),
        wire_stroke,
        egui::StrokeKind::Inside,
    );

    let p1 = egui::pos2(rect_a.right(), rect_a.center().y);
    let p2 = egui::pos2(rect_a.right() + 14.0 * eff_s, rect_a.center().y);
    let p3 = egui::pos2(rect_a.right() + 14.0 * eff_s, rect.top() + 48.0 * eff_s);
    let p4 = egui::pos2(rect_a.right() + 24.0 * eff_s, rect.top() + 48.0 * eff_s);
    painter.line_segment([p1, p2], wire_stroke);
    painter.line_segment([p2, p3], wire_stroke);
    painter.line_segment([p3, p4], wire_stroke);

    let pill = egui::Rect::from_min_size(
        egui::pos2(p4.x, rect.top() + 39.0 * eff_s),
        egui::vec2(30.0 * eff_s, 18.0 * eff_s),
    );
    painter.rect_filled(pill, CornerRadius::same(9), t.island.gamma_multiply(0.85));
    painter.rect_stroke(
        pill,
        CornerRadius::same(9),
        wire_stroke,
        egui::StrokeKind::Inside,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_library_tile_grid(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    t: &ThemePalette,
    dark_mode: bool,
    eff_s: f32,
    gap_x: f32,
    max_height: f32,
    items: &[(usize, &drawcraft_core::library::LibraryItem)],
    state: &mut LibraryPanelState,
    thumb_cache: &mut LibraryThumbCache,
    act: &mut LibraryUiAction,
) {
    let col_gap = gap_x;
    let row_gap = gap_x;

    ui.scope(|ui| {
        ui.spacing_mut().scroll = egui::style::ScrollStyle::floating();
        egui::ScrollArea::vertical()
            .id_salt("library_tiles_scroll")
            .max_height(max_height)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = row_gap;
                let avail_w = ui.available_width().floor();
                let tile_w = ((avail_w - col_gap) * 0.5).floor().max(84.0);
                let actual_col_gap = (avail_w - tile_w * 2.0).max(col_gap);
                let tile_h = (tile_w * (106.0 / 166.0)).round().max(58.0);

                for chunk in items.chunks(2) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = actual_col_gap;
                        for &(orig_idx, item) in chunk {
                            render_library_tile(
                                ctx,
                                ui,
                                icons,
                                t,
                                dark_mode,
                                eff_s,
                                tile_w,
                                tile_h,
                                orig_idx,
                                item,
                                state,
                                thumb_cache,
                                act,
                            );
                        }
                    });
                }
            });
    });
}

#[allow(clippy::too_many_arguments)]
fn render_library_tile(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    t: &ThemePalette,
    dark_mode: bool,
    eff_s: f32,
    tile_w: f32,
    tile_h: f32,
    orig_idx: usize,
    item: &drawcraft_core::library::LibraryItem,
    state: &mut LibraryPanelState,
    thumb_cache: &mut LibraryThumbCache,
    act: &mut LibraryUiAction,
) {
    let dpr = ctx.pixels_per_point().max(1.0);
    let dpr_key = (dpr * 100.0).round() as u32;
    let key = (item.id.clone(), dark_mode, dpr_key);
    let tex_opt = thumb_cache
        .entry(key)
        .or_insert_with(|| render_library_thumbnail(ctx, &item.elements, dark_mode, &item.id, dpr));

    let display_name = library_item_display_name(item, orig_idx);
    let title_h = (20.0 * eff_s).round().clamp(16.0, 22.0);
    let label_gap = (5.0 * eff_s).round().clamp(4.0, 7.0);

    ui.vertical(|ui| {
        ui.set_width(tile_w);
        ui.spacing_mut().item_spacing.y = label_gap;

        let (tile_rect, _) = ui.allocate_exact_size(egui::vec2(tile_w, tile_h), Sense::hover());
        let pointer_in_tile = ctx
            .pointer_hover_pos()
            .is_some_and(|p| tile_rect.contains(p));

        let tile_bg = if pointer_in_tile {
            t.card_well_hover
        } else {
            t.card_well
        };
        let tile_border = if pointer_in_tile {
            t.hover_outline
        } else {
            t.border
        };
        ui.painter()
            .rect_filled(tile_rect, CornerRadius::same(RADIUS_WIDGET), tile_bg);
        paint_tile_dot_grid(
            &ui.painter().with_clip_rect(tile_rect),
            tile_rect,
            t.card_dot,
            (16.0 * eff_s).clamp(11.0, 18.0),
        );

        let img_rect = tile_rect.shrink((7.0 * eff_s).round());
        if let Some(tex) = tex_opt.as_ref() {
            ui.painter().image(
                tex.id(),
                img_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            let fallback_sz = (24.0 * eff_s).clamp(18.0, 28.0);
            icons.draw(ui, IconId::Image, img_rect.center(), fallback_sz, t.muted);
        }

        ui.painter().rect_stroke(
            tile_rect,
            CornerRadius::same(RADIUS_WIDGET),
            Stroke::new(BORDER_WIDTH, tile_border),
            egui::StrokeKind::Inside,
        );

        // Interaction handling: allocate base tile click first, then top-right buttons cleanly
        let tile_resp = ui
            .interact(
                tile_rect,
                ui.id().with(("lib_tile_click", &item.id)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);

        let mut del_clicked = false;
        let mut plus_clicked = false;
        if pointer_in_tile {
            let plus_sz = (24.0 * eff_s).round().clamp(18.0, 26.0);
            let del_sz = (22.0 * eff_s).round().clamp(17.0, 24.0);
            let inset = (6.0 * eff_s).round();
            let plus_rect = egui::Rect::from_min_size(
                egui::pos2(tile_rect.right() - inset - plus_sz, tile_rect.top() + inset),
                egui::vec2(plus_sz, plus_sz),
            );
            let del_rect = egui::Rect::from_min_size(
                egui::pos2(
                    plus_rect.left() - (4.0 * eff_s).round() - del_sz,
                    tile_rect.top() + inset + (plus_sz - del_sz) * 0.5,
                ),
                egui::vec2(del_sz, del_sz),
            );

            let del_resp = ui
                .interact(
                    del_rect,
                    ui.id().with(("lib_tile_del", &item.id)),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Remove");
            let _ = paint_chip_chrome(
                ui,
                del_rect,
                &del_resp,
                t,
                RADIUS_WIDGET,
                false,
                false,
                false,
            );
            icons.draw(
                ui,
                IconId::Trash,
                del_rect.center(),
                (del_sz * 0.54).clamp(10.0, 14.0),
                t.danger,
            );
            del_clicked = del_resp.clicked();

            let plus_resp = ui
                .interact(
                    plus_rect,
                    ui.id().with(("lib_tile_plus", &item.id)),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Insert on canvas");
            let plus_fg = paint_chip_chrome(
                ui,
                plus_rect,
                &plus_resp,
                t,
                RADIUS_WIDGET,
                false,
                true,
                false,
            );
            paint_plus_glyph(
                ui.painter(),
                plus_rect.center(),
                (plus_sz * 0.22).clamp(4.0, 6.0),
                Stroke::new(1.8_f32, plus_fg),
            );
            plus_clicked = plus_resp.clicked();
        }

        if del_clicked {
            act.delete_id = Some(item.id.clone());
        } else if plus_clicked || tile_resp.clicked() {
            act.insert_id = Some(item.id.clone());
        }

        // External title below tile (double-click to rename inline)
        let is_renaming = state.renaming_id.as_deref() == Some(item.id.as_str());
        let title_sz = (FONT_CAPTION * eff_s).clamp(10.5, FONT_BODY);
        if is_renaming {
            let rename_id = ui.id().with(("lib_rename_edit", &item.id));
            let resp = ui.add_sized(
                egui::vec2(tile_w, title_h),
                egui::TextEdit::singleline(&mut state.rename_buf)
                    .id(rename_id)
                    .font(FontId::proportional(title_sz)),
            );
            if state.request_rename_focus {
                resp.request_focus();
                state.request_rename_focus = false;
            }
            let commit_key = ui.input(|i| i.key_pressed(egui::Key::Enter));
            let cancel_key = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if cancel_key {
                state.renaming_id = None;
            } else if commit_key || resp.lost_focus() {
                act.rename_item = Some((item.id.clone(), state.rename_buf.clone()));
                state.renaming_id = None;
            }
        } else {
            let (title_rect, title_resp) =
                ui.allocate_exact_size(egui::vec2(tile_w, title_h), Sense::click());
            let font = FontId::proportional(title_sz);
            let title_col = if pointer_in_tile || title_resp.hovered() {
                t.primary
            } else {
                t.text
            };
            let clipped_painter = ui.painter().with_clip_rect(title_rect);
            clipped_painter.text(
                egui::pos2(title_rect.left() + 3.0, title_rect.center().y),
                egui::Align2::LEFT_CENTER,
                &display_name,
                font,
                title_col,
            );
            if title_resp
                .clone()
                .on_hover_cursor(egui::CursorIcon::Text)
                .on_hover_text("Double-click to rename")
                .double_clicked()
            {
                state.renaming_id = Some(item.id.clone());
                state.rename_buf = display_name;
                state.request_rename_focus = true;
            }
        }
    });
}

fn paint_tile_dot_grid(painter: &egui::Painter, rect: egui::Rect, col: Color32, step: f32) {
    let start_x = rect.left() + step * 0.75;
    let start_y = rect.top() + step * 0.75;
    let mut x = start_x;
    while x < rect.right() - 4.0 {
        let mut y = start_y;
        while y < rect.bottom() - 4.0 {
            painter.circle_filled(egui::pos2(x, y), 0.85, col);
            y += step;
        }
        x += step;
    }
}

fn paint_plus_glyph(painter: &egui::Painter, c: egui::Pos2, arm: f32, stroke: Stroke) {
    painter.line_segment(
        [egui::pos2(c.x - arm, c.y), egui::pos2(c.x + arm, c.y)],
        stroke,
    );
    painter.line_segment(
        [egui::pos2(c.x, c.y - arm), egui::pos2(c.x, c.y + arm)],
        stroke,
    );
}

fn paint_close_glyph(painter: &egui::Painter, c: egui::Pos2, arm: f32, stroke: Stroke) {
    painter.line_segment(
        [
            egui::pos2(c.x - arm, c.y - arm),
            egui::pos2(c.x + arm, c.y + arm),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(c.x + arm, c.y - arm),
            egui::pos2(c.x - arm, c.y + arm),
        ],
        stroke,
    );
}

fn library_item_display_name(item: &drawcraft_core::library::LibraryItem, index: usize) -> String {
    if let Some(name) = item
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return name.to_string();
    }
    for el in &item.elements {
        if el.is_frame_like() {
            let ft = get_frame_like_title(el).trim();
            if !ft.is_empty() && !ft.eq_ignore_ascii_case("frame") {
                return ft.to_string();
            }
        }
    }
    if item.elements.len() == 1 {
        let el = &item.elements[0];
        let kind_label = match el.kind.as_str() {
            "rectangle" => "Rectangle",
            "diamond" => "Diamond",
            "ellipse" => "Ellipse",
            "arrow" => "Arrow",
            "line" => "Line",
            "text" => "Text snippet",
            "freedraw" => "Sketch",
            "image" => "Image",
            "frame" => "Frame",
            _ => "Shape",
        };
        return format!("{kind_label} {}", index + 1);
    }
    format!("Snippet {}", index + 1)
}

fn render_library_thumbnail_image(
    elements: &[drawcraft_core::Element],
    dark_mode: bool,
    dpr: f32,
) -> Option<egui::ColorImage> {
    const TEX_W: f32 = 332.0;
    const TEX_H: f32 = 212.0;

    // Error boundary: a single damaged item (empty, deleted-only, or with
    // degenerate geometry) degrades to None so the tile displays a fallback icon.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let live: Vec<drawcraft_core::Element> = elements
            .iter()
            .filter(|el| !el.is_deleted)
            .cloned()
            .collect();
        if live.is_empty() || live.len() > 5_000 {
            return None;
        }
        let mut mini = Scene::new();
        mini.elements = live;
        mini.dark_mode = dark_mode;
        mini.view_background_color = "transparent".to_string();
        let bounds = get_common_bounds(mini.elements.iter())?;
        if !bounds.iter().all(|v| v.is_finite()) {
            return None;
        }
        let bw = (bounds[2] - bounds[0]).max(1.0);
        let bh = (bounds[3] - bounds[1]).max(1.0);
        let pad = bw.max(bh) * 0.20;
        let eff_pad_w = (bw + pad * 2.0).max(1.0);
        let eff_pad_h = (bh + pad * 2.0).max(1.0);
        let zoom = (TEX_W as f64 / eff_pad_w)
            .min(TEX_H as f64 / eff_pad_h)
            .clamp(0.01, 4.0);
        mini.camera.zoom = zoom;
        // scene_to_screen(x, y) = ((x + scroll_x) * zoom, (y + scroll_y) * zoom).
        // To center the item bounds in the thumbnail, scroll = half_view / zoom - center.
        mini.camera.scroll_x = TEX_W as f64 / (2.0 * zoom) - (bounds[0] + bounds[2]) * 0.5;
        mini.camera.scroll_y = TEX_H as f64 / (2.0 * zoom) - (bounds[1] + bounds[3]) * 0.5;

        let mut renderer = Renderer::new();
        let pm = renderer.render(
            &mini,
            &InteractiveOverlay::default(),
            TEX_W,
            TEX_H,
            dpr.clamp(1.0, 4.0),
        )?;
        let has_visible_pixels = pm.data().as_chunks::<4>().0.iter().any(|px| px[3] > 0);
        if !has_visible_pixels {
            return None;
        }
        Some(egui::ColorImage::from_rgba_unmultiplied(
            [pm.width() as usize, pm.height() as usize],
            pm.data(),
        ))
    }))
    .ok()
    .flatten()
}

fn render_library_thumbnail(
    ctx: &egui::Context,
    elements: &[drawcraft_core::Element],
    dark_mode: bool,
    item_id: &str,
    dpr: f32,
) -> Option<egui::TextureHandle> {
    let image = render_library_thumbnail_image(elements, dark_mode, dpr)?;
    Some(ctx.load_texture(
        format!("lib_thumb_{item_id}_{dark_mode}_{:.2}", dpr),
        image,
        egui::TextureOptions::LINEAR,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_picker_hex_and_recent_history() {
        assert_eq!(normalize_hex_input("3bc9db").as_deref(), Some("#3bc9db"));
        assert_eq!(normalize_hex_input("#ABC").as_deref(), Some("#aabbcc"));
        assert_eq!(
            normalize_hex_input("transparent").as_deref(),
            Some("transparent")
        );
        assert_eq!(normalize_hex_input("xyz"), None);

        let mut state = ColorPickerState::default();
        state.record_custom_color("#3bc9db");
        state.record_custom_color("#ff8787");
        assert_eq!(state.recent_custom_colors[0], "#ff8787");
        assert_eq!(state.recent_custom_colors[1], "#3bc9db");
    }

    #[test]
    fn library_item_display_names() {
        let rect = drawcraft_core::Element {
            kind: "rectangle".to_string(),
            ..Default::default()
        };
        let single = drawcraft_core::library::LibraryItem {
            id: "1".into(),
            status: "unpublished".into(),
            elements: vec![rect.clone()],
            created: 0,
            name: None,
        };
        assert_eq!(library_item_display_name(&single, 0), "Rectangle 1");

        let named = drawcraft_core::library::LibraryItem {
            name: Some("  Auth Branch ".into()),
            ..single.clone()
        };
        assert_eq!(library_item_display_name(&named, 0), "Auth Branch");

        let multi = drawcraft_core::library::LibraryItem {
            elements: vec![rect.clone(), rect],
            ..single
        };
        assert_eq!(library_item_display_name(&multi, 2), "Snippet 3");
    }

    #[test]
    fn library_thumbnails_render_centered_off_origin_and_at_hidpi() {
        let mut el = drawcraft_core::Element {
            kind: "rectangle".to_string(),
            x: 21801.0,
            y: 719.5,
            width: 50.0,
            height: 30.0,
            stroke_color: "#c92a2a".to_string(),
            background_color: "#e64980".to_string(),
            ..Default::default()
        };
        for dark in [false, true] {
            let img_1x = render_library_thumbnail_image(&[el.clone()], dark, 1.0)
                .expect("thumbnail should render visible pixels for off-origin item");
            assert_eq!(img_1x.size, [332, 212]);
            let visible_1x = img_1x.pixels.iter().filter(|p| p.a() > 0).count();
            assert!(
                visible_1x > 100,
                "expected >100 visible pixels in thumbnail (dark={dark}), got {visible_1x}"
            );

            let img_2x = render_library_thumbnail_image(&[el.clone()], dark, 2.0)
                .expect("HiDPI thumbnail should render");
            assert_eq!(img_2x.size, [664, 424]);
        }

        el.is_deleted = true;
        assert!(render_library_thumbnail_image(&[el], false, 1.0).is_none());
    }
}
