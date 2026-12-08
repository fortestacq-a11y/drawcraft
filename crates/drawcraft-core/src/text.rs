use std::io::Cursor;
use std::sync::OnceLock;

use ab_glyph::{Font, FontVec, GlyphId, OutlineCurve, PxScale, ScaleFont};
use drawcraft_math::{
    bezier_equation, clamp, curve_closest_parameter, curve_length, curve_length_at_parameter,
    curve_point_at_length, line_segment, line_segment_closest_parameter, line_segment_point_at,
    point_distance, point_rotate_rads, Curve, LineSegment, Point,
};
use woff2_patched::convert_woff2_to_ttf;

use crate::bounds::element_center_point;
use crate::element::Element;

pub const ARROW_LABEL_WIDTH_FRACTION: f64 = 0.7;
pub const ARROW_LABEL_FONT_SIZE_TO_MIN_WIDTH_RATIO: f64 = 11.0;
pub const DEFAULT_BOUND_TEXT_LABEL_POSITION: f64 = 0.5;

pub const FONT_FAMILY_VIRGIL: i64 = 1;
pub const FONT_FAMILY_HELVETICA: i64 = 2;
pub const FONT_FAMILY_CASCADIA: i64 = 3;
pub const FONT_FAMILY_EXCALIFONT: i64 = 5;
pub const FONT_FAMILY_NUNITO: i64 = 6;
pub const FONT_FAMILY_LILITA_ONE: i64 = 7;
pub const FONT_FAMILY_COMIC_SHANNS: i64 = 8;
pub const FONT_FAMILY_LIBERATION_SANS: i64 = 9;
pub const FONT_FAMILY_ASSISTANT: i64 = 10;

pub const DEFAULT_FONT_SIZE: f64 = 20.0;
pub const DEFAULT_FONT_FAMILY: i64 = FONT_FAMILY_EXCALIFONT;
pub const DEFAULT_TEXT_ALIGN: &str = "left";
pub const DEFAULT_VERTICAL_ALIGN: &str = "top";
pub const BOUND_TEXT_PADDING: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    pub units_per_em: f64,
    pub ascender: f64,
    pub descender: f64,
    pub line_height: f64,
}

/// Port of `FONT_METADATA` from `packages/common/src/font-metadata.ts`.
pub fn get_font_metrics(font_family: i64) -> FontMetrics {
    match font_family {
        FONT_FAMILY_EXCALIFONT => FontMetrics {
            units_per_em: 1000.0,
            ascender: 886.0,
            descender: -374.0,
            line_height: 1.25,
        },
        FONT_FAMILY_NUNITO => FontMetrics {
            units_per_em: 1000.0,
            ascender: 1011.0,
            descender: -353.0,
            line_height: 1.25,
        },
        FONT_FAMILY_LILITA_ONE => FontMetrics {
            units_per_em: 1000.0,
            ascender: 923.0,
            descender: -220.0,
            line_height: 1.15,
        },
        FONT_FAMILY_COMIC_SHANNS => FontMetrics {
            units_per_em: 1000.0,
            ascender: 750.0,
            descender: -250.0,
            line_height: 1.25,
        },
        FONT_FAMILY_VIRGIL => FontMetrics {
            units_per_em: 1000.0,
            ascender: 886.0,
            descender: -374.0,
            line_height: 1.25,
        },
        FONT_FAMILY_HELVETICA => FontMetrics {
            units_per_em: 2048.0,
            ascender: 1577.0,
            descender: -471.0,
            line_height: 1.15,
        },
        FONT_FAMILY_CASCADIA => FontMetrics {
            units_per_em: 2048.0,
            ascender: 1900.0,
            descender: -480.0,
            line_height: 1.2,
        },
        FONT_FAMILY_LIBERATION_SANS => FontMetrics {
            units_per_em: 2048.0,
            ascender: 1854.0,
            descender: -434.0,
            line_height: 1.15,
        },
        FONT_FAMILY_ASSISTANT => FontMetrics {
            units_per_em: 2048.0,
            ascender: 1021.0,
            descender: -287.0,
            line_height: 1.25,
        },
        _ => get_font_metrics(FONT_FAMILY_EXCALIFONT),
    }
}

/// Port of `getLineHeight` from `packages/common/src/font-metadata.ts`.
pub fn get_line_height(font_family: i64) -> f64 {
    get_font_metrics(font_family).line_height
}

/// Port of `getLineHeightInPx` from `packages/element/src/textMeasurements.ts`.
pub fn get_line_height_in_px(font_size: f64, line_height: f64) -> f64 {
    font_size * line_height
}

/// Port of `getVerticalOffset` from `packages/common/src/font-metadata.ts`.
pub fn get_vertical_offset(font_family: i64, font_size: f64, line_height_px: f64) -> f64 {
    let m = get_font_metrics(font_family);
    let font_size_em = font_size / m.units_per_em;
    let line_gap = (line_height_px - font_size_em * m.ascender + font_size_em * m.descender) / 2.0;
    font_size_em * m.ascender + line_gap
}

/// Port of `normalizeText` from `packages/element/src/textMeasurements.ts`.
pub fn normalize_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\t', "        ")
}

#[derive(Clone, Copy, Debug)]
pub enum TextOutlineOp {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

static FONTS_EXCALIFONT: OnceLock<Vec<FontVec>> = OnceLock::new();
static FONTS_VIRGIL: OnceLock<Vec<FontVec>> = OnceLock::new();
static FONTS_CASCADIA: OnceLock<Vec<FontVec>> = OnceLock::new();
static FONTS_LIBERATION: OnceLock<Vec<FontVec>> = OnceLock::new();
static FONTS_NUNITO: OnceLock<Vec<FontVec>> = OnceLock::new();
static FONTS_LILITA: OnceLock<Vec<FontVec>> = OnceLock::new();
static FONTS_COMIC_SHANNS: OnceLock<Vec<FontVec>> = OnceLock::new();
static FONTS_ASSISTANT: OnceLock<Vec<FontVec>> = OnceLock::new();

pub struct FontRegistry;

impl FontRegistry {
    pub fn css_font_family_name(family: i64) -> &'static str {
        match family {
            FONT_FAMILY_VIRGIL => "Virgil",
            FONT_FAMILY_HELVETICA => "Helvetica",
            FONT_FAMILY_CASCADIA => "Cascadia",
            FONT_FAMILY_EXCALIFONT => "Excalifont",
            FONT_FAMILY_NUNITO => "Nunito",
            FONT_FAMILY_LILITA_ONE => "Lilita One",
            FONT_FAMILY_COMIC_SHANNS => "Comic Shanns",
            FONT_FAMILY_LIBERATION_SANS => "Liberation Sans",
            FONT_FAMILY_ASSISTANT => "Assistant",
            _ => "Excalifont",
        }
    }

    pub fn woff2_slices(family: i64) -> &'static [&'static [u8]] {
        Self::raw_woff2_slices(family)
    }

    fn raw_woff2_slices(family: i64) -> &'static [&'static [u8]] {
        match family {
            FONT_FAMILY_EXCALIFONT => &[
                include_bytes!("../assets/fonts/Excalifont/Excalifont-Regular-a88b72a24fb54c9f94e3b5fdaa7481c9.woff2"),
                include_bytes!("../assets/fonts/Excalifont/Excalifont-Regular-be310b9bcd4f1a43f571c46df7809174.woff2"),
                include_bytes!("../assets/fonts/Excalifont/Excalifont-Regular-b9dcf9d2e50a1eaf42fc664b50a3fd0d.woff2"),
                include_bytes!("../assets/fonts/Excalifont/Excalifont-Regular-41b173a47b57366892116a575a43e2b6.woff2"),
                include_bytes!("../assets/fonts/Excalifont/Excalifont-Regular-3f2c5db56cc93c5a6873b1361d730c16.woff2"),
                include_bytes!("../assets/fonts/Excalifont/Excalifont-Regular-349fac6ca4700ffec595a7150a0d1e1d.woff2"),
                include_bytes!("../assets/fonts/Excalifont/Excalifont-Regular-623ccf21b21ef6b3a0d87738f77eb071.woff2"),
            ],
            FONT_FAMILY_VIRGIL => &[include_bytes!(
                "../assets/fonts/Virgil/Virgil-Regular.woff2"
            )],
            FONT_FAMILY_HELVETICA | FONT_FAMILY_LIBERATION_SANS => &[include_bytes!(
                "../assets/fonts/Liberation/LiberationSans-Regular.woff2"
            )],
            FONT_FAMILY_CASCADIA => &[include_bytes!(
                "../assets/fonts/Cascadia/CascadiaCode-Regular.woff2"
            )],
            FONT_FAMILY_NUNITO => &[
                include_bytes!("../assets/fonts/Nunito/Nunito-Regular-XRXI3I6Li01BKofiOc5wtlZ2di8HDIkhdTQ3j6zbXWjgeg.woff2"),
                include_bytes!("../assets/fonts/Nunito/Nunito-Regular-XRXI3I6Li01BKofiOc5wtlZ2di8HDIkhdTs3j6zbXWjgevT5.woff2"),
                include_bytes!("../assets/fonts/Nunito/Nunito-Regular-XRXI3I6Li01BKofiOc5wtlZ2di8HDIkhdTo3j6zbXWjgevT5.woff2"),
                include_bytes!("../assets/fonts/Nunito/Nunito-Regular-XRXI3I6Li01BKofiOc5wtlZ2di8HDIkhdTk3j6zbXWjgevT5.woff2"),
                include_bytes!("../assets/fonts/Nunito/Nunito-Regular-XRXI3I6Li01BKofiOc5wtlZ2di8HDIkhdTA3j6zbXWjgevT5.woff2"),
            ],
            FONT_FAMILY_LILITA_ONE => &[
                include_bytes!("../assets/fonts/Lilita/Lilita-Regular-i7dPIFZ9Zz-WBtRtedDbYEF8RXi4EwQ.woff2"),
                include_bytes!("../assets/fonts/Lilita/Lilita-Regular-i7dPIFZ9Zz-WBtRtedDbYE98RXi4EwSsbg.woff2"),
            ],
            FONT_FAMILY_COMIC_SHANNS => &[
                include_bytes!("../assets/fonts/ComicShanns/ComicShanns-Regular-fcb0fc02dcbee4c9846b3e2508668039.woff2"),
                include_bytes!("../assets/fonts/ComicShanns/ComicShanns-Regular-dc6a8806fa96795d7b3be5026f989a17.woff2"),
                include_bytes!("../assets/fonts/ComicShanns/ComicShanns-Regular-6e066e8de2ac57ea9283adb9c24d7f0c.woff2"),
                include_bytes!("../assets/fonts/ComicShanns/ComicShanns-Regular-279a7b317d12eb88de06167bd672b4b4.woff2"),
            ],
            FONT_FAMILY_ASSISTANT => &[include_bytes!(
                "../assets/fonts/Assistant/Assistant-Regular.woff2"
            )],
            _ => Self::raw_woff2_slices(FONT_FAMILY_EXCALIFONT),
        }
    }

    fn load_family(family: i64) -> Vec<FontVec> {
        Self::raw_woff2_slices(family)
            .iter()
            .filter_map(|bytes| {
                let ttf = convert_woff2_to_ttf(&mut Cursor::new(*bytes)).ok()?;
                FontVec::try_from_vec(ttf).ok()
            })
            .collect()
    }

    pub fn family_fonts(font_family: i64) -> &'static [FontVec] {
        match font_family {
            FONT_FAMILY_VIRGIL => {
                FONTS_VIRGIL.get_or_init(|| Self::load_family(FONT_FAMILY_VIRGIL))
            }
            FONT_FAMILY_HELVETICA | FONT_FAMILY_LIBERATION_SANS => {
                FONTS_LIBERATION.get_or_init(|| Self::load_family(FONT_FAMILY_LIBERATION_SANS))
            }
            FONT_FAMILY_CASCADIA => {
                FONTS_CASCADIA.get_or_init(|| Self::load_family(FONT_FAMILY_CASCADIA))
            }
            FONT_FAMILY_NUNITO => {
                FONTS_NUNITO.get_or_init(|| Self::load_family(FONT_FAMILY_NUNITO))
            }
            FONT_FAMILY_LILITA_ONE => {
                FONTS_LILITA.get_or_init(|| Self::load_family(FONT_FAMILY_LILITA_ONE))
            }
            FONT_FAMILY_COMIC_SHANNS => {
                FONTS_COMIC_SHANNS.get_or_init(|| Self::load_family(FONT_FAMILY_COMIC_SHANNS))
            }
            FONT_FAMILY_ASSISTANT => {
                FONTS_ASSISTANT.get_or_init(|| Self::load_family(FONT_FAMILY_ASSISTANT))
            }
            _ => FONTS_EXCALIFONT.get_or_init(|| Self::load_family(FONT_FAMILY_EXCALIFONT)),
        }
    }

    fn with_fonts<R>(font_family: i64, f: impl FnOnce(&[FontVec], &[FontVec]) -> R) -> R {
        let primary = Self::family_fonts(font_family);
        let fallback = Self::family_fonts(FONT_FAMILY_LIBERATION_SANS);
        f(primary, fallback)
    }
}

fn px_scale_for_em(font: &FontVec, font_size: f32) -> PxScale {
    let upm = font.units_per_em().unwrap_or(1000.0);
    PxScale::from(font_size * font.height_unscaled() / upm)
}

fn find_glyph<'a>(
    ch: char,
    primary: &'a [FontVec],
    fallback: &'a [FontVec],
) -> Option<(usize, &'a FontVec, GlyphId)> {
    for (idx, font) in primary.iter().enumerate() {
        let gid = font.glyph_id(ch);
        if gid.0 != 0 {
            return Some((idx, font, gid));
        }
    }
    for (idx, font) in fallback.iter().enumerate() {
        let gid = font.glyph_id(ch);
        if gid.0 != 0 {
            return Some((1000 + idx, font, gid));
        }
    }
    primary.first().map(|font| (0, font, GlyphId(0)))
}

pub fn get_line_width(line: &str, font_family: i64, font_size: f64) -> f64 {
    if line.is_empty() {
        return 0.0;
    }
    FontRegistry::with_fonts(font_family, |primary, fallback| {
        let mut pen_x = 0.0f64;
        let mut prev: Option<(usize, GlyphId)> = None;
        for ch in line.chars() {
            let Some((fidx, font, gid)) = find_glyph(ch, primary, fallback) else {
                continue;
            };
            let scale = px_scale_for_em(font, font_size as f32);
            let scaled = font.as_scaled(scale);
            if let Some((p_fidx, p_gid)) = prev {
                if p_fidx == fidx {
                    pen_x += scaled.kern(p_gid, gid) as f64;
                }
            }
            pen_x += scaled.h_advance(gid) as f64;
            prev = Some((fidx, gid));
        }
        pen_x
    })
}

pub fn get_text_width(text: &str, font_family: i64, font_size: f64) -> f64 {
    let norm = normalize_text(text);
    let mut max_w = 0.0f64;
    for line in norm.split('\n') {
        max_w = max_w.max(get_line_width(line, font_family, font_size));
    }
    max_w
}

pub fn get_text_height(text: &str, font_size: f64, line_height: f64) -> f64 {
    let norm = normalize_text(text);
    let line_count = norm.split('\n').count().max(1) as f64;
    get_line_height_in_px(font_size, line_height) * line_count
}

/// Port of `measureText` from `packages/element/src/textMeasurements.ts`.
pub fn measure_text(text: &str, font_family: i64, font_size: f64, line_height: f64) -> (f64, f64) {
    let adjusted: String = normalize_text(text)
        .split('\n')
        .map(|l| if l.is_empty() { " " } else { l })
        .collect::<Vec<_>>()
        .join("\n");
    let width = get_text_width(&adjusted, font_family, font_size);
    let height = get_text_height(&adjusted, font_size, line_height);
    (width, height)
}

/// Word/character soft wrapping compatible with container-bound or fixed-width text boxes.
pub fn wrap_text(text: &str, font_family: i64, font_size: f64, max_width: f64) -> String {
    if !max_width.is_finite() || max_width <= 0.0 {
        return text.to_string();
    }
    let norm = normalize_text(text);
    let mut out_lines: Vec<String> = Vec::new();
    for hard_line in norm.split('\n') {
        if hard_line.is_empty() {
            out_lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        for token in split_tokens(hard_line) {
            let candidate = format!("{current}{token}");
            if current.is_empty() {
                if get_line_width(&candidate, font_family, font_size) <= max_width {
                    current = candidate;
                } else {
                    wrap_long_token(
                        token,
                        font_family,
                        font_size,
                        max_width,
                        &mut out_lines,
                        &mut current,
                    );
                }
            } else if get_line_width(candidate.trim_end(), font_family, font_size) <= max_width {
                current = candidate;
            } else {
                out_lines.push(current.trim_end().to_string());
                let trimmed = token.trim_start();
                if get_line_width(trimmed, font_family, font_size) <= max_width {
                    current = trimmed.to_string();
                } else {
                    current.clear();
                    wrap_long_token(
                        trimmed,
                        font_family,
                        font_size,
                        max_width,
                        &mut out_lines,
                        &mut current,
                    );
                }
            }
        }
        out_lines.push(current.trim_end().to_string());
    }
    out_lines.join("\n")
}

fn split_tokens(line: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut start = 0;
    let mut prev_ws = false;
    for (idx, ch) in line.char_indices() {
        let is_ws = ch.is_whitespace();
        if idx > start && is_ws != prev_ws {
            tokens.push(&line[start..idx]);
            start = idx;
        }
        if ch == '-' && !is_ws {
            let end = idx + ch.len_utf8();
            tokens.push(&line[start..end]);
            start = end;
        }
        prev_ws = is_ws;
    }
    if start < line.len() {
        tokens.push(&line[start..]);
    }
    tokens
}

fn wrap_long_token(
    token: &str,
    font_family: i64,
    font_size: f64,
    max_width: f64,
    out_lines: &mut Vec<String>,
    current: &mut String,
) {
    for ch in token.chars() {
        let mut next = current.clone();
        next.push(ch);
        if !current.is_empty() && get_line_width(&next, font_family, font_size) > max_width {
            out_lines.push(current.clone());
            current.clear();
            current.push(ch);
        } else {
            *current = next;
        }
    }
}

/// Converts a laid-out text element into vector path commands in element-local coordinates.
pub fn build_text_outline_ops(
    text: &str,
    font_family: i64,
    font_size: f64,
    line_height: f64,
    element_width: f64,
    text_align: &str,
) -> Vec<TextOutlineOp> {
    let norm = normalize_text(text);
    let line_height_px = get_line_height_in_px(font_size, line_height);
    let vertical_offset = get_vertical_offset(font_family, font_size, line_height_px);
    let mut ops = Vec::new();

    FontRegistry::with_fonts(font_family, |primary, fallback| {
        for (line_idx, line) in norm.split('\n').enumerate() {
            let baseline_y = (line_idx as f64 * line_height_px + vertical_offset) as f32;
            let line_w = get_line_width(line, font_family, font_size);
            let mut pen_x = match text_align {
                "center" => ((element_width - line_w) / 2.0) as f32,
                "right" => (element_width - line_w) as f32,
                _ => 0.0f32,
            };

            let mut prev: Option<(usize, GlyphId)> = None;
            for ch in line.chars() {
                let Some((fidx, font, gid)) = find_glyph(ch, primary, fallback) else {
                    continue;
                };
                let scale = px_scale_for_em(font, font_size as f32);
                let scaled = font.as_scaled(scale);
                if let Some((p_fidx, p_gid)) = prev {
                    if p_fidx == fidx {
                        pen_x += scaled.kern(p_gid, gid);
                    }
                }
                if let Some(outline) = font.outline(gid) {
                    let sf = scaled.scale_factor().horizontal;
                    let mut last_end: Option<(f32, f32)> = None;
                    for curve in outline.curves {
                        match curve {
                            OutlineCurve::Line(p0, p1) => {
                                let x0 = pen_x + p0.x * sf;
                                let y0 = baseline_y - p0.y * sf;
                                let x1 = pen_x + p1.x * sf;
                                let y1 = baseline_y - p1.y * sf;
                                ensure_subpath(&mut ops, &mut last_end, x0, y0);
                                ops.push(TextOutlineOp::Line(x1, y1));
                                last_end = Some((x1, y1));
                            }
                            OutlineCurve::Quad(p0, p1, p2) => {
                                let x0 = pen_x + p0.x * sf;
                                let y0 = baseline_y - p0.y * sf;
                                let x1 = pen_x + p1.x * sf;
                                let y1 = baseline_y - p1.y * sf;
                                let x2 = pen_x + p2.x * sf;
                                let y2 = baseline_y - p2.y * sf;
                                ensure_subpath(&mut ops, &mut last_end, x0, y0);
                                ops.push(TextOutlineOp::Quad(x1, y1, x2, y2));
                                last_end = Some((x2, y2));
                            }
                            OutlineCurve::Cubic(p0, p1, p2, p3) => {
                                let x0 = pen_x + p0.x * sf;
                                let y0 = baseline_y - p0.y * sf;
                                let x1 = pen_x + p1.x * sf;
                                let y1 = baseline_y - p1.y * sf;
                                let x2 = pen_x + p2.x * sf;
                                let y2 = baseline_y - p2.y * sf;
                                let x3 = pen_x + p3.x * sf;
                                let y3 = baseline_y - p3.y * sf;
                                ensure_subpath(&mut ops, &mut last_end, x0, y0);
                                ops.push(TextOutlineOp::Cubic(x1, y1, x2, y2, x3, y3));
                                last_end = Some((x3, y3));
                            }
                        }
                    }
                    if last_end.is_some() {
                        ops.push(TextOutlineOp::Close);
                    }
                }
                pen_x += scaled.h_advance(gid);
                prev = Some((fidx, gid));
            }
        }
    });

    ops
}

fn ensure_subpath(
    ops: &mut Vec<TextOutlineOp>,
    last_end: &mut Option<(f32, f32)>,
    x0: f32,
    y0: f32,
) {
    match *last_end {
        None => ops.push(TextOutlineOp::Move(x0, y0)),
        Some((lx, ly)) if (lx - x0).abs() > 1e-3 || (ly - y0).abs() > 1e-3 => {
            ops.push(TextOutlineOp::Close);
            ops.push(TextOutlineOp::Move(x0, y0));
        }
        _ => {}
    }
}

pub fn is_valid_text_container(element: &Element) -> bool {
    matches!(
        element.kind.as_str(),
        "rectangle" | "stickynote" | "ellipse" | "triangle" | "diamond" | "arrow"
    )
}

pub fn get_bound_text_element_id(container: &Element) -> Option<&str> {
    container
        .bound_elements
        .as_deref()?
        .iter()
        .find(|b| b.kind == "text")
        .map(|b| b.id.as_str())
}

pub fn get_bound_text_element<'a>(
    container: &Element,
    elements: &'a [Element],
) -> Option<&'a Element> {
    let id = get_bound_text_element_id(container)?;
    elements
        .iter()
        .find(|e| !e.is_deleted && e.id == id && e.is_text())
}

pub fn get_container_element<'a>(
    element: &Element,
    elements: &'a [Element],
) -> Option<&'a Element> {
    let cid = element.container_id.as_deref()?;
    elements.iter().find(|e| !e.is_deleted && e.id == cid)
}

pub fn get_container_coords(container: &Element) -> Point {
    let padding = BOUND_TEXT_PADDING;
    let mut offset_x = padding;
    let mut offset_y = padding;
    if container.kind == "ellipse" {
        offset_x += (container.width / 2.0) * (1.0 - std::f64::consts::SQRT_2 / 2.0);
        offset_y += (container.height / 2.0) * (1.0 - std::f64::consts::SQRT_2 / 2.0);
    } else if container.kind == "diamond" {
        offset_x += container.width / 4.0;
        offset_y += container.height / 4.0;
    } else if container.kind == "triangle" {
        offset_x += container.width / 4.0;
        offset_y += container.height * 0.42;
    }
    [container.x + offset_x, container.y + offset_y]
}

pub fn get_bound_text_max_width(container: &Element, bound_text: Option<&Element>) -> f64 {
    if container.is_arrow() {
        let min_width = bound_text
            .and_then(|t| t.font_size)
            .unwrap_or(DEFAULT_FONT_SIZE)
            * ARROW_LABEL_FONT_SIZE_TO_MIN_WIDTH_RATIO;
        return (ARROW_LABEL_WIDTH_FRACTION * container.width).max(min_width);
    }
    match container.kind.as_str() {
        "ellipse" => {
            ((container.width / 2.0) * std::f64::consts::SQRT_2).round() - BOUND_TEXT_PADDING * 2.0
        }
        "diamond" | "triangle" => (container.width / 2.0).round() - BOUND_TEXT_PADDING * 2.0,
        _ => container.width - BOUND_TEXT_PADDING * 2.0,
    }
}

pub fn get_bound_text_max_height(container: &Element, bound_text: &Element) -> f64 {
    if container.is_arrow() {
        let container_height = container.height - BOUND_TEXT_PADDING * 8.0 * 2.0;
        if container_height <= 0.0 {
            return bound_text.height;
        }
        return container.height;
    }
    match container.kind.as_str() {
        "ellipse" => {
            ((container.height / 2.0) * std::f64::consts::SQRT_2).round() - BOUND_TEXT_PADDING * 2.0
        }
        "diamond" | "triangle" => (container.height / 2.0).round() - BOUND_TEXT_PADDING * 2.0,
        _ => container.height - BOUND_TEXT_PADDING * 2.0,
    }
}

#[derive(Clone, Copy)]
pub enum LinearPathSegment {
    Line(LineSegment),
    Curve(Curve),
}

impl LinearPathSegment {
    fn length(&self) -> f64 {
        match *self {
            Self::Line(s) => point_distance(s[0], s[1]),
            Self::Curve(c) => curve_length(c),
        }
    }

    fn closest_parameter(&self, p: Point) -> (f64, f64) {
        match *self {
            Self::Line(s) => {
                let t = line_segment_closest_parameter(p, s);
                (t, point_distance(p, line_segment_point_at(s, t)))
            }
            Self::Curve(c) => {
                let t = curve_closest_parameter(c, p, 1e-3);
                (t, point_distance(p, bezier_equation(c, t)))
            }
        }
    }

    fn length_at_parameter(&self, t: f64, seg_len: f64) -> f64 {
        match *self {
            Self::Line(_) => t * seg_len,
            Self::Curve(c) => curve_length_at_parameter(c, t),
        }
    }

    fn point_at_length(&self, fraction: f64, seg_len: f64) -> Point {
        match *self {
            Self::Line(s) => line_segment_point_at(s, fraction),
            Self::Curve(c) => curve_point_at_length(c, fraction, Some(seg_len)),
        }
    }
}

pub fn get_linear_element_path_segments(element: &Element) -> Vec<LinearPathSegment> {
    if element.is_elbow_arrow() {
        let pts = element.points.as_deref().unwrap_or(&[]);
        return pts
            .windows(2)
            .map(|w| {
                LinearPathSegment::Line(line_segment(
                    [element.x + w[0][0], element.y + w[0][1]],
                    [element.x + w[1][0], element.y + w[1][1]],
                ))
            })
            .collect();
    }
    let (lines, curves) = crate::collision::deconstruct_linear_or_freedraw_element(element);
    if !curves.is_empty() {
        curves.into_iter().map(LinearPathSegment::Curve).collect()
    } else {
        lines.into_iter().map(LinearPathSegment::Line).collect()
    }
}

pub fn get_point_at_path_parameter(container: &Element, path_parameter: f64) -> Option<Point> {
    if !path_parameter.is_finite() {
        return None;
    }
    let segments = get_linear_element_path_segments(container);
    if segments.is_empty() {
        return None;
    }
    let lengths: Vec<f64> = segments.iter().map(|s| s.length()).collect();
    let mut prefix_sums = Vec::with_capacity(lengths.len() + 1);
    let mut total = 0.0;
    prefix_sums.push(total);
    for l in &lengths {
        total += l;
        prefix_sums.push(total);
    }
    let target = clamp(path_parameter, 0.0, 1.0) * total;
    let idx = segments
        .iter()
        .enumerate()
        .position(|(i, _)| target <= prefix_sums[i + 1])
        .unwrap_or(segments.len() - 1);
    let frac = if lengths[idx] == 0.0 {
        0.0
    } else {
        clamp((target - prefix_sums[idx]) / lengths[idx], 0.0, 1.0)
    };
    Some(segments[idx].point_at_length(frac, lengths[idx]))
}

pub fn get_path_parameter_at_point(element: &Element, point: Point) -> Option<f64> {
    let segments = get_linear_element_path_segments(element);
    if segments.is_empty() {
        return None;
    }
    let lengths: Vec<f64> = segments.iter().map(|s| s.length()).collect();
    let mut prefix_sums = Vec::with_capacity(lengths.len() + 1);
    let mut total = 0.0;
    prefix_sums.push(total);
    for l in &lengths {
        total += l;
        prefix_sums.push(total);
    }
    if total == 0.0 {
        return None;
    }
    let mut best_dist = f64::INFINITY;
    let mut best_idx = 0;
    let mut best_t = 0.0;
    for (i, seg) in segments.iter().enumerate() {
        let (t, dist) = seg.closest_parameter(point);
        if dist < best_dist {
            best_dist = dist;
            best_idx = i;
            best_t = t;
        }
    }
    let seg_len = segments[best_idx].length_at_parameter(best_t, lengths[best_idx]);
    Some(clamp((prefix_sums[best_idx] + seg_len) / total, 0.0, 1.0))
}

pub fn get_linear_point_global_coords(element: &Element, local_pt: Point) -> Point {
    let center = element_center_point(element);
    point_rotate_rads(
        [element.x + local_pt[0], element.y + local_pt[1]],
        center,
        element.angle,
    )
}

pub fn get_bound_text_element_center(element: &Element) -> Point {
    let pts = element.points.as_deref().unwrap_or(&[]);
    if pts.is_empty() {
        return [element.x, element.y];
    }
    if pts.len() % 2 == 1 {
        let idx = pts.len() / 2;
        return get_linear_point_global_coords(element, pts[idx]);
    }
    let i = pts.len() / 2 - 1;
    let p0 = get_linear_point_global_coords(element, pts[i]);
    let p1 = get_linear_point_global_coords(element, pts[i + 1]);
    [(p0[0] + p1[0]) / 2.0, (p0[1] + p1[1]) / 2.0]
}

/// Port of `LinearElementEditor.getBoundTextElementPosition` from `linearElementEditor.ts`.
pub fn get_bound_text_position_on_arrow(arrow: &Element, label: &Element) -> Point {
    let pts = arrow.points.as_deref().unwrap_or(&[]);
    if pts.len() < 2 {
        return [label.x, label.y];
    }
    if arrow.is_arrow() {
        if let Some(lp) = label.label_position {
            if let Some(pt) = get_point_at_path_parameter(arrow, lp) {
                return [pt[0] - label.width / 2.0, pt[1] - label.height / 2.0];
            }
        }
    }
    let c = get_bound_text_element_center(arrow);
    [c[0] - label.width / 2.0, c[1] - label.height / 2.0]
}

/// Port of `computeBoundTextPosition` from `packages/element/src/textElement.ts`.
pub fn compute_bound_text_position(container: &Element, bound_text: &Element) -> Point {
    if container.is_arrow() {
        return get_bound_text_position_on_arrow(container, bound_text);
    }
    let coords = get_container_coords(container);
    let max_h = get_bound_text_max_height(container, bound_text);
    let max_w = get_bound_text_max_width(container, Some(bound_text));

    let y = match bound_text.vertical_align.as_deref().unwrap_or("middle") {
        "top" => coords[1],
        "bottom" => coords[1] + (max_h - bound_text.height),
        _ => coords[1] + (max_h / 2.0 - bound_text.height / 2.0),
    };
    let x = match bound_text.text_align.as_deref().unwrap_or("center") {
        "left" => coords[0],
        "right" => coords[0] + (max_w - bound_text.width),
        _ => coords[0] + (max_w / 2.0 - bound_text.width / 2.0),
    };

    if container.angle != 0.0 {
        let content_center = [coords[0] + max_w / 2.0, coords[1] + max_h / 2.0];
        let text_center = [x + bound_text.width / 2.0, y + bound_text.height / 2.0];
        let [rx, ry] = point_rotate_rads(text_center, content_center, container.angle);
        return [rx - bound_text.width / 2.0, ry - bound_text.height / 2.0];
    }
    [x, y]
}

/// Re-wraps and repositions any bound text element when its container changes (move/resize/rotate/edit).
pub fn update_bound_text_for_container(
    elements: &mut [Element],
    container_id: &str,
    next_nonce: &mut dyn FnMut() -> i64,
    now_ms: i64,
) {
    let Some(container) = elements
        .iter()
        .find(|e| !e.is_deleted && e.id == container_id)
        .cloned()
    else {
        return;
    };
    let Some(text_id) = get_bound_text_element_id(&container).map(|s| s.to_string()) else {
        return;
    };
    let Some(text_idx) = elements
        .iter()
        .position(|e| !e.is_deleted && e.id == text_id && e.is_text())
    else {
        return;
    };

    let ff = elements[text_idx]
        .font_family
        .unwrap_or(DEFAULT_FONT_FAMILY);
    let fs = elements[text_idx].font_size.unwrap_or(DEFAULT_FONT_SIZE);
    let lh = elements[text_idx]
        .line_height
        .unwrap_or_else(|| get_line_height(ff));
    let max_w = get_bound_text_max_width(&container, Some(&elements[text_idx])).max(1.0);
    let orig_text = elements[text_idx]
        .original_text
        .as_deref()
        .or(elements[text_idx].text.as_deref())
        .unwrap_or("")
        .to_string();
    let wrapped = wrap_text(&orig_text, ff, fs, max_w);
    let (mw, mh) = measure_text(&wrapped, ff, fs, lh);

    elements[text_idx].text = Some(wrapped);
    elements[text_idx].original_text = Some(orig_text);
    elements[text_idx].width = mw;
    elements[text_idx].height = mh;
    if !container.is_arrow() {
        let [tx, ty] = compute_bound_text_position(&container, &elements[text_idx]);
        elements[text_idx].x = tx;
        elements[text_idx].y = ty;
        elements[text_idx].angle = container.angle;
    } else {
        let [tx, ty] = get_bound_text_position_on_arrow(&container, &elements[text_idx]);
        elements[text_idx].x = tx;
        elements[text_idx].y = ty;
        elements[text_idx].angle = 0.0;
    }
    elements[text_idx].bump_version(next_nonce(), now_ms);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_all_bundled_woff2_fonts_and_measures_text() {
        for family in [
            FONT_FAMILY_VIRGIL,
            FONT_FAMILY_HELVETICA,
            FONT_FAMILY_CASCADIA,
            FONT_FAMILY_EXCALIFONT,
            FONT_FAMILY_NUNITO,
            FONT_FAMILY_LILITA_ONE,
            FONT_FAMILY_COMIC_SHANNS,
            FONT_FAMILY_LIBERATION_SANS,
            FONT_FAMILY_ASSISTANT,
        ] {
            let (w, h) = measure_text("Hello\nWorld", family, 20.0, get_line_height(family));
            assert!(w > 20.0, "family {family} width should be > 20: {w}");
            assert!((h - 2.0 * 20.0 * get_line_height(family)).abs() < 1e-6);

            let ops = build_text_outline_ops(
                "Hello\nWorld",
                family,
                20.0,
                get_line_height(family),
                w,
                "center",
            );
            assert!(
                !ops.is_empty(),
                "family {family} should produce glyph outlines"
            );
        }

        // Verify wrap_text wraps multi-word string within width
        let wrapped = wrap_text(
            "The quick brown fox jumps over",
            FONT_FAMILY_EXCALIFONT,
            20.0,
            120.0,
        );
        assert!(wrapped.contains('\n'), "expected wrapped lines: {wrapped}");
    }

    #[test]
    fn vertical_offset_matches_ts_formula() {
        let off = get_vertical_offset(FONT_FAMILY_EXCALIFONT, 20.0, 25.0);
        // 20/1000 * 886 + (25 - 20/1000*886 + 20/1000*(-374))/2 = 17.72 + (-0.2)/2 = 17.62
        assert!((off - 17.62).abs() < 1e-9, "got {off}");
    }
}
