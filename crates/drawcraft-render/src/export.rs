use std::collections::{BTreeSet, HashSet};
use std::fmt::Write as _;
use std::io::{Read, Write};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use drawcraft_core::{
    generate_element_shapes, get_bound_text_element, get_bound_text_position_on_arrow,
    get_common_bounds, get_container_element, get_element_absolute_coords, get_frame_like_title,
    get_line_height, get_line_height_in_px, get_vertical_offset, is_frame_clippable,
    is_path_a_loop, is_transparent, normalize_text, truncate_frame_title, try_serialize_scene,
    Camera, Element, FillColorRole, FontRegistry, FreehandOp, GeneratedShapeItem, Scene,
    StrokeStyle, BOUND_TEXT_PADDING, COLOR_WHITE, DEFAULT_FONT_FAMILY, DEFAULT_FONT_SIZE,
    FONT_FAMILY_HELVETICA, FRAME_NAME_COLOR_DARK, FRAME_NAME_COLOR_LIGHT, FRAME_NAME_FONT_SIZE,
    FRAME_NAME_LINE_HEIGHT, FRAME_NAME_OFFSET_Y, FRAME_RADIUS, FRAME_STROKE_COLOR,
    FRAME_STROKE_WIDTH,
};
use drawcraft_rough::{Op, OpSetKind};
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use tiny_skia::Pixmap;

use crate::color::{
    apply_dark_mode_filter, color_to_hex, parse_hex_color, remove_dark_mode_filter,
};
use crate::image_cache::ImageCache;
use crate::painter::Painter;
use crate::static_scene::{render_static_scene_with_options, ShapeCache};

pub const DEFAULT_EXPORT_PADDING: f64 = 10.0;
pub const DRAWCRAFT_MIME_TYPE: &str = "application/vnd.drawcraft+json";
pub const LEGACY_EXCALIDRAW_MIME_TYPE: &str = "application/vnd.excalidraw+json";
const MAX_SVG_DECIMALS: usize = 2;
pub const MAX_EXPORT_DIMENSION: u32 = 16_384;
pub const MIN_EXPORT_SCALE: f64 = 0.25;
pub const MAX_EXPORT_SCALE: f64 = 16.0;
pub const MAX_DECOMPRESSED_METADATA_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct ExportConfig {
    pub export_background: bool,
    pub export_with_dark_mode: bool,
    pub export_embed_scene: bool,
    pub export_scale: f64,
    pub padding: f64,
}

impl ExportConfig {
    pub fn from_scene(scene: &Scene) -> Self {
        Self {
            export_background: true,
            export_with_dark_mode: scene.dark_mode,
            export_embed_scene: false,
            export_scale: 1.0,
            padding: DEFAULT_EXPORT_PADDING,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct EncodedMetadata {
    version: Option<String>,
    encoding: String,
    compressed: bool,
    encoded: String,
}

fn serialize_json_bstring_ascii(raw_bytes: &[u8]) -> String {
    let mut escaped = String::with_capacity(raw_bytes.len() * 2);
    for &b in raw_bytes {
        match b {
            b'"' => escaped.push_str("\\\""),
            b'\\' => escaped.push_str("\\\\"),
            b'\n' => escaped.push_str("\\n"),
            b'\r' => escaped.push_str("\\r"),
            b'\t' => escaped.push_str("\\t"),
            0x20..=0x7e => escaped.push(b as char),
            other => {
                let _ = write!(escaped, "\\u{other:04x}");
            }
        }
    }
    format!(
        "{{\"version\":\"1\",\"encoding\":\"bstring\",\"compressed\":true,\"encoded\":\"{escaped}\"}}"
    )
}

/// Encodes a `Scene`'s serialized `.drawcraft` JSON in a zlib-compressed `bstring` metadata envelope.
pub fn encode_scene_metadata(scene: &Scene) -> Result<String, String> {
    let mut export_scene = scene.clone();
    export_scene.dark_mode = false;
    let json =
        try_serialize_scene(&export_scene).map_err(|e| format!("scene serialize failed: {e}"))?;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(json.as_bytes())
        .map_err(|e| format!("zlib write failed: {e}"))?;
    let compressed = encoder
        .finish()
        .map_err(|e| format!("zlib finish failed: {e}"))?;
    Ok(serialize_json_bstring_ascii(&compressed))
}

/// Decodes either a compressed `bstring` metadata envelope or raw v2 `.drawcraft` / `.excalidraw` JSON.
pub fn decode_scene_metadata(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let val: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    if matches!(
        val.get("type").and_then(|t| t.as_str()),
        Some("drawcraft") | Some("excalidraw")
    ) {
        return Some(trimmed.to_string());
    }
    let meta: EncodedMetadata = serde_json::from_value(val).ok()?;
    if meta.encoding != "bstring" {
        return None;
    }
    let mut bytes = Vec::with_capacity(meta.encoded.len());
    for ch in meta.encoded.chars() {
        let code = ch as u32;
        if code > 255 {
            return None;
        }
        bytes.push(code as u8);
    }
    if meta.compressed {
        let dec = ZlibDecoder::new(&bytes[..]);
        let mut bounded = dec.take((MAX_DECOMPRESSED_METADATA_BYTES + 1) as u64);
        let mut out = String::new();
        bounded.read_to_string(&mut out).ok()?;
        if out.len() > MAX_DECOMPRESSED_METADATA_BYTES {
            return None;
        }
        Some(out)
    } else {
        if bytes.len() > MAX_DECOMPRESSED_METADATA_BYTES {
            return None;
        }
        String::from_utf8(bytes).ok()
    }
}

const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// Injects an uncompressed PNG `tEXt` chunk (`keyword\0text`) right before `IEND`.
pub fn inject_png_text_chunk(
    png_bytes: &[u8],
    keyword: &str,
    text: &str,
) -> Result<Vec<u8>, String> {
    if png_bytes.len() < 8 || png_bytes[..8] != PNG_SIG {
        return Err("Invalid PNG signature".to_string());
    }
    let mut pos = 8usize;
    let mut iend_pos = None;
    while pos + 12 <= png_bytes.len() {
        let Ok(len_bytes) = png_bytes[pos..pos + 4].try_into() else {
            return Err("Corrupt PNG chunk".to_string());
        };
        let len = u32::from_be_bytes(len_bytes) as usize;
        let kind = &png_bytes[pos + 4..pos + 8];
        if pos + 12 + len > png_bytes.len() {
            return Err("Corrupt PNG chunk".to_string());
        }
        if kind == b"IEND" {
            iend_pos = Some(pos);
            break;
        }
        pos += 12 + len;
    }
    let insert_at = iend_pos.ok_or_else(|| "Missing PNG IEND chunk".to_string())?;

    let mut payload = Vec::with_capacity(keyword.len() + 1 + text.len());
    payload.extend_from_slice(keyword.as_bytes());
    payload.push(0);
    payload.extend_from_slice(text.as_bytes());

    let mut hasher = crc32fast::Hasher::new();
    hasher.update(b"tEXt");
    hasher.update(&payload);
    let crc = hasher.finalize();

    let mut out = Vec::with_capacity(png_bytes.len() + 12 + payload.len());
    out.extend_from_slice(&png_bytes[..insert_at]);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(b"tEXt");
    out.extend_from_slice(&payload);
    out.extend_from_slice(&crc.to_be_bytes());
    out.extend_from_slice(&png_bytes[insert_at..]);
    Ok(out)
}

/// Extracts and decodes an embedded DrawCraft or legacy Excalidraw PNG `tEXt` chunk if present.
pub fn extract_png_scene_metadata(png_bytes: &[u8]) -> Option<String> {
    if png_bytes.len() < 8 || png_bytes[..8] != PNG_SIG {
        return None;
    }
    let mut pos = 8usize;
    while pos + 12 <= png_bytes.len() {
        let len = u32::from_be_bytes(png_bytes[pos..pos + 4].try_into().ok()?) as usize;
        let kind = &png_bytes[pos + 4..pos + 8];
        if pos + 12 + len > png_bytes.len() {
            return None;
        }
        if kind == b"tEXt" {
            let data = &png_bytes[pos + 8..pos + 8 + len];
            if let Some(nul) = data.iter().position(|&b| b == 0) {
                let kw = std::str::from_utf8(&data[..nul]).ok()?;
                if kw == DRAWCRAFT_MIME_TYPE || kw == LEGACY_EXCALIDRAW_MIME_TYPE {
                    let body: String = data[nul + 1..].iter().map(|&b| b as char).collect();
                    return decode_scene_metadata(&body);
                }
            }
        }
        if kind == b"IEND" {
            break;
        }
        pos += 12 + len;
    }
    None
}

/// Extracts and decodes embedded scene metadata from a `.drawcraft.svg` or legacy `.excalidraw.svg` file.
pub fn extract_svg_scene_metadata(svg: &str) -> Option<String> {
    if !svg.contains(DRAWCRAFT_MIME_TYPE) && !svg.contains(LEGACY_EXCALIDRAW_MIME_TYPE) {
        return None;
    }
    let start_tag = "<!-- payload-start -->";
    let end_tag = "<!-- payload-end -->";
    let start = svg.find(start_tag)? + start_tag.len();
    let end = svg[start..].find(end_tag)? + start;
    let b64: String = svg[start..end]
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let decoded_bytes = BASE64.decode(b64).ok()?;
    let json_text: String = decoded_bytes.into_iter().map(|b| b as char).collect();
    decode_scene_metadata(&json_text)
}

fn export_bounds_and_size(scene: &Scene, cfg: &ExportConfig) -> (f64, f64, f64, f64, f64) {
    let padding = cfg.padding.max(0.0);
    let bounds =
        get_common_bounds(scene.non_deleted_elements()).unwrap_or([0.0, 0.0, 100.0, 100.0]);
    let min_x = bounds[0];
    let min_y = bounds[1];
    let content_w = (bounds[2] - bounds[0]).max(1.0);
    let content_h = (bounds[3] - bounds[1]).max(1.0);
    (
        min_x,
        min_y,
        content_w + padding * 2.0,
        content_h + padding * 2.0,
        padding,
    )
}

fn prepare_export_scene_with_frame_labels(scene: &Scene, dark_mode: bool) -> Scene {
    let mut out = scene.clone();
    let label_color = if dark_mode {
        parse_hex_color(FRAME_NAME_COLOR_DARK)
            .map(|c| color_to_hex(remove_dark_mode_filter(c)))
            .unwrap_or_else(|| FRAME_NAME_COLOR_LIGHT.to_string())
    } else {
        FRAME_NAME_COLOR_LIGHT.to_string()
    };
    let lh_px = get_line_height_in_px(FRAME_NAME_FONT_SIZE, FRAME_NAME_LINE_HEIGHT);
    let mut expanded = Vec::with_capacity(out.elements.len() + 4);
    for el in out.elements {
        if !el.is_deleted && el.is_frame_like() {
            let truncated = truncate_frame_title(get_frame_like_title(&el), el.width);
            if !truncated.is_empty() {
                expanded.push(Element {
                    id: format!("__frame-label-{}", el.id),
                    kind: "text".to_string(),
                    x: el.x,
                    y: el.y - FRAME_NAME_OFFSET_Y - lh_px,
                    width: el.width.max(1.0),
                    height: lh_px,
                    stroke_color: label_color.clone(),
                    font_family: Some(FONT_FAMILY_HELVETICA),
                    font_size: Some(FRAME_NAME_FONT_SIZE),
                    line_height: Some(FRAME_NAME_LINE_HEIGHT),
                    text_align: Some("left".to_string()),
                    vertical_align: Some("top".to_string()),
                    text: Some(truncated.clone()),
                    original_text: Some(truncated),
                    auto_resize: Some(true),
                    opacity: el.opacity,
                    ..Default::default()
                });
            }
        }
        expanded.push(el);
    }
    out.elements = expanded;
    out
}

/// Renders the scene to a cropped PNG image with optional transparent background, dark mode,
/// scale factor (`1x`, `2x`, `3x`), and embedded `.drawcraft` metadata chunk.
pub fn export_to_png_bytes(scene: &Scene, cfg: &ExportConfig) -> Result<Vec<u8>, String> {
    let scale = if cfg.export_scale.is_finite() {
        cfg.export_scale.clamp(MIN_EXPORT_SCALE, MAX_EXPORT_SCALE)
    } else {
        1.0
    };
    let mut export_scene = prepare_export_scene_with_frame_labels(scene, cfg.export_with_dark_mode);
    let (min_x, min_y, logical_w, logical_h, padding) = export_bounds_and_size(&export_scene, cfg);
    if !logical_w.is_finite() || !logical_h.is_finite() {
        return Err("Export bounds are non-finite".to_string());
    }
    let raw_w = (logical_w * scale).round();
    let raw_h = (logical_h * scale).round();
    if !raw_w.is_finite()
        || !raw_h.is_finite()
        || raw_w < 1.0
        || raw_h < 1.0
        || raw_w > MAX_EXPORT_DIMENSION as f64
        || raw_h > MAX_EXPORT_DIMENSION as f64
    {
        return Err(format!(
            "Export dimensions ({raw_w}x{raw_h}) exceed maximum {MAX_EXPORT_DIMENSION}px limit"
        ));
    }
    let px_w = raw_w as u32;
    let px_h = raw_h as u32;

    export_scene.dark_mode = cfg.export_with_dark_mode;
    export_scene.grid_mode_enabled = false;
    export_scene.view_background_color = if cfg.export_background {
        if is_transparent(&scene.view_background_color) {
            COLOR_WHITE.to_string()
        } else {
            scene.view_background_color.clone()
        }
    } else {
        "transparent".to_string()
    };
    export_scene.camera = Camera {
        scroll_x: -min_x + padding,
        scroll_y: -min_y + padding,
        zoom: scale,
    };

    let mut pixmap = Pixmap::new(px_w, px_h)
        .ok_or_else(|| format!("Failed to allocate {px_w}x{px_h} export pixmap"))?;
    let mut painter = Painter::new(&mut pixmap, 1.0);
    let mut shape_cache = ShapeCache::new();
    let mut image_cache = ImageCache::new();
    let empty_erasure = HashSet::new();
    render_static_scene_with_options(
        &mut painter,
        &export_scene,
        &mut shape_cache,
        &mut image_cache,
        px_w as f32,
        px_h as f32,
        &empty_erasure,
        true,
    );

    let raw_png = pixmap
        .encode_png()
        .map_err(|e| format!("PNG encode failed: {e}"))?;

    if cfg.export_embed_scene {
        let meta = encode_scene_metadata(scene)?;
        inject_png_text_chunk(&raw_png, DRAWCRAFT_MIME_TYPE, &meta)
    } else {
        Ok(raw_png)
    }
}

fn fmt_num(v: f64) -> String {
    let factor = 10f64.powi(MAX_SVG_DECIMALS as i32);
    let rounded = (v * factor).round() / factor;
    if (rounded - rounded.round()).abs() < 1e-6 {
        format!("{}", rounded.round() as i64)
    } else {
        let s = format!("{rounded:.prec$}", prec = MAX_SVG_DECIMALS);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

fn ops_to_svg_d(ops: &[Op]) -> String {
    let mut d = String::new();
    for op in ops {
        match *op {
            Op::Move(x, y) => {
                let _ = write!(d, "M{} {} ", fmt_num(x), fmt_num(y));
            }
            Op::LineTo(x, y) => {
                let _ = write!(d, "L{} {} ", fmt_num(x), fmt_num(y));
            }
            Op::BCurveTo(x1, y1, x2, y2, x, y) => {
                let _ = write!(
                    d,
                    "C{} {}, {} {}, {} {} ",
                    fmt_num(x1),
                    fmt_num(y1),
                    fmt_num(x2),
                    fmt_num(y2),
                    fmt_num(x),
                    fmt_num(y)
                );
            }
        }
    }
    d.trim_end().to_string()
}

fn freehand_ops_to_svg_d(ops: &[FreehandOp]) -> String {
    let mut d = String::new();
    for op in ops {
        match *op {
            FreehandOp::Move(x, y) => {
                let _ = write!(d, "M{} {} ", fmt_num(x), fmt_num(y));
            }
            FreehandOp::QuadTo(x1, y1, x, y) => {
                let _ = write!(
                    d,
                    "Q{} {}, {} {} ",
                    fmt_num(x1),
                    fmt_num(y1),
                    fmt_num(x),
                    fmt_num(y)
                );
            }
            FreehandOp::LineTo(x, y) => {
                let _ = write!(d, "L{} {} ", fmt_num(x), fmt_num(y));
            }
            FreehandOp::Close => {
                d.push_str("Z ");
            }
        }
    }
    d.trim_end().to_string()
}

fn color_hex_for_svg(hex: &str, dark_mode: bool) -> Option<String> {
    if is_transparent(hex) {
        return None;
    }
    let c = parse_hex_color(hex)?;
    Some(color_to_hex(apply_dark_mode_filter(c, dark_mode)))
}

fn sanitize_svg_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else {
            let _ = write!(out, "_x{:x}_", ch as u32);
        }
    }
    if out.is_empty() {
        "_".to_string()
    } else {
        out
    }
}

fn is_safe_svg_image_data_url(url: &str) -> bool {
    let Some((prefix, payload)) = url.split_once(',') else {
        return false;
    };
    let normalized_prefix = prefix.to_ascii_lowercase();
    let allowed = matches!(
        normalized_prefix.as_str(),
        "data:image/png;base64"
            | "data:image/jpeg;base64"
            | "data:image/jpg;base64"
            | "data:image/webp;base64"
            | "data:image/gif;base64"
            | "data:image/bmp;base64"
    );
    allowed
        && !payload.is_empty()
        && payload.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'+' | b'/' | b'=' | b' ' | b'\n' | b'\r' | b'\t')
        })
}

/// Exports the scene to standards-compliant DrawCraft SVG with bundled WOFF2 font declarations,
/// arrow label masks, embedded image symbols, dark-mode filtering, and optional embedded scene JSON.
pub fn export_to_svg_string(scene: &Scene, cfg: &ExportConfig) -> Result<String, String> {
    let scale = if cfg.export_scale.is_finite() {
        cfg.export_scale.clamp(MIN_EXPORT_SCALE, MAX_EXPORT_SCALE)
    } else {
        1.0
    };
    let export_scene = prepare_export_scene_with_frame_labels(scene, cfg.export_with_dark_mode);
    let (min_x, min_y, logical_w, logical_h, padding) = export_bounds_and_size(&export_scene, cfg);
    let offset_x = -min_x + padding;
    let offset_y = -min_y + padding;
    let export_w = logical_w * scale;
    let export_h = logical_h * scale;
    if !logical_w.is_finite()
        || !logical_h.is_finite()
        || !export_w.is_finite()
        || !export_h.is_finite()
    {
        return Err("Export bounds are non-finite".to_string());
    }

    let canvas_bg_hex = if is_transparent(&export_scene.view_background_color) {
        COLOR_WHITE
    } else {
        export_scene.view_background_color.as_str()
    };
    let effective_bg =
        color_hex_for_svg(canvas_bg_hex, cfg.export_with_dark_mode).unwrap_or_else(|| {
            if cfg.export_with_dark_mode {
                "#121212".to_string()
            } else {
                "#ffffff".to_string()
            }
        });

    let mut used_fonts: BTreeSet<i64> = BTreeSet::new();
    for el in export_scene.non_deleted_elements() {
        if el.is_text() {
            used_fonts.insert(el.font_family.unwrap_or(DEFAULT_FONT_FAMILY));
        }
    }

    let mut defs_body = String::new();
    defs_body.push_str("    <style class=\"style-fonts\">\n");
    for family in used_fonts {
        let name = FontRegistry::css_font_family_name(family);
        for woff2 in FontRegistry::woff2_slices(family) {
            let b64 = BASE64.encode(woff2);
            let _ = writeln!(
                defs_body,
                "      @font-face {{ font-family: \"{}\"; src: url(\"data:font/woff2;base64,{}\") format(\"woff2\"); }}",
                xml_escape(name),
                b64
            );
        }
    }
    defs_body.push_str("    </style>\n");

    let mut body = String::new();
    if cfg.export_background && !is_transparent(&export_scene.view_background_color) {
        let _ = writeln!(
            body,
            "  <rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
            fmt_num(logical_w),
            fmt_num(logical_h),
            xml_escape(&effective_bg)
        );
    }

    let mut emitted_symbols: BTreeSet<String> = BTreeSet::new();
    let mut emitted_frame_clips: BTreeSet<String> = BTreeSet::new();

    for el in export_scene.non_deleted_elements() {
        if el.is_text()
            && el
                .container_id
                .as_ref()
                .is_some_and(|_| get_container_element(el, &export_scene.elements).is_some())
        {
            continue;
        }
        let mut clip_id_to_wrap: Option<String> = None;
        if let Some(fid) = &el.frame_id {
            if is_frame_clippable(el, &export_scene.elements) {
                if let Some(frame) = export_scene
                    .elements
                    .iter()
                    .find(|f| !f.is_deleted && &f.id == fid && f.is_frame_like())
                {
                    let cid = format!("frame-clip-{}", sanitize_svg_id(&frame.id));
                    if emitted_frame_clips.insert(frame.id.clone()) {
                        let _ = writeln!(
                            defs_body,
                            "    <clipPath id=\"{cid}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" ry=\"{}\"/></clipPath>",
                            fmt_num(frame.x + offset_x),
                            fmt_num(frame.y + offset_y),
                            fmt_num(frame.width),
                            fmt_num(frame.height),
                            fmt_num(FRAME_RADIUS),
                            fmt_num(FRAME_RADIUS)
                        );
                    }
                    clip_id_to_wrap = Some(cid);
                }
            }
        }
        if let Some(cid) = &clip_id_to_wrap {
            let _ = writeln!(body, "  <g clip-path=\"url(#{cid})\">");
        }
        render_element_to_svg(
            el,
            &export_scene,
            offset_x,
            offset_y,
            cfg.export_with_dark_mode,
            &effective_bg,
            &mut defs_body,
            &mut body,
            &mut emitted_symbols,
        )?;
        if let Some(bt) = get_bound_text_element(el, &export_scene.elements) {
            render_element_to_svg(
                bt,
                &export_scene,
                offset_x,
                offset_y,
                cfg.export_with_dark_mode,
                &effective_bg,
                &mut defs_body,
                &mut body,
                &mut emitted_symbols,
            )?;
        }
        if clip_id_to_wrap.is_some() {
            body.push_str("  </g>\n");
        }
    }

    let mut svg = String::new();
    let _ = write!(
        svg,
        "<svg version=\"1.1\" xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" width=\"{}\" height=\"{}\">",
        fmt_num(logical_w),
        fmt_num(logical_h),
        fmt_num(export_w),
        fmt_num(export_h),
    );
    svg.push_str("<!-- svg-source:drawcraft --><metadata>");
    if cfg.export_embed_scene {
        let meta = encode_scene_metadata(scene)?;
        let b64 = BASE64.encode(meta.as_bytes());
        let _ = write!(
            svg,
            "<!-- payload-type:{DRAWCRAFT_MIME_TYPE} --><!-- payload-version:2 --><!-- payload-start -->{b64}<!-- payload-end -->"
        );
    }
    svg.push_str("</metadata>\n  <defs>\n");
    svg.push_str(&defs_body);
    svg.push_str("  </defs>\n");
    svg.push_str(&body);
    svg.push_str("</svg>\n");
    Ok(svg)
}

#[allow(clippy::too_many_arguments)]
fn render_element_to_svg(
    el: &Element,
    scene: &Scene,
    offset_x: f64,
    offset_y: f64,
    dark_mode: bool,
    canvas_bg_hex: &str,
    defs_body: &mut String,
    body: &mut String,
    emitted_symbols: &mut BTreeSet<String>,
) -> Result<(), String> {
    let alpha = (el.opacity as f64 / 100.0).clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return Ok(());
    }

    let (eff_x, eff_y, eff_angle) = if el.is_text() {
        if let Some(container) = get_container_element(el, &scene.elements) {
            if container.is_arrow() {
                let [lx, ly] = get_bound_text_position_on_arrow(container, el);
                (lx, ly, 0.0)
            } else {
                (el.x, el.y, el.angle)
            }
        } else {
            (el.x, el.y, el.angle)
        }
    } else {
        (el.x, el.y, el.angle)
    };

    let [ax1, ay1, ax2, ay2, _, _] = get_element_absolute_coords(el);
    let container_arrow = if el.is_text() {
        get_container_element(el, &scene.elements).filter(|c| c.is_arrow())
    } else {
        None
    };
    let (cx, cy) = if let Some(container) = container_arrow {
        let [lx1, ly1, lx2, ly2, _, _] = get_element_absolute_coords(container);
        (
            (lx2 - lx1) / 2.0 - (eff_x - lx1),
            (ly2 - ly1) / 2.0 - (eff_y - ly1),
        )
    } else {
        (
            (ax2 - ax1) / 2.0 - (eff_x - ax1),
            (ay2 - ay1) / 2.0 - (eff_y - ay1),
        )
    };

    let degree = eff_angle.to_degrees();
    let tx = eff_x + offset_x;
    let ty = eff_y + offset_y;
    let transform = if degree.abs() > 1e-6 {
        format!(
            "translate({} {}) rotate({} {} {})",
            fmt_num(tx),
            fmt_num(ty),
            fmt_num(degree),
            fmt_num(cx),
            fmt_num(cy)
        )
    } else {
        format!("translate({} {})", fmt_num(tx), fmt_num(ty))
    };

    let opacity_attr = if (alpha - 1.0).abs() > 1e-4 {
        format!(
            " stroke-opacity=\"{}\" fill-opacity=\"{}\"",
            fmt_num(alpha),
            fmt_num(alpha)
        )
    } else {
        String::new()
    };

    if el.is_frame_like() {
        let fc = if el.kind == "magicframe" {
            if dark_mode {
                color_hex_for_svg("#1d8264", true).unwrap_or_else(|| "#1d8264".to_string())
            } else {
                "#7affd7".to_string()
            }
        } else {
            color_hex_for_svg(FRAME_STROKE_COLOR, dark_mode)
                .unwrap_or_else(|| FRAME_STROKE_COLOR.to_string())
        };
        let _ = writeln!(
            body,
            "  <rect transform=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"{}/>",
            transform,
            fmt_num(el.width),
            fmt_num(el.height),
            fmt_num(FRAME_RADIUS),
            fmt_num(FRAME_RADIUS),
            xml_escape(&fc),
            fmt_num(FRAME_STROKE_WIDTH),
            opacity_attr
        );
        return Ok(());
    }

    if el.is_image() {
        if let Some(fid) = &el.file_id {
            if let Some(fdata) = scene.files.get(fid) {
                if !is_safe_svg_image_data_url(&fdata.data_url) {
                    return Err(format!(
                        "Unsupported or unsafe image data URL for file `{fid}`"
                    ));
                }
                let sym_id = format!("image-{}", sanitize_svg_id(fid));
                if emitted_symbols.insert(fid.clone()) {
                    let _ = writeln!(
                        defs_body,
                        "    <symbol id=\"{sym_id}\"><image href=\"{}\" preserveAspectRatio=\"none\" width=\"100%\" height=\"100%\"/></symbol>",
                        xml_escape(&fdata.data_url)
                    );
                }
                let clip_attr = if let Some(r) =
                    el.corner_radius(el.width.min(el.height)).checked_pos()
                {
                    let clip_id = format!("image-clip-{}", sanitize_svg_id(&el.id));
                    let _ = writeln!(
                        defs_body,
                        "    <clipPath id=\"{clip_id}\"><rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" rx=\"{}\" ry=\"{}\"/></clipPath>",
                        fmt_num(el.width),
                        fmt_num(el.height),
                        fmt_num(r),
                        fmt_num(r)
                    );
                    format!(" clip-path=\"url(#{clip_id})\"")
                } else {
                    String::new()
                };
                let scale_attr = match el.scale {
                    Some([sx, sy]) if (sx - 1.0).abs() > 1e-6 || (sy - 1.0).abs() > 1e-6 => {
                        let hcx = el.width / 2.0;
                        let hcy = el.height / 2.0;
                        format!(
                            " transform=\"translate({} {}) scale({} {}) translate({} {})\"",
                            fmt_num(hcx),
                            fmt_num(hcy),
                            fmt_num(sx),
                            fmt_num(sy),
                            fmt_num(-hcx),
                            fmt_num(-hcy)
                        )
                    }
                    _ => String::new(),
                };
                let _ = writeln!(
                    body,
                    "  <g transform=\"{}\"{clip_attr}><use href=\"#{sym_id}\" width=\"{}\" height=\"{}\" opacity=\"{}\"{scale_attr}/></g>",
                    transform,
                    fmt_num(el.width),
                    fmt_num(el.height),
                    fmt_num(alpha)
                );
            }
        }
        return Ok(());
    }

    let stroke_hex = color_hex_for_svg(&el.stroke_color, dark_mode);
    let bg_hex = color_hex_for_svg(&el.background_color, dark_mode);

    if el.is_text() {
        let ff = el.font_family.unwrap_or(DEFAULT_FONT_FAMILY);
        let fs = el.font_size.unwrap_or(DEFAULT_FONT_SIZE);
        let lh = el.line_height.unwrap_or_else(|| get_line_height(ff));
        let lh_px = get_line_height_in_px(fs, lh);
        let v_off = get_vertical_offset(ff, fs, lh_px);
        let align = el.text_align.as_deref().unwrap_or("left");
        let (hx, anchor) = match align {
            "center" => (el.width / 2.0, "middle"),
            "right" => (el.width, "end"),
            _ => (0.0, "start"),
        };
        let fill = stroke_hex.as_deref().unwrap_or("none");
        let font_css = FontRegistry::css_font_family_name(ff);
        let raw_text = el.text.as_deref().unwrap_or("");
        let norm = normalize_text(raw_text);
        let _ = writeln!(body, "  <g transform=\"{transform}\"{opacity_attr}>");
        for (i, line) in norm.split('\n').enumerate() {
            let y = i as f64 * lh_px + v_off;
            let _ = writeln!(
                body,
                "    <text x=\"{}\" y=\"{}\" font-family=\"{}, sans-serif\" font-size=\"{}px\" fill=\"{}\" text-anchor=\"{}\" style=\"white-space: pre;\" dominant-baseline=\"alphabetic\">{}</text>",
                fmt_num(hx),
                fmt_num(y),
                xml_escape(font_css),
                fmt_num(fs),
                xml_escape(fill),
                anchor,
                xml_escape(line)
            );
        }
        body.push_str("  </g>\n");
        return Ok(());
    }

    let mask_attr = if el.is_arrow() {
        if let Some(label) = get_bound_text_element(el, &scene.elements) {
            let [lx, ly] = get_bound_text_position_on_arrow(el, label);
            let pad = BOUND_TEXT_PADDING;
            let mx = (lx - eff_x) - pad + tx;
            let my = (ly - eff_y) - pad + ty;
            let mw = label.width + pad * 2.0;
            let mh = label.height + pad * 2.0;
            let total_w = (el.width + 200.0).max(mw + 200.0);
            let total_h = (el.height + 200.0).max(mh + 200.0);
            let mask_id = format!("mask-{}", sanitize_svg_id(&el.id));
            let _ = writeln!(
                defs_body,
                "    <mask id=\"{mask_id}\" maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{}\" height=\"{}\"><rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"#fff\"/><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#000\"/></mask>",
                fmt_num(tx + total_w),
                fmt_num(ty + total_h),
                fmt_num(tx + total_w),
                fmt_num(ty + total_h),
                fmt_num(mx),
                fmt_num(my),
                fmt_num(mw),
                fmt_num(mh),
            );
            format!(" mask=\"url(#{mask_id})\"")
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    let stroke_w = if el.stroke_style != StrokeStyle::Solid {
        el.stroke_width + 0.5
    } else {
        el.stroke_width
    };
    let dash_attr = match el.stroke_style {
        StrokeStyle::Solid => String::new(),
        StrokeStyle::Dashed => {
            format!(" stroke-dasharray=\"8 {}\"", fmt_num(8.0 + el.stroke_width))
        }
        StrokeStyle::Dotted => format!(
            " stroke-dasharray=\"1.5 {}\"",
            fmt_num(6.0 + el.stroke_width)
        ),
    };
    let arrowhead_dash = match el.stroke_style {
        StrokeStyle::Dotted => {
            let sw = el.stroke_width - 1.0;
            let gap = (6.0 + sw - 1.0).max(1.0);
            format!(" stroke-dasharray=\"1.5 {}\"", fmt_num(gap))
        }
        _ => String::new(),
    };

    let _ = writeln!(
        body,
        "  <g stroke-linecap=\"round\" stroke-linejoin=\"round\"{}{}>",
        mask_attr, opacity_attr
    );

    let items = generate_element_shapes(el);
    let sketch_w = (el.stroke_width / 2.0).max(0.5);
    let fill_rule = if el.kind == "line"
        && el.points.as_deref().is_some_and(is_path_a_loop)
        && bg_hex.is_some()
    {
        " fill-rule=\"evenodd\""
    } else {
        ""
    };

    for item in items {
        match item {
            GeneratedShapeItem::Rough {
                drawable,
                fill_role,
                is_arrowhead,
            } => {
                let d_dash = if is_arrowhead {
                    &arrowhead_dash
                } else {
                    &dash_attr
                };
                for set in drawable.sets {
                    let d = ops_to_svg_d(&set.ops);
                    if d.is_empty() {
                        continue;
                    }
                    match set.kind {
                        OpSetKind::Path => {
                            if let Some(sc) = &stroke_hex {
                                let _ = writeln!(
                                    body,
                                    "    <path d=\"{d}\" stroke=\"{}\" stroke-width=\"{}\" fill=\"none\"{d_dash} transform=\"{transform}\"/>",
                                    xml_escape(sc),
                                    fmt_num(stroke_w)
                                );
                            }
                        }
                        OpSetKind::FillPath => {
                            let fc = match fill_role {
                                FillColorRole::ElementBackground => bg_hex.as_deref(),
                                FillColorRole::ElementStroke => stroke_hex.as_deref(),
                                FillColorRole::CanvasBackground => Some(canvas_bg_hex),
                            };
                            if let Some(fill) = fc {
                                let _ = writeln!(
                                    body,
                                    "    <path d=\"{d}\" stroke=\"none\" fill=\"{}\"{fill_rule} transform=\"{transform}\"/>",
                                    xml_escape(fill)
                                );
                            }
                        }
                        OpSetKind::FillSketch => {
                            if let Some(bc) = &bg_hex {
                                let _ = writeln!(
                                    body,
                                    "    <path d=\"{d}\" stroke=\"{}\" stroke-width=\"{}\" fill=\"none\" transform=\"{transform}\"/>",
                                    xml_escape(bc),
                                    fmt_num(sketch_w)
                                );
                            }
                        }
                    }
                }
            }
            GeneratedShapeItem::FreedrawStroke { ops } => {
                let d = freehand_ops_to_svg_d(&ops);
                if !d.is_empty() {
                    if let Some(sc) = &stroke_hex {
                        let _ = writeln!(
                            body,
                            "    <path d=\"{d}\" fill=\"{}\" stroke=\"none\" transform=\"{transform}\"/>",
                            xml_escape(sc)
                        );
                    }
                }
            }
        }
    }
    body.push_str("  </g>\n");
    Ok(())
}

trait CheckedPos {
    fn checked_pos(self) -> Option<f64>;
}

impl CheckedPos for f64 {
    fn checked_pos(self) -> Option<f64> {
        if self > 0.0 {
            Some(self)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawcraft_core::{BinaryFileData, Element, Roundness, RoundnessType};
    use std::collections::HashMap;

    #[test]
    fn svg_export_rejects_non_raster_data_url_and_sanitizes_scale_and_ids() {
        let mut scene = Scene::default();
        let bad_img = Element {
            id: "img-bad".to_string(),
            kind: "image".to_string(),
            width: 40.0,
            height: 40.0,
            file_id: Some("file-evil".to_string()),
            ..Default::default()
        };
        scene.elements.push(bad_img);

        let mut files = HashMap::new();
        files.insert(
            "file-evil".to_string(),
            BinaryFileData {
                id: "file-evil".to_string(),
                mime_type: "image/png".to_string(),
                data_url: "https://attacker.example/track?leak=1".to_string(),
                created: 0,
                last_retrieved: None,
            },
        );
        scene.files = files;

        let cfg = ExportConfig::from_scene(&scene);
        let res = export_to_svg_string(&scene, &cfg);
        assert!(
            res.is_err(),
            "external image URL must be rejected: {:?}",
            res.as_ref().map(|s| &s[..s.len().min(200)])
        );

        // Non-finite scale and CSS-breaking element IDs must also be safe.
        let mut scene2 = Scene::default();
        let frame = Element {
            id: "f)on(click".to_string(),
            kind: "frame".to_string(),
            width: 100.0,
            height: 100.0,
            ..Default::default()
        };
        let rect = Element {
            id: "r)bad".to_string(),
            kind: "rectangle".to_string(),
            x: 10.0,
            y: 10.0,
            width: 20.0,
            height: 20.0,
            frame_id: Some(frame.id.clone()),
            roundness: Some(Roundness {
                kind: RoundnessType::AdaptiveRadius,
                value: None,
            }),
            ..Default::default()
        };
        scene2.elements.push(frame);
        scene2.elements.push(rect);

        let mut bad_scale_cfg = ExportConfig::from_scene(&scene2);
        bad_scale_cfg.export_scale = f64::INFINITY;
        let svg = export_to_svg_string(&scene2, &bad_scale_cfg).expect("finite fallback scale");
        assert!(!svg.contains("width=\"inf\""), "SVG width must be finite");
        assert!(!svg.contains("height=\"inf\""), "SVG height must be finite");
        assert!(
            !svg.contains("frame-clip-f)"),
            "frame clip ID must sanitize CSS delimiter chars: {svg}"
        );
    }
}
