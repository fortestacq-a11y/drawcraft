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

fn css_invert(r: u8, g: u8, b: u8, percent: f64) -> (f64, f64, f64) {
    let p = percent.clamp(0.0, 100.0) / 100.0;
    let invert_component = |c: u8| -> f64 {
        let inverted = (c as f64) * (1.0 - p) + (255.0 - c as f64) * p;
        (inverted.clamp(0.0, 255.0) + 0.5).floor()
    };
    (
        invert_component(r),
        invert_component(g),
        invert_component(b),
    )
}

fn css_hue_rotate(red: f64, green: f64, blue: f64, degrees: f64) -> (u8, u8, u8) {
    let r = red / 255.0;
    let g = green / 255.0;
    let b = blue / 255.0;

    let a = degrees.to_radians();
    let (s, c) = a.sin_cos();

    let matrix = [
        0.213 + c * 0.787 - s * 0.213,
        0.715 - c * 0.715 - s * 0.715,
        0.072 - c * 0.072 + s * 0.928,
        0.213 - c * 0.213 + s * 0.143,
        0.715 + c * 0.285 + s * 0.140,
        0.072 - c * 0.072 - s * 0.283,
        0.213 - c * 0.213 - s * 0.787,
        0.715 - c * 0.715 + s * 0.715,
        0.072 + c * 0.928 + s * 0.072,
    ];

    let nr = r * matrix[0] + g * matrix[1] + b * matrix[2];
    let ng = r * matrix[3] + g * matrix[4] + b * matrix[5];
    let nb = r * matrix[6] + g * matrix[7] + b * matrix[8];

    let to_u8 = |v: f64| ((v.clamp(0.0, 1.0) * 255.0) + 0.5).floor() as u8;
    (to_u8(nr), to_u8(ng), to_u8(nb))
}

/// Exact CSS `invert(93%) hue-rotate(180deg)` filter ported from `packages/common/src/colors.ts`.
pub fn apply_dark_mode_filter(color: Color, dark_mode: bool) -> Color {
    if !dark_mode {
        return color;
    }
    let cu = color.to_color_u8();
    let (ir, ig, ib) = css_invert(cu.red(), cu.green(), cu.blue(), 93.0);
    let (r, g, b) = css_hue_rotate(ir, ig, ib, 180.0);
    Color::from_rgba8(r, g, b, cu.alpha())
}

/// Exact inverse of `apply_dark_mode_filter` ported from `removeDarkModeFilter`
/// in `packages/common/src/colors.ts`.
pub fn remove_dark_mode_filter(color: Color) -> Color {
    let cu = color.to_color_u8();
    let (hr, hg, hb) = css_hue_rotate(cu.red() as f64, cu.green() as f64, cu.blue() as f64, 180.0);
    let p = 0.93;
    let denom = 1.0 - 2.0 * p;
    let restore =
        |c: u8| -> u8 { (((c as f64 - 255.0 * p) / denom).clamp(0.0, 255.0) + 0.5).floor() as u8 };
    Color::from_rgba8(restore(hr), restore(hg), restore(hb), cu.alpha())
}

pub fn with_alpha(color: Color, alpha: f32) -> Color {
    let cu = color.to_color_u8();
    let a = ((cu.alpha() as f32) * alpha.clamp(0.0, 1.0)).round() as u8;
    Color::from_rgba8(cu.red(), cu.green(), cu.blue(), a)
}

pub fn color_to_hex(color: Color) -> String {
    let cu = color.to_color_u8();
    if cu.alpha() == 255 {
        format!("#{:02x}{:02x}{:02x}", cu.red(), cu.green(), cu.blue())
    } else {
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            cu.red(),
            cu.green(),
            cu.blue(),
            cu.alpha()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_hex(c: Color) -> String {
        let u = c.to_color_u8();
        format!("#{:02x}{:02x}{:02x}", u.red(), u.green(), u.blue())
    }

    #[test]
    fn dark_mode_filter_matches_ts_colors_test() {
        for (input, expected) in [
            ("#000000", "#ededed"),
            ("#ffffff", "#121212"),
            ("#ff0000", "#ff9090"),
            ("#00ff00", "#008f00"),
            ("#0000ff", "#cdcdff"),
        ] {
            let c = parse_hex_color(input).unwrap();
            let got = to_hex(apply_dark_mode_filter(c, true));
            assert_eq!(got, expected, "input={input}");
        }
    }
}
