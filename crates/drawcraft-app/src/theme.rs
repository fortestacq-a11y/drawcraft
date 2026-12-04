use eframe::egui::{self, Color32, CornerRadius, Margin, Shadow, Stroke};

/// Design tokens matching the approved FigCraft UI & DrawCraft Light/Dark CSS themes.
#[derive(Clone, Copy, Debug)]
pub struct ThemePalette {
    pub dark_mode: bool,
    pub canvas: Color32,
    pub island: Color32,
    pub island_alt: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub primary: Color32,
    pub primary_soft: Color32,
    pub on_primary: Color32,
    pub btn_bg: Color32,
    pub btn_hover: Color32,
    pub btn_text: Color32,
    pub backdrop: Color32,
    pub shadow_color: Color32,
    #[allow(dead_code)]
    pub danger: Color32,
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
        primary: Color32::from_rgb(0x69, 0x65, 0xdb),
        primary_soft: Color32::from_rgb(0xe3, 0xe2, 0xfe),
        on_primary: Color32::WHITE,
        btn_bg: Color32::from_rgb(0xf1, 0xf0, 0xf5),
        btn_hover: Color32::from_rgb(0xe7, 0xe6, 0xef),
        btn_text: Color32::from_rgb(0x1b, 0x1b, 0x1f),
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
        primary: Color32::from_rgb(0xa8, 0xa5, 0xff),
        primary_soft: Color32::from_rgb(0x4f, 0x4d, 0x6f),
        on_primary: Color32::from_rgb(0x12, 0x12, 0x12),
        btn_bg: Color32::from_rgb(0x2e, 0x2e, 0x37),
        btn_hover: Color32::from_rgb(0x38, 0x38, 0x43),
        btn_text: Color32::from_rgb(0xe3, 0xe3, 0xe8),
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

    pub fn modal_frame(&self, margin: Margin) -> egui::Frame {
        egui::Frame {
            inner_margin: margin,
            corner_radius: CornerRadius::same(12),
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
        visuals.window_corner_radius = CornerRadius::same(10);
        visuals.window_shadow = self.island_shadow();
        visuals.popup_shadow = self.island_shadow();
        visuals.selection.bg_fill = self.primary;
        visuals.selection.stroke = Stroke::new(1.0_f32, self.primary);
        visuals.override_text_color = Some(self.text);

        visuals.widgets.noninteractive.bg_fill = self.island;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

        visuals.widgets.inactive.bg_fill = self.btn_bg;
        visuals.widgets.inactive.weak_bg_fill = self.btn_bg;
        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.btn_text);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

        visuals.widgets.hovered.bg_fill = self.btn_hover;
        visuals.widgets.hovered.weak_bg_fill = self.btn_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, self.text);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

        visuals.widgets.active.bg_fill = self.primary_soft;
        visuals.widgets.active.weak_bg_fill = self.primary_soft;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.primary);
        visuals.widgets.active.fg_stroke = Stroke::new(1.2_f32, self.primary);
        visuals.widgets.active.corner_radius = CornerRadius::same(6);

        ctx.set_visuals(visuals);
    }
}

/// Global base scale multiplier (~1.4x) so UI controls remain comfortable on desktop displays.
pub const UI_SCALE: f32 = 1.40;
pub const TITLE_BAR_HEIGHT: f32 = 36.0;

#[derive(Clone, Copy, Debug)]
pub struct UiMetrics {
    pub chrome_scale: f32,
    pub island_top: f32,
    pub panel_top: f32,
    pub tool_btn_size: f32,
    pub tool_icon_size: f32,
    pub tool_hint_size: f32,
    pub tool_gap: f32,
    pub top_btn_h: f32,
    pub top_icon_size: f32,
    pub bottom_btn_h: f32,
}

impl UiMetrics {
    pub fn compute(viewport_w: f32, top_offset: f32) -> Self {
        // Fit smoothly on narrower windows while staying at full 1.4x on normal desktop sizes.
        let w_fit = (viewport_w / 1280.0).clamp(0.72, 1.0);
        let chrome_scale = (UI_SCALE * w_fit).clamp(0.95, UI_SCALE);
        let top_btn_h = (32.0 * chrome_scale).round().clamp(34.0, 46.0);
        Self {
            chrome_scale,
            island_top: top_offset + 14.0,
            panel_top: top_offset + 14.0 + top_btn_h + 24.0,
            tool_btn_size: (34.0 * chrome_scale).round().clamp(34.0, 48.0),
            tool_icon_size: (15.5 * chrome_scale).round().clamp(16.0, 22.0),
            tool_hint_size: (8.6 * chrome_scale).clamp(9.0, 12.5),
            tool_gap: (3.0 * chrome_scale).clamp(2.5, 5.0),
            top_btn_h,
            top_icon_size: (15.0 * chrome_scale).round().clamp(16.0, 22.0),
            bottom_btn_h: (30.0 * chrome_scale).round().clamp(32.0, 42.0),
        }
    }
}
