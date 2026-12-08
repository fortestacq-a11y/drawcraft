use std::collections::{HashMap, HashSet};

use drawcraft_core::{
    build_text_outline_ops, generate_element_shapes, get_bound_text_element,
    get_bound_text_position_on_arrow, get_container_element, get_element_absolute_coords,
    get_line_height, is_frame_clippable, is_transparent, Element, FillColorRole, FreehandOp,
    GeneratedShapeItem, Scene, StrokeStyle, TextOutlineOp, BOUND_TEXT_PADDING, DEFAULT_FONT_FAMILY,
    DEFAULT_FONT_SIZE, ELEMENT_READY_TO_ERASE_OPACITY, FRAME_RADIUS, FRAME_STROKE_COLOR,
    FRAME_STROKE_WIDTH,
};
use drawcraft_rough::{Op, OpSetKind};
use tiny_skia::{Color, LineCap, LineJoin, Path, PathBuilder, Stroke, StrokeDash};

use crate::color::{apply_dark_mode_filter, parse_hex_color, with_alpha};
use crate::image_cache::ImageCache;
use crate::painter::{round_rect_path, Painter};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CachedOpKind {
    Stroke,
    Fill(FillColorRole),
    Sketch,
    FreedrawFill,
}

#[derive(Clone)]
pub struct CachedPathItem {
    pub kind: CachedOpKind,
    pub path: Path,
    pub is_arrowhead: bool,
}

#[derive(Default)]
pub struct ShapeCache {
    cache: HashMap<(String, i64, i64), Vec<CachedPathItem>>,
    latest_for_id: HashMap<String, (i64, i64)>,
}

impl ShapeCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.cache.clear();
        self.latest_for_id.clear();
    }

    pub fn paths_for(&mut self, element: &Element) -> &[CachedPathItem] {
        let key = (element.id.clone(), element.version, element.version_nonce);
        if !self.cache.contains_key(&key) {
            if let Some((prev_ver, prev_nonce)) = self
                .latest_for_id
                .insert(element.id.clone(), (element.version, element.version_nonce))
            {
                if (prev_ver, prev_nonce) != (element.version, element.version_nonce) {
                    self.cache
                        .remove(&(element.id.clone(), prev_ver, prev_nonce));
                }
            }
            let built = build_cached_paths_for(element);
            self.cache.insert(key.clone(), built);
        }
        self.cache.get(&key).map(Vec::as_slice).unwrap_or(&[])
    }
}

fn build_cached_paths_for(element: &Element) -> Vec<CachedPathItem> {
    if element.is_text() {
        let text = element.text.as_deref().unwrap_or("");
        if text.is_empty() {
            return Vec::new();
        }
        let ff = element.font_family.unwrap_or(DEFAULT_FONT_FAMILY);
        let fs = element.font_size.unwrap_or(DEFAULT_FONT_SIZE);
        let lh = element.line_height.unwrap_or_else(|| get_line_height(ff));
        let align = element.text_align.as_deref().unwrap_or("left");
        let ops = build_text_outline_ops(text, ff, fs, lh, element.width, align);
        return text_ops_to_path(&ops)
            .map(|path| {
                vec![CachedPathItem {
                    kind: CachedOpKind::FreedrawFill,
                    path,
                    is_arrowhead: false,
                }]
            })
            .unwrap_or_default();
    }
    let items = generate_element_shapes(element);
    let mut out = Vec::new();
    for item in items {
        match item {
            GeneratedShapeItem::Rough {
                drawable,
                fill_role,
                is_arrowhead,
            } => {
                for set in drawable.sets {
                    if let Some(path) = ops_to_path(&set.ops) {
                        let kind = match set.kind {
                            OpSetKind::Path => CachedOpKind::Stroke,
                            OpSetKind::FillPath => CachedOpKind::Fill(fill_role),
                            OpSetKind::FillSketch => CachedOpKind::Sketch,
                        };
                        out.push(CachedPathItem {
                            kind,
                            path,
                            is_arrowhead,
                        });
                    }
                }
            }
            GeneratedShapeItem::FreedrawStroke { ops } => {
                if let Some(path) = freehand_ops_to_path(&ops) {
                    out.push(CachedPathItem {
                        kind: CachedOpKind::FreedrawFill,
                        path,
                        is_arrowhead: false,
                    });
                }
            }
        }
    }
    out
}

fn ops_to_path(ops: &[Op]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let mut started = false;
    for op in ops {
        match *op {
            Op::Move(x, y) => {
                pb.move_to(x as f32, y as f32);
                started = true;
            }
            Op::LineTo(x, y) => {
                if started {
                    pb.line_to(x as f32, y as f32);
                } else {
                    pb.move_to(x as f32, y as f32);
                    started = true;
                }
            }
            Op::BCurveTo(x1, y1, x2, y2, x, y) => {
                if !started {
                    pb.move_to(x1 as f32, y1 as f32);
                    started = true;
                }
                pb.cubic_to(
                    x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32,
                );
            }
        }
    }
    pb.finish()
}

fn freehand_ops_to_path(ops: &[FreehandOp]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let mut started = false;
    for op in ops {
        match *op {
            FreehandOp::Move(x, y) => {
                pb.move_to(x as f32, y as f32);
                started = true;
            }
            FreehandOp::QuadTo(x1, y1, x, y) => {
                if !started {
                    pb.move_to(x1 as f32, y1 as f32);
                    started = true;
                }
                pb.quad_to(x1 as f32, y1 as f32, x as f32, y as f32);
            }
            FreehandOp::LineTo(x, y) => {
                if !started {
                    pb.move_to(x as f32, y as f32);
                    started = true;
                } else {
                    pb.line_to(x as f32, y as f32);
                }
            }
            FreehandOp::Close => pb.close(),
        }
    }
    pb.finish()
}

pub(crate) fn text_ops_to_path(ops: &[TextOutlineOp]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let mut has_cmd = false;
    for op in ops {
        match *op {
            TextOutlineOp::Move(x, y) => {
                pb.move_to(x, y);
                has_cmd = true;
            }
            TextOutlineOp::Line(x, y) => {
                if has_cmd {
                    pb.line_to(x, y);
                }
            }
            TextOutlineOp::Quad(x1, y1, x, y) => {
                if has_cmd {
                    pb.quad_to(x1, y1, x, y);
                }
            }
            TextOutlineOp::Cubic(x1, y1, x2, y2, x, y) => {
                if has_cmd {
                    pb.cubic_to(x1, y1, x2, y2, x, y);
                }
            }
            TextOutlineOp::Close => {
                if has_cmd {
                    pb.close();
                }
            }
        }
    }
    pb.finish()
}

pub fn render_static_scene(
    painter: &mut Painter,
    scene: &Scene,
    shape_cache: &mut ShapeCache,
    image_cache: &mut ImageCache,
    logical_width: f32,
    logical_height: f32,
) {
    render_static_scene_with_options(
        painter,
        scene,
        shape_cache,
        image_cache,
        logical_width,
        logical_height,
        &HashSet::new(),
        false,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn render_static_scene_with_options(
    painter: &mut Painter,
    scene: &Scene,
    shape_cache: &mut ShapeCache,
    image_cache: &mut ImageCache,
    logical_width: f32,
    logical_height: f32,
    elements_pending_erasure: &HashSet<String>,
    is_export: bool,
) {
    let transparent_bg = is_transparent(&scene.view_background_color);
    let fallback_bg = if scene.dark_mode {
        Color::from_rgba8(0x12, 0x12, 0x12, 255)
    } else {
        Color::from_rgba8(255, 255, 255, 255)
    };
    let bg = parse_hex_color(&scene.view_background_color)
        .map(|c| apply_dark_mode_filter(c, scene.dark_mode))
        .unwrap_or(fallback_bg);
    painter.clear_all(if transparent_bg {
        Color::TRANSPARENT
    } else {
        bg
    });

    painter.save();
    painter.scale_by(scene.camera.zoom as f32, scene.camera.zoom as f32);
    painter.translate(scene.camera.scroll_x as f32, scene.camera.scroll_y as f32);

    if scene.grid_mode_enabled {
        draw_grid(painter, scene, logical_width, logical_height);
    }

    for el in &scene.elements {
        if el.is_deleted {
            continue;
        }
        draw_element(
            painter,
            el,
            scene,
            shape_cache,
            image_cache,
            scene.dark_mode,
            bg,
            elements_pending_erasure,
            is_export,
        );
    }

    painter.restore();
}

fn draw_grid(painter: &mut Painter, scene: &Scene, logical_w: f32, logical_h: f32) {
    let grid_size = scene.grid_size.max(4) as f64;
    let step = scene.grid_step.max(1);
    let vis = scene.camera.visible_bounds(logical_w, logical_h);
    let zoom = scene.camera.zoom.max(0.01);
    let scale = (painter.pixmap_width() as f64 / logical_w.max(1.0) as f64).max(1.0);
    let device_pixels = zoom * scale;
    let actual_grid_size = grid_size * zoom;

    let bold = apply_dark_mode_filter(Color::from_rgba8(0xdd, 0xdd, 0xdd, 255), scene.dark_mode);
    let light = apply_dark_mode_filter(Color::from_rgba8(0xe5, 0xe5, 0xe5, 255), scene.dark_mode);

    let snap = |pos_scene: f64, scroll: f64, max_css_px: f64| -> (f32, f32) {
        let width_dev = scale.min(max_css_px * device_pixels);
        if width_dev < 1.0 {
            return (pos_scene as f32, (width_dev / device_pixels) as f32);
        }
        let whole_w = width_dev.round() as i64;
        let center = if whole_w % 2 != 0 { 0.5 } else { 0.0 };
        let dev_pos = (pos_scene + scroll) * device_pixels;
        let snapped_dev = (dev_pos - center).round() + center;
        let snapped_scene = snapped_dev / device_pixels - scroll;
        (
            snapped_scene as f32,
            (whole_w as f64 / device_pixels) as f32,
        )
    };

    let space = (1.0 / zoom) as f32;
    let xs = (vis[0] / grid_size).floor() as i64;
    let xe = (vis[2] / grid_size).ceil() as i64;
    let ys = (vis[1] / grid_size).floor() as i64;
    let ye = (vis[3] / grid_size).ceil() as i64;
    if !vis.iter().all(|v| v.is_finite())
        || xe.saturating_sub(xs) > 4096
        || ye.saturating_sub(ys) > 4096
    {
        return;
    }

    for i in xs..=xe {
        let is_bold = step > 1 && i % step == 0;
        if !is_bold && actual_grid_size < 10.0 {
            continue;
        }
        let (x, lw) = snap(
            i as f64 * grid_size,
            scene.camera.scroll_x,
            if is_bold { 4.0 } else { 1.0 },
        );
        if is_bold {
            let stroke = Stroke {
                width: lw,
                ..Default::default()
            };
            painter.stroke_line(x, vis[1] as f32, x, vis[3] as f32, bold, &stroke);
        } else {
            let stroke = Stroke {
                width: lw,
                dash: StrokeDash::new(vec![lw * 3.0, space + lw + space], 0.0),
                ..Default::default()
            };
            painter.stroke_line(x, vis[1] as f32, x, vis[3] as f32, light, &stroke);
        }
    }
    for i in ys..=ye {
        let is_bold = step > 1 && i % step == 0;
        if !is_bold && actual_grid_size < 10.0 {
            continue;
        }
        let (y, lw) = snap(
            i as f64 * grid_size,
            scene.camera.scroll_y,
            if is_bold { 4.0 } else { 1.0 },
        );
        if is_bold {
            let stroke = Stroke {
                width: lw,
                ..Default::default()
            };
            painter.stroke_line(vis[0] as f32, y, vis[2] as f32, y, bold, &stroke);
        } else {
            let stroke = Stroke {
                width: lw,
                dash: StrokeDash::new(vec![lw * 3.0, space + lw + space], 0.0),
                ..Default::default()
            };
            painter.stroke_line(vis[0] as f32, y, vis[2] as f32, y, light, &stroke);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_element(
    painter: &mut Painter,
    element: &Element,
    scene: &Scene,
    shape_cache: &mut ShapeCache,
    image_cache: &mut ImageCache,
    dark_mode: bool,
    canvas_bg: Color,
    elements_pending_erasure: &HashSet<String>,
    is_export: bool,
) {
    let containing_frame = element.frame_id.as_deref().and_then(|fid| {
        scene
            .elements
            .iter()
            .find(|e| !e.is_deleted && e.id == fid && e.is_frame_like())
    });
    let frame_opacity = containing_frame
        .map(|f| (f.opacity.clamp(0, 100) as f32) / 100.0)
        .unwrap_or(1.0);
    let mut alpha = frame_opacity * (element.opacity.clamp(0, 100) as f32 / 100.0);
    if elements_pending_erasure.contains(&element.id)
        || containing_frame.is_some_and(|f| elements_pending_erasure.contains(&f.id))
    {
        alpha *= (ELEMENT_READY_TO_ERASE_OPACITY as f32) / 100.0;
    }
    if alpha <= 0.0 {
        return;
    }

    let frame_zoom = if is_export {
        1.0
    } else {
        scene.camera.zoom.max(0.01) as f32
    };
    let frame_clipped = if let Some(frame) = containing_frame {
        if is_frame_clippable(element, &scene.elements) {
            painter.push_clip_round_rect(
                frame.x as f32,
                frame.y as f32,
                frame.width as f32,
                frame.height as f32,
                (FRAME_RADIUS as f32) / frame_zoom,
            )
        } else {
            false
        }
    } else {
        false
    };

    // Arrow labels derive their global top-left from their container arrow, with angle = 0.
    let (eff_x, eff_y, eff_angle) = if element.is_text() {
        if let Some(container) = get_container_element(element, &scene.elements) {
            if container.is_arrow() {
                let [lx, ly] = get_bound_text_position_on_arrow(container, element);
                (lx, ly, 0.0)
            } else {
                (element.x, element.y, element.angle)
            }
        } else {
            (element.x, element.y, element.angle)
        }
    } else {
        (element.x, element.y, element.angle)
    };

    // Cut an even-odd label hole out of an arrow shaft if this arrow has a bound text label.
    let arrow_label_clipped = if element.is_arrow() {
        if let Some(label) = get_bound_text_element(element, &scene.elements) {
            let [lx, ly] = get_bound_text_position_on_arrow(element, label);
            let pad = BOUND_TEXT_PADDING as f32;
            let [ax1, ay1, ax2, ay2, _, _] = get_element_absolute_coords(element);
            let outer_half = (ax2 - ax1).abs().max((ay2 - ay1).abs()) as f32 + 200.0;
            let acx = ((ax1 + ax2) / 2.0) as f32;
            let acy = ((ay1 + ay2) / 2.0) as f32;
            painter.push_even_odd_hole_clip(
                [
                    acx - outer_half,
                    acy - outer_half,
                    outer_half * 2.0,
                    outer_half * 2.0,
                ],
                [
                    lx as f32 - pad,
                    ly as f32 - pad,
                    label.width as f32 + pad * 2.0,
                    label.height as f32 + pad * 2.0,
                ],
            )
        } else {
            false
        }
    } else {
        false
    };

    // Center-origin rotation matching DrawCraft's renderElement.ts:
    let [x1, y1, x2, y2, cx, cy] =
        if element.is_text() && (eff_x != element.x || eff_y != element.y) {
            [
                eff_x,
                eff_y,
                eff_x + element.width,
                eff_y + element.height,
                eff_x + element.width / 2.0,
                eff_y + element.height / 2.0,
            ]
        } else {
            get_element_absolute_coords(element)
        };
    let shift_x = ((x2 - x1) / 2.0 - (eff_x - x1)) as f32;
    let shift_y = ((y2 - y1) / 2.0 - (eff_y - y1)) as f32;

    painter.save();
    painter.translate(cx as f32, cy as f32);
    if eff_angle != 0.0 {
        painter.rotate(eff_angle as f32);
    }
    if element.is_image() {
        if let Some([sx, sy]) = element.scale {
            if (sx - 1.0).abs() > 1e-6 || (sy - 1.0).abs() > 1e-6 {
                painter.scale_by(sx as f32, sy as f32);
            }
        }
    }
    painter.translate(-shift_x, -shift_y);

    if element.is_image() {
        draw_image_element(painter, element, scene, image_cache, dark_mode, alpha);
        painter.restore();
        if arrow_label_clipped {
            painter.pop_clip();
        }
        if frame_clipped {
            painter.pop_clip();
        }
        return;
    }

    if element.is_frame_like() {
        let stroke = Stroke {
            width: (FRAME_STROKE_WIDTH as f32) / frame_zoom,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        let frame_stroke_col = if element.kind == "magicframe" {
            if dark_mode {
                apply_dark_mode_filter(Color::from_rgba8(0x1d, 0x82, 0x64, 255), true)
            } else {
                Color::from_rgba8(0x7a, 0xff, 0xd7, 255)
            }
        } else {
            let base = parse_hex_color(FRAME_STROKE_COLOR)
                .unwrap_or(Color::from_rgba8(0xbb, 0xbb, 0xbb, 255));
            apply_dark_mode_filter(base, dark_mode)
        };
        painter.stroke_round_rect(
            0.0,
            0.0,
            element.width as f32,
            element.height as f32,
            (FRAME_RADIUS as f32) / frame_zoom,
            with_alpha(frame_stroke_col, alpha),
            &stroke,
        );
        painter.restore();
        if arrow_label_clipped {
            painter.pop_clip();
        }
        if frame_clipped {
            painter.pop_clip();
        }
        return;
    }

    let stroke_color = if is_transparent(&element.stroke_color) {
        None
    } else {
        parse_hex_color(&element.stroke_color).map(|c| apply_dark_mode_filter(c, dark_mode))
    };
    let bg_color = if is_transparent(&element.background_color) {
        None
    } else {
        parse_hex_color(&element.background_color).map(|c| apply_dark_mode_filter(c, dark_mode))
    };

    let items = shape_cache.paths_for(element);
    let stroke_width = if element.stroke_style != StrokeStyle::Solid && !element.is_linear() {
        (element.stroke_width + 0.5) as f32
    } else {
        element.stroke_width as f32
    };
    let dash = match element.stroke_style {
        StrokeStyle::Solid => None,
        StrokeStyle::Dashed => StrokeDash::new(vec![8.0, 8.0 + element.stroke_width as f32], 0.0),
        StrokeStyle::Dotted => StrokeDash::new(vec![1.5, 6.0 + element.stroke_width as f32], 0.0),
    };
    let arrowhead_dash = match element.stroke_style {
        StrokeStyle::Dotted => {
            let sw = (element.stroke_width - 1.0) as f32;
            let gap = (6.0 + sw - 1.0).max(1.0);
            StrokeDash::new(vec![1.5, gap], 0.0)
        }
        _ => None,
    };

    let main_stroke = Stroke {
        width: stroke_width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        dash,
        ..Default::default()
    };
    let arrowhead_stroke = Stroke {
        width: stroke_width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        dash: arrowhead_dash,
        ..Default::default()
    };

    for item in items {
        match item.kind {
            CachedOpKind::Stroke => {
                if let Some(sc) = stroke_color {
                    let s = if item.is_arrowhead {
                        &arrowhead_stroke
                    } else {
                        &main_stroke
                    };
                    painter.stroke(&item.path, with_alpha(sc, alpha), s);
                }
            }
            CachedOpKind::Fill(role) => {
                let fill_col = match role {
                    FillColorRole::ElementBackground => bg_color,
                    FillColorRole::ElementStroke => stroke_color,
                    FillColorRole::CanvasBackground => Some(canvas_bg),
                };
                if let Some(fc) = fill_col {
                    painter.fill(&item.path, with_alpha(fc, alpha));
                }
            }
            CachedOpKind::Sketch => {
                if let Some(bc) = bg_color {
                    let sketch = Stroke {
                        width: (element.stroke_width / 2.0).max(0.5) as f32,
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        ..Default::default()
                    };
                    painter.stroke(&item.path, with_alpha(bc, alpha), &sketch);
                }
            }
            CachedOpKind::FreedrawFill => {
                if let Some(sc) = stroke_color {
                    painter.fill(&item.path, with_alpha(sc, alpha));
                }
            }
        }
    }

    painter.restore();
    if arrow_label_clipped {
        painter.pop_clip();
    }
    if frame_clipped {
        painter.pop_clip();
    }
}

fn draw_image_element(
    painter: &mut Painter,
    element: &Element,
    scene: &Scene,
    image_cache: &mut ImageCache,
    dark_mode: bool,
    alpha: f32,
) {
    let w = element.width as f32;
    let h = element.height as f32;
    if w <= 0.0 || h <= 0.0 {
        return;
    }

    let cached = element
        .file_id
        .as_deref()
        .filter(|_| element.status.as_deref() != Some("error"))
        .and_then(|fid| image_cache.get_or_decode(fid, &scene.files));

    if let Some(entry) = cached {
        let mut clipped_round = false;
        if element.roundness.is_some() {
            let r = element.corner_radius(element.width.min(element.height)) as f32;
            if r > 0.0 {
                if let Some(path) = round_rect_path(0.0, 0.0, w, h, r) {
                    clipped_round = painter.push_clip_path(&path);
                }
            }
        }
        let crop = element
            .crop
            .as_ref()
            .map(|c| (c.x as f32, c.y as f32, c.width as f32, c.height as f32));
        painter.draw_pixmap(&entry.pixmap, 0.0, 0.0, w, h, crop, alpha);
        if clipped_round {
            painter.pop_clip();
        }
    } else {
        draw_image_placeholder(painter, w, h, dark_mode, alpha);
    }
}

fn draw_image_placeholder(painter: &mut Painter, w: f32, h: f32, dark_mode: bool, alpha: f32) {
    let bg = if dark_mode {
        Color::from_rgba8(0x2e, 0x2e, 0x2e, 255)
    } else {
        Color::from_rgba8(0xe7, 0xe7, 0xe7, 255)
    };
    painter.fill_rect(0.0, 0.0, w, h, with_alpha(bg, alpha));

    let min_dim = w.min(h);
    let icon_size = min_dim.min((min_dim * 0.4).min(100.0));
    if icon_size < 4.0 {
        return;
    }
    let ix = w / 2.0 - icon_size / 2.0;
    let iy = h / 2.0 - icon_size / 2.0;
    let fg = if dark_mode {
        Color::from_rgba8(0x75, 0x75, 0x75, 255)
    } else {
        Color::from_rgba8(0xa5, 0xa5, 0xa5, 255)
    };
    let stroke = Stroke {
        width: (icon_size * 0.08).max(1.5),
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    painter.stroke_round_rect(
        ix,
        iy,
        icon_size,
        icon_size,
        icon_size * 0.12,
        with_alpha(fg, alpha),
        &stroke,
    );
    let mut pb = PathBuilder::new();
    pb.move_to(ix + icon_size * 0.18, iy + icon_size * 0.78);
    pb.line_to(ix + icon_size * 0.42, iy + icon_size * 0.48);
    pb.line_to(ix + icon_size * 0.60, iy + icon_size * 0.66);
    pb.line_to(ix + icon_size * 0.72, iy + icon_size * 0.54);
    pb.line_to(ix + icon_size * 0.84, iy + icon_size * 0.78);
    if let Some(mountain) = pb.finish() {
        painter.stroke(&mountain, with_alpha(fg, alpha), &stroke);
    }
    painter.fill_circle(
        ix + icon_size * 0.34,
        iy + icon_size * 0.32,
        icon_size * 0.07,
        with_alpha(fg, alpha),
    );
}
