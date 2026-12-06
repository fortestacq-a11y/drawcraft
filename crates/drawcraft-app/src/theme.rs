use eframe::egui::{self, Color32, CornerRadius, Margin, Shadow, Stroke};

/// Design tokens matching the approved DrawCraft Light/Dark themes.
#[derive(Clone, Copy, Debug)]
pub struct ThemePalette {
    pub dark_mode: bool,
    pub canvas: Color32,
    pub island: Color32,
    pub island_alt: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    /// Low-contrast color for subtle keybinding badges inside tool chips.
    pub hint_text: Color32,
    pub primary: Color32,
    pub primary_soft: Color32,
    pub on_primary: Color32,
    pub btn_bg: Color32,
    pub btn_hover: Color32,
    pub btn_pressed: Color32,
    pub btn_text: Color32,
    pub btn_disabled_bg: Color32,
    pub btn_disabled_fg: Color32,
    /// Darker outline for the selected (active) button state, drawn inside the
    /// button's already-allocated rectangle so selection never moves layout.
    pub selected_outline: Color32,
    /// Outline for the hover state; same inside-the-rect drawing rule.
    pub hover_outline: Color32,
    /// Keyboard focus-visible outline; same inside-the-rect drawing rule.
    pub focus_outline: Color32,
    pub backdrop: Color32,
    pub shadow_color: Color32,
    #[allow(dead_code)]
    pub danger: Color32,
}

/// Resolved visual tokens for a single chip/button state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChipColors {
    pub bg: Color32,
    pub fg: Color32,
    pub border: Color32,
}

/// Interactive state flags passed into [`ThemePalette::chip_colors`].
#[derive(Clone, Copy, Debug)]
pub struct ChipState {
    pub selected: bool,
    pub primary_filled: bool,
    pub transparent_idle: bool,
    pub hovered: bool,
    pub pressed: bool,
    pub focused: bool,
    pub enabled: bool,
}

impl Default for ChipState {
    fn default() -> Self {
        Self {
            selected: false,
            primary_filled: false,
            transparent_idle: false,
            hovered: false,
            pressed: false,
            focused: false,
            enabled: true,
        }
    }
}

/// Shared layout and surface tokens for the three floating top chrome groups
/// (left cluster, centered tool dock groups, and right cluster).
#[derive(Clone, Copy, Debug)]
pub struct FloatingClusterStyle {
    pub corner_radius: u8,
    pub padding: Margin,
    pub chip_gap: f32,
    pub chip_height: f32,
}

impl ThemePalette {
    pub const LIGHT: Self = Self {
        dark_mode: false,
        canvas: Color32::WHITE,
        island: Color32::WHITE,
        island_alt: Color32::from_rgb(0xf8, 0xf9, 0xfa),
        border: Color32::from_rgb(0xe7, 0xe7, 0xec),
        text: Color32::from_rgb(0x1b, 0x1b, 0x1f),
        muted: Color32::from_rgb(0x7a, 0x7a, 0x85),
        hint_text: Color32::from_rgb(0x9a, 0x9a, 0xa5),
        primary: Color32::from_rgb(0x1e, 0x1e, 0x1e),
        primary_soft: Color32::from_rgb(0xe9, 0xec, 0xef),
        on_primary: Color32::WHITE,
        btn_bg: Color32::from_rgb(0xf1, 0xf0, 0xf5),
        btn_hover: Color32::from_rgb(0xe7, 0xe6, 0xef),
        btn_pressed: Color32::from_rgb(0xdd, 0xdc, 0xe6),
        btn_text: Color32::from_rgb(0x1b, 0x1b, 0x1f),
        btn_disabled_bg: Color32::from_rgb(0xf5, 0xf5, 0xf8),
        btn_disabled_fg: Color32::from_rgb(0xad, 0xb5, 0xbd),
        // Same neutral family in both modes: a clearly darker grey than the
        // selected fill, so the outline reads crisply in light and dark alike.
        selected_outline: Color32::from_rgb(0x86, 0x8e, 0x96),
        hover_outline: Color32::from_rgb(0xce, 0xd4, 0xda),
        focus_outline: Color32::from_rgb(0x49, 0x50, 0x57),
        backdrop: Color32::from_rgba_premultiplied(12, 12, 14, 85),
        shadow_color: Color32::from_rgba_premultiplied(0, 0, 0, 22),
        danger: Color32::from_rgb(0xe0, 0x31, 0x31),
    };

    pub const DARK: Self = Self {
        dark_mode: true,
        canvas: Color32::from_rgb(0x12, 0x12, 0x12),
        island: Color32::from_rgb(0x23, 0x23, 0x29),
        island_alt: Color32::from_rgb(0x1b, 0x1b, 0x21),
        border: Color32::from_rgb(0x34, 0x34, 0x3c),
        text: Color32::from_rgb(0xe3, 0xe3, 0xe8),
        muted: Color32::from_rgb(0x98, 0x98, 0xa3),
        hint_text: Color32::from_rgb(0x6e, 0x6e, 0x7a),
        primary: Color32::from_rgb(0xe9, 0xec, 0xef),
        primary_soft: Color32::from_rgb(0x3a, 0x3a, 0x46),
        on_primary: Color32::from_rgb(0x12, 0x12, 0x12),
        btn_bg: Color32::from_rgb(0x2c, 0x2c, 0x35),
        btn_hover: Color32::from_rgb(0x36, 0x36, 0x41),
        btn_pressed: Color32::from_rgb(0x40, 0x40, 0x4d),
        btn_text: Color32::from_rgb(0xe3, 0xe3, 0xe8),
        btn_disabled_bg: Color32::from_rgb(0x27, 0x27, 0x2f),
        btn_disabled_fg: Color32::from_rgb(0x63, 0x63, 0x70),
        selected_outline: Color32::from_rgb(0x9e, 0xa4, 0xb0),
        hover_outline: Color32::from_rgb(0x52, 0x52, 0x60),
        focus_outline: Color32::from_rgb(0xd0, 0xd4, 0xdc),
        backdrop: Color32::from_rgba_premultiplied(8, 8, 10, 125),
        shadow_color: Color32::from_rgba_premultiplied(0, 0, 0, 90),
        danger: Color32::from_rgb(0xff, 0x6b, 0x6b),
    };

    pub fn for_dark_mode(dark_mode: bool) -> Self {
        if dark_mode {
            Self::DARK
        } else {
            Self::LIGHT
        }
    }

    pub fn island_shadow(&self) -> Shadow {
        Shadow {
            offset: [0, 3],
            blur: 10,
            spread: 0,
            color: self.shadow_color,
        }
    }

    pub fn island_frame(&self, radius: u8, margin: Margin) -> egui::Frame {
        egui::Frame {
            inner_margin: margin,
            corner_radius: CornerRadius::same(radius),
            fill: self.island,
            stroke: Stroke::new(1.0_f32, self.border),
            shadow: self.island_shadow(),
            ..Default::default()
        }
    }

    /// Shared container frame for all three floating top clusters.
    pub fn cluster_frame(&self, cluster: &FloatingClusterStyle) -> egui::Frame {
        self.island_frame(cluster.corner_radius, cluster.padding)
    }

    /// Resolves chip fill, foreground, and inside border color uniformly across
    /// resting, hovered, pressed, selected, focus-visible, and disabled states.
    pub fn chip_colors(&self, s: ChipState) -> ChipColors {
        if !s.enabled {
            return ChipColors {
                bg: if s.transparent_idle {
                    Color32::TRANSPARENT
                } else {
                    self.btn_disabled_bg
                },
                fg: self.btn_disabled_fg,
                border: Color32::TRANSPARENT,
            };
        }
        if s.primary_filled {
            let bg = if s.pressed {
                self.selected_outline
            } else {
                self.primary
            };
            let border = if s.focused {
                self.focus_outline
            } else {
                Color32::TRANSPARENT
            };
            return ChipColors {
                bg,
                fg: self.on_primary,
                border,
            };
        }
        let bg = if s.pressed {
            self.btn_pressed
        } else if s.selected {
            self.primary_soft
        } else if s.hovered {
            self.btn_hover
        } else if s.transparent_idle {
            Color32::TRANSPARENT
        } else {
            self.btn_bg
        };
        let fg = if s.selected {
            self.primary
        } else {
            self.btn_text
        };
        let border = if s.focused {
            self.focus_outline
        } else if s.selected {
            self.selected_outline
        } else if s.hovered {
            self.hover_outline
        } else {
            Color32::TRANSPARENT
        };
        ChipColors { bg, fg, border }
    }

    pub fn modal_frame(&self, margin: Margin) -> egui::Frame {
        egui::Frame {
            inner_margin: margin,
            corner_radius: CornerRadius::same(RADIUS_MODAL),
            fill: self.island,
            stroke: Stroke::new(1.0_f32, self.border),
            shadow: Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: self.shadow_color,
            },
            ..Default::default()
        }
    }

    /// Shared text-input surface (hex field, preview well, palette search):
    /// `island_alt` fill (or caller-supplied), 1px `border`, radius 8.
    /// Extracted verbatim from the existing hand-built input frames.
    pub fn input_frame(&self, margin: Margin, fill: Color32) -> egui::Frame {
        egui::Frame {
            inner_margin: margin,
            corner_radius: CornerRadius::same(RADIUS_INPUT),
            fill,
            stroke: Stroke::new(1.0_f32, self.border),
            ..Default::default()
        }
    }

    /// Configures global `egui` visuals so scrollbars, text inputs, sliders, and popups match DrawCraft styling.
    pub fn apply_to_ctx(&self, ctx: &egui::Context) {
        let mut visuals = if self.dark_mode {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.window_fill = self.island;
        visuals.panel_fill = self.canvas;
        visuals.extreme_bg_color = self.island_alt;
        visuals.faint_bg_color = self.btn_bg;
        visuals.window_stroke = Stroke::new(1.0_f32, self.border);
        visuals.window_corner_radius = CornerRadius::same(RADIUS_PANEL);
        visuals.window_shadow = self.island_shadow();
        visuals.popup_shadow = self.island_shadow();
        visuals.selection.bg_fill = self.primary;
        visuals.selection.stroke = Stroke::new(1.0_f32, self.primary);
        visuals.override_text_color = Some(self.text);

        visuals.widgets.noninteractive.bg_fill = self.island;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_WIDGET_FLAT);

        visuals.widgets.inactive.bg_fill = self.btn_bg;
        visuals.widgets.inactive.weak_bg_fill = self.btn_bg;
        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.btn_text);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_WIDGET);

        visuals.widgets.hovered.bg_fill = self.btn_hover;
        visuals.widgets.hovered.weak_bg_fill = self.btn_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.hover_outline);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, self.text);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_WIDGET);

        visuals.widgets.active.bg_fill = self.primary_soft;
        visuals.widgets.active.weak_bg_fill = self.primary_soft;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.selected_outline);
        visuals.widgets.active.fg_stroke = Stroke::new(1.2_f32, self.primary);
        visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_WIDGET);

        ctx.set_visuals(visuals);
    }
}

/// Global base scale multiplier (~1.4x) so UI controls remain comfortable on desktop displays.
pub const UI_SCALE: f32 = 1.40;
pub const TITLE_BAR_HEIGHT: f32 = 36.0;
pub const CLUSTER_CORNER_RADIUS: u8 = 10;
pub const CHIP_CORNER_RADIUS: u8 = 7;
/// Radius tokens (see DESIGN_SYSTEM.md §4). Values extracted verbatim from
/// existing call sites; referencing them does not change any visuals.
pub const RADIUS_PANEL: u8 = CLUSTER_CORNER_RADIUS;
pub const RADIUS_MODAL: u8 = 12;
pub const RADIUS_INPUT: u8 = 8;
pub const RADIUS_KEYCAP: u8 = 4;
pub const RADIUS_WIDGET: u8 = 7;
pub const RADIUS_WIDGET_FLAT: u8 = 6;

#[derive(Clone, Copy, Debug)]
pub struct UiMetrics {
    pub chrome_scale: f32,
    pub island_top: f32,
    pub panel_top: f32,
    pub cluster: FloatingClusterStyle,
    pub tool_icon_size: f32,
    pub tool_hint_size: f32,
    pub top_icon_size: f32,
    pub bottom_btn_h: f32,
}

impl UiMetrics {
    pub fn compute(viewport_w: f32, viewport_h: f32, top_offset: f32) -> Self {
        // Scale UI chrome proportionally to the application window dimensions (not canvas zoom),
        // and guarantee the 3 top clusters never collide even at minimum window width (760px).
        let window_factor = (viewport_w / 1680.0)
            .min(viewport_h / 960.0)
            .clamp(0.48, 1.02);
        let max_top_fit = ((viewport_w - 48.0) / 1060.0).clamp(0.55, 1.45);
        let chrome_scale = (UI_SCALE * window_factor)
            .min(max_top_fit)
            .clamp(0.58, 1.42);
        let top_btn_h = (34.0 * chrome_scale).round().clamp(24.0, 44.0);
        let island_pad = (5.0 * chrome_scale / 1.40).round().clamp(3.0, 6.0) as i8;
        let chip_gap = (5.0 * chrome_scale / 1.40).round().clamp(3.0, 5.0);
        let island_top = top_offset + (14.0 * (chrome_scale / 1.40)).round().clamp(8.0, 14.0);
        let top_row_h = top_btn_h + f32::from(island_pad) * 2.0;
        let cluster = FloatingClusterStyle {
            corner_radius: CLUSTER_CORNER_RADIUS,
            padding: Margin::same(island_pad),
            chip_gap,
            chip_height: top_btn_h,
        };
        Self {
            chrome_scale,
            island_top,
            panel_top: island_top + top_row_h + 10.0,
            cluster,
            tool_icon_size: (15.5 * chrome_scale).round().clamp(12.0, 21.0),
            tool_hint_size: (7.2 * chrome_scale).clamp(6.5, 9.5),
            top_icon_size: (15.0 * chrome_scale).round().clamp(12.0, 21.0),
            bottom_btn_h: (30.0 * chrome_scale).round().clamp(24.0, 42.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chip_colors_differentiate_all_states_in_light_and_dark_themes() {
        for dark in [false, true] {
            let t = ThemePalette::for_dark_mode(dark);
            let rest = t.chip_colors(ChipState::default());
            let hover = t.chip_colors(ChipState {
                hovered: true,
                ..Default::default()
            });
            let pressed = t.chip_colors(ChipState {
                hovered: true,
                pressed: true,
                ..Default::default()
            });
            let selected = t.chip_colors(ChipState {
                selected: true,
                ..Default::default()
            });
            let focused = t.chip_colors(ChipState {
                focused: true,
                ..Default::default()
            });
            let disabled = t.chip_colors(ChipState {
                hovered: true,
                enabled: false,
                ..Default::default()
            });

            assert_ne!(rest.bg, Color32::TRANSPARENT);
            assert_eq!(rest.border, Color32::TRANSPARENT);
            assert_ne!(hover.bg, rest.bg);
            assert_ne!(hover.border, Color32::TRANSPARENT);
            assert_ne!(pressed.bg, hover.bg);
            assert_ne!(selected.bg, rest.bg);
            assert_eq!(selected.border, t.selected_outline);
            assert_eq!(focused.border, t.focus_outline);
            assert_eq!(disabled.bg, t.btn_disabled_bg);
            assert_eq!(disabled.fg, t.btn_disabled_fg);
            assert_eq!(disabled.border, Color32::TRANSPARENT);
        }
    }
}
