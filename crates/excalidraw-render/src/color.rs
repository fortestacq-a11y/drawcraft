use tiny_skia::Color;

pub fn parse_hex_color(hex: &str) -> Option<Color> {
    let h = hex.trim();
    if h.is_empty() || h.eq_ignore_ascii_case("transparent") || h.eq_ignore_ascii_case("none") {
        return None;
    }
    let h = h.trim_start_matches('#');
    let (r, g, b, a) = match h.len() {
        3 => (
            u8::from_str_radix(&h[0..1], 16).ok()? * 17,
            u8::from_str_radix(&h[1..2], 16).ok()? * 17,
            u8::from_str_radix(&h[2..3], 16).ok()? * 17,
            255u8,
        ),
        6 | 8 => {
            let r = u8::from_str_radix(&h[0..2], 16).ok()?;
            let g = u8::from_str_radix(&h[2..4], 16).ok()?;
            let b = u8::from_str_radix(&h[4..6], 16).ok()?;
            let a = if h.len() == 8 {
                u8::from_str_radix(&h[6..8], 16).ok()?
            } else {
                255
            };
            (r, g, b, a)
        }
        _ => return None,
    };
    Some(Color::from_rgba8(r, g, b, a))
}

/// Exact CSS `invert(93%) hue-rotate(180deg)` filter used by Excalidraw dark mode.
pub fn apply_dark_mode_filter(color: Color, dark_mode: bool) -> Color {
    if !dark_mode {
        return color;
    }
    let (r, g, b, a) = (
        (color.red() * 255.0).round() as i32,
        (color.green() * 255.0).round() as i32,
        (color.blue() * 255.0).round() as i32,
        (color.alpha() * 255.0).round() as u8,
    );
    let inv = |v: i32| (v as f32 * (1.0 - 2.0 * 0.93) + 0.93 * 255.0).round();
    let (r, g, b) = (inv(r), inv(g), inv(b));
    let m = [
        [-0.574f32, 1.43, 0.144],
        [1.0, 0.43, 0.144],
        [1.0, 1.43, -0.856],
    ];
    let clamp = |v: f32| v.clamp(0.0, 255.0).round() as u8;
    Color::from_rgba8(
        clamp(m[0][0] * r + m[0][1] * g + m[0][2] * b),
        clamp(m[1][0] * r + m[1][1] * g + m[1][2] * b),
        clamp(m[2][0] * r + m[2][1] * g + m[2][2] * b),
        a,
    )
}

pub fn with_alpha(color: Color, alpha: f32) -> Color {
    let a = (color.alpha() * alpha.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    Color::from_rgba8(
        (color.red() * 255.0).round() as u8,
        (color.green() * 255.0).round() as u8,
        (color.blue() * 255.0).round() as u8,
        (a * 255.0).round() as u8,
    )
}
