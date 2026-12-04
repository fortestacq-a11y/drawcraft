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

use crate::icons::{icon_tile_button, seg_button, IconCache, IconId};
use crate::interaction::{EditorController, Tool};
use crate::theme::{ThemePalette, UiMetrics};

pub struct LibraryUiAction {
    pub open_library: bool,
    pub save_library: bool,
    pub add_selection: bool,
    pub insert_id: Option<String>,
    pub delete_id: Option<String>,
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

fn paint_transparent_checker(painter: &egui::Painter, rect: egui::Rect, radius: CornerRadius, t: &ThemePalette) {
    painter.rect_filled(rect, radius, t.island);
    let cells = 3;
    let step_x = rect.width() / cells as f32;
    let step_y = rect.height() / cells as f32;
    let check_col = if t.dark_mode {
        Color32::from_rgb(64, 64, 74)
    } else {
        Color32::from_rgb(225, 225, 232)
    };
    for r in 0..cells {
        for c in 0..cells {
            if (r + c) % 2 == 0 {
                let cell = egui::Rect::from_min_max(
                    egui::pos2(rect.left() + c as f32 * step_x + 1.0, rect.top() + r as f32 * step_y + 1.0),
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
    ui.label(egui::RichText::new(label).size(size).strong().color(t.muted));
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
        let trigger_resp = color_swatch_button(
            ui,
            t,
            current,
            is_open,
            swatch_size,
            None,
        )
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
                        .size(13.5)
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
                        .size(13.5)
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
                                    && active_shades.iter().any(|s| s.eq_ignore_ascii_case(current)));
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
                        .size(13.5)
                        .strong()
                        .color(t.text),
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    for (idx, shade_hex) in active_shades.iter().enumerate() {
                        let hint = format!("↑{}", idx + 1);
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
                        .size(13.5)
                        .strong()
                        .color(t.text),
                );
                egui::Frame {
                    inner_margin: Margin::symmetric(10, 6),
                    corner_radius: CornerRadius::same(8),
                    fill: t.island_alt,
                    stroke: Stroke::new(1.0_f32, t.border),
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.set_width(194.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(
                            egui::RichText::new("#")
                                .size(14.5)
                                .strong()
                                .color(t.muted),
                        );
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
                        if let Some(&(hex, _, fam)) = POPOVER_GRID.iter().find(|&&(_, k, _)| k == ch) {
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
    painter.rect_filled(rect, CornerRadius::same(7), bg);
    if active {
        painter.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0_f32, t.primary),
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
    let eff_fill = first.map(|e| e.fill_style).unwrap_or(ctrl.current_fill_style);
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

    // Scale Props cleanly ~1.4x on spacious screens while fitting vertically on smaller windows with zero scrollbar
    let panel_y = metrics.panel_top;
    let avail_h = (ctx.available_rect().bottom() - panel_y - 72.0).max(200.0);
    let mut base_est_h = 450.0_f32;
    if selected_frame.is_some() {
        base_est_h += 76.0;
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

    let mut stroke_row_y = panel_y;
    let mut bg_row_y = panel_y + 62.0;

    let props_area = egui::Area::new(egui::Id::new("properties_panel"))
        .fixed_pos([16.0, panel_y])
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            t.island_frame(10, Margin::symmetric(pad_x, pad_y))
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

                    if show_text {
                        section_label_sized(ui, t, "Font family", lbl_sz);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(gap_x, (gap_y * 0.8).max(2.0));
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
                                (ZOrderAction::SendToBack, IconId::SendToBack, "Send to back (Ctrl+Shift+[)"),
                                (ZOrderAction::SendBackward, IconId::SendBackward, "Send backward (Ctrl+[)"),
                                (ZOrderAction::BringForward, IconId::BringForward, "Bring forward (Ctrl+])"),
                                (ZOrderAction::BringToFront, IconId::BringToFront, "Bring to front (Ctrl+Shift+])"),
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
    thumb_cache: &mut HashMap<(String, bool), egui::TextureHandle>,
) -> LibraryUiAction {
    let mut act = LibraryUiAction {
        open_library: false,
        save_library: false,
        add_selection: false,
        insert_id: None,
        delete_id: None,
    };

    let avail = ctx.available_rect();
    let lib_y = metrics.panel_top;
    let lib_w = (348.0 * (metrics.chrome_scale / 1.40)).clamp(270.0, 360.0);
    let max_h = (avail.bottom() - lib_y - 84.0).clamp(240.0, 780.0);

    egui::Area::new(egui::Id::new("library_panel"))
        .anchor(egui::Align2::RIGHT_TOP, [-16.0, lib_y])
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            t.island_frame(10, Margin::same(16)).show(ui, |ui| {
                ui.set_width(lib_w);
                ui.set_min_height((max_h * 0.52).clamp(220.0, 360.0));
                ui.spacing_mut().item_spacing.y = 12.0;

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Library")
                            .size(19.0)
                            .strong()
                            .color(t.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if seg_button(
                            ui,
                            icons,
                            t,
                            Some(IconId::SaveFloppy),
                            "Save",
                            false,
                            false,
                            egui::vec2(88.0, 36.0),
                        )
                        .clicked()
                        {
                            act.save_library = true;
                        }
                        if seg_button(
                            ui,
                            icons,
                            t,
                            Some(IconId::LoadFolder),
                            "Open",
                            false,
                            false,
                            egui::vec2(88.0, 36.0),
                        )
                        .clicked()
                        {
                            act.open_library = true;
                        }
                    });
                });

                let can_add = !ctrl.scene.selected_element_ids.is_empty();
                let resp = seg_button(
                    ui,
                    icons,
                    t,
                    None,
                    "+ Add selection to library",
                    can_add,
                    false,
                    egui::vec2(lib_w, 42.0),
                );
                if can_add && resp.clicked() {
                    act.add_selection = true;
                }

                if ctrl.library_items.is_empty() {
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(
                            "No library items yet.\nLoad a .drawcraftlib or .excalidrawlib file,\nor select shapes and click Add.",
                        )
                        .size(14.0)
                        .color(t.muted),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .max_height((max_h - 118.0).max(180.0))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 10.0;
                            let card_w = (lib_w - 8.0).max(240.0);
                            for item in &ctrl.library_items {
                                let key = (item.id.clone(), ctrl.scene.dark_mode);
                                let tex = thumb_cache.entry(key).or_insert_with(|| {
                                    render_library_thumbnail(
                                        ctx,
                                        &item.elements,
                                        ctrl.scene.dark_mode,
                                        &item.id,
                                    )
                                });
                                egui::Frame {
                                    inner_margin: Margin::same(12),
                                    corner_radius: CornerRadius::same(10),
                                    fill: t.island_alt,
                                    stroke: Stroke::new(1.0_f32, t.border),
                                    ..Default::default()
                                }
                                .show(ui, |ui| {
                                    ui.set_width(card_w - 24.0);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 12.0;
                                        let thumb_sz = egui::vec2(118.0, 104.0);
                                        let (thumb_rect, thumb_resp) =
                                            ui.allocate_exact_size(thumb_sz, Sense::click());
                                        ui.painter().rect_filled(
                                            thumb_rect,
                                            CornerRadius::same(8),
                                            t.canvas,
                                        );
                                        ui.painter().rect_stroke(
                                            thumb_rect,
                                            CornerRadius::same(8),
                                            Stroke::new(1.0_f32, t.border),
                                            egui::StrokeKind::Inside,
                                        );
                                        ui.painter().image(
                                            tex.id(),
                                            thumb_rect.shrink(6.0),
                                            egui::Rect::from_min_max(
                                                egui::pos2(0.0, 0.0),
                                                egui::pos2(1.0, 1.0),
                                            ),
                                            Color32::WHITE,
                                        );
                                        if thumb_resp.clicked() {
                                            act.insert_id = Some(item.id.clone());
                                        }

                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 6.0;
                                            let title =
                                                item.name.as_deref().unwrap_or("Library item");
                                            ui.label(
                                                egui::RichText::new(title)
                                                    .size(15.0)
                                                    .strong()
                                                    .color(t.text),
                                            );
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{} elements",
                                                    item.elements.len()
                                                ))
                                                .size(12.5)
                                                .color(t.muted),
                                            );
                                            ui.add_space(2.0);
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 8.0;
                                                if seg_button(
                                                    ui,
                                                    icons,
                                                    t,
                                                    None,
                                                    "Insert",
                                                    false,
                                                    false,
                                                    egui::vec2(98.0, 34.0),
                                                )
                                                .clicked()
                                                {
                                                    act.insert_id = Some(item.id.clone());
                                                }
                                                if icon_tile_button(
                                                    ui,
                                                    icons,
                                                    t,
                                                    IconId::Trash,
                                                    false,
                                                    egui::vec2(34.0, 34.0),
                                                    17.0,
                                                    false,
                                                )
                                                .on_hover_text("Remove")
                                                .clicked()
                                                {
                                                    act.delete_id = Some(item.id.clone());
                                                }
                                            });
                                        });
                                    });
                                });
                            }
                        });
                }
            });
        });

    act
}

fn render_library_thumbnail(
    ctx: &egui::Context,
    elements: &[drawcraft_core::Element],
    dark_mode: bool,
    item_id: &str,
) -> egui::TextureHandle {
    let mut mini = Scene::new();
    mini.elements = elements.to_vec();
    mini.dark_mode = dark_mode;
    if let Some(bounds) = get_common_bounds(mini.elements.iter()) {
        mini.camera.zoom_to_rect(bounds, 236.0, 208.0);
    }
    let mut renderer = Renderer::new();
    let image = if let Some(pm) =
        renderer.render(&mini, &InteractiveOverlay::default(), 236.0, 208.0, 1.0)
    {
        egui::ColorImage::from_rgba_unmultiplied([pm.width() as usize, pm.height() as usize], pm.data())
    } else {
        egui::ColorImage::new([1, 1], Color32::TRANSPARENT)
    };
    ctx.load_texture(
        format!("lib_thumb_{item_id}_{dark_mode}"),
        image,
        egui::TextureOptions::LINEAR,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_picker_hex_and_recent_history() {
        assert_eq!(normalize_hex_input("3bc9db").as_deref(), Some("#3bc9db"));
        assert_eq!(normalize_hex_input("#ABC").as_deref(), Some("#aabbcc"));
        assert_eq!(normalize_hex_input("transparent").as_deref(), Some("transparent"));
        assert_eq!(normalize_hex_input("xyz"), None);

        let mut state = ColorPickerState::default();
        state.record_custom_color("#3bc9db");
        state.record_custom_color("#ff8787");
        assert_eq!(state.recent_custom_colors[0], "#ff8787");
        assert_eq!(state.recent_custom_colors[1], "#3bc9db");
    }
}
