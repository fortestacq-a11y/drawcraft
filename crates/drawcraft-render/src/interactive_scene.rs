use std::collections::HashSet;

use drawcraft_core::{
    build_text_outline_ops, element_center_point, get_binding_gap, get_element_absolute_coords,
    get_frame_like_title, get_line_height_in_px, get_transform_handles,
    get_transform_handles_from_coords, truncate_frame_title, Bounds, Scene, SnapDirection,
    SnapLine, TrailPoint, DEFAULT_TRANSFORM_HANDLE_SPACING, FONT_FAMILY_HELVETICA,
    FRAME_NAME_COLOR_DARK, FRAME_NAME_COLOR_LIGHT, FRAME_NAME_FONT_SIZE, FRAME_NAME_LINE_HEIGHT,
    FRAME_NAME_OFFSET_Y, FRAME_RADIUS, FRAME_STROKE_WIDTH, SELECTION_COLOR_DARK,
    SELECTION_COLOR_LIGHT,
};
use drawcraft_math::point_rotate_rads;
use tiny_skia::{Color, PathBuilder, Rect, Stroke};

use crate::color::parse_hex_color;
use crate::painter::Painter;
use crate::static_scene::text_ops_to_path;

#[derive(Clone, Debug, Default)]
pub struct InteractiveOverlay {
    pub marquee: Option<Bounds>,
    pub editing_linear_element_id: Option<String>,
    pub highlighted_binding_target_ids: Vec<String>,
    pub snap_lines: Vec<SnapLine>,
    pub frame_to_highlight_id: Option<String>,
    pub elements_pending_erasure: HashSet<String>,
    pub laser_trails: Vec<Vec<TrailPoint>>,
    pub eraser_trail: Vec<TrailPoint>,
}

pub fn render_interactive_scene(
    painter: &mut Painter,
    scene: &Scene,
    overlay: &InteractiveOverlay,
) {
    let sel_hex = if scene.dark_mode {
        SELECTION_COLOR_DARK
    } else {
        SELECTION_COLOR_LIGHT
    };
    let sel_color = parse_hex_color(sel_hex).unwrap_or(Color::from_rgba8(0x1e, 0x1e, 0x1e, 255));
    let zoom = scene.camera.zoom.max(0.01) as f32;

    painter.save();
    painter.scale_by(zoom, zoom);
    painter.translate(scene.camera.scroll_x as f32, scene.camera.scroll_y as f32);

    // Suggested binding target highlights (exact shape contour + padding gap)
    if !overlay.highlighted_binding_target_ids.is_empty() {
        let bind_color = if scene.dark_mode {
            Color::from_rgba8(0xe9, 0xec, 0xef, 220)
        } else {
            Color::from_rgba8(0x1e, 0x1e, 0x1e, 220)
        };
        for target_id in &overlay.highlighted_binding_target_ids {
            if let Some(el) = scene
                .elements
                .iter()
                .find(|e| !e.is_deleted && &e.id == target_id)
            {
                let gap = get_binding_gap(el) as f32;
                let lw = (el.stroke_width.clamp(1.75, 4.0) as f32) / zoom.max(0.25);
                let stroke = Stroke {
                    width: lw,
                    ..Default::default()
                };
                let [_, _, _, _, cx, cy] = get_element_absolute_coords(el);
                painter.save();
                painter.translate(cx as f32, cy as f32);
                painter.rotate(el.angle as f32);
                painter.translate(-cx as f32, -cy as f32);
                let x = el.x as f32 - gap;
                let y = el.y as f32 - gap;
                let w = el.width as f32 + gap * 2.0;
                let h = el.height as f32 + gap * 2.0;
                match el.kind.as_str() {
                    "ellipse" => {
                        if let Some(r) = Rect::from_xywh(x, y, w.max(1.0), h.max(1.0)) {
                            if let Some(path) = PathBuilder::from_oval(r) {
                                painter.stroke(&path, bind_color, &stroke);
                            }
                        }
                    }
                    "triangle" => {
                        let mut pb = PathBuilder::new();
                        pb.move_to(x + w / 2.0, y);
                        pb.line_to(x + w, y + h);
                        pb.line_to(x, y + h);
                        pb.close();
                        if let Some(path) = pb.finish() {
                            painter.stroke(&path, bind_color, &stroke);
                        }
                    }
                    "diamond" => {
                        let mut pb = PathBuilder::new();
                        pb.move_to(x + w / 2.0, y);
                        pb.line_to(x + w, y + h / 2.0);
                        pb.line_to(x + w / 2.0, y + h);
                        pb.line_to(x, y + h / 2.0);
                        pb.close();
                        if let Some(path) = pb.finish() {
                            painter.stroke(&path, bind_color, &stroke);
                        }
                    }
                    _ => {
                        let r = el.corner_radius(el.width.min(el.height)) as f32;
                        painter.stroke_round_rect(x, y, w, h, r, bind_color, &stroke);
                    }
                }
                painter.restore();
            }
        }
    }

    // Marquee selection box
    if let Some(m) = overlay.marquee {
        let rx = m[0].min(m[2]) as f32;
        let ry = m[1].min(m[3]) as f32;
        let rw = (m[2] - m[0]).abs() as f32;
        let rh = (m[3] - m[1]).abs() as f32;
        painter.fill_rect(rx, ry, rw, rh, Color::from_rgba8(0, 0, 200, 12));
        painter.stroke_rect_dashed(rx, ry, rw, rh, sel_color, 1.0 / zoom, None);
    }

    // Object alignment & gap snap guide lines (drawn even when creating elements with no selection)
    if !overlay.snap_lines.is_empty() {
        render_snap_lines(
            painter,
            &overlay.snap_lines,
            scene.dark_mode,
            zoom,
            scene.camera.scroll_x as f32,
            scene.camera.scroll_y as f32,
        );
    }

    // Frame drop target highlight
    if let Some(fid) = &overlay.frame_to_highlight_id {
        if let Some(frame) = scene
            .elements
            .iter()
            .find(|e| !e.is_deleted && &e.id == fid)
        {
            let hl_color = crate::color::apply_dark_mode_filter(
                Color::from_rgba8(0, 118, 255, 255),
                scene.dark_mode,
            );
            let stroke = Stroke {
                width: (FRAME_STROKE_WIDTH as f32) / zoom,
                ..Default::default()
            };
            painter.stroke_round_rect(
                frame.x as f32,
                frame.y as f32,
                frame.width as f32,
                frame.height as f32,
                (FRAME_RADIUS as f32) / zoom,
                hl_color,
                &stroke,
            );
        }
    }

    // Frame title labels rendered crisp above frames at 14px screen scale
    render_frame_names(painter, scene, zoom);

    // Ephemeral laser pointer trails & eraser trail
    if !overlay.eraser_trail.is_empty() {
        let col = if scene.dark_mode {
            Color::from_rgba8(255, 255, 255, 51)
        } else {
            Color::from_rgba8(0, 0, 0, 51)
        };
        draw_trail_polygon(painter, &overlay.eraser_trail, col);
    }
    for trail in &overlay.laser_trails {
        if !trail.is_empty() {
            draw_trail_polygon(painter, trail, Color::from_rgba8(255, 0, 0, 235));
        }
    }

    let selected = scene.selected_elements();
    if selected.is_empty() {
        painter.restore();
        return;
    }

    if selected.len() == 1 {
        let el = selected[0];
        if el.is_linear() {
            if let Some(pts) = &el.points {
                if !pts.is_empty() {
                    let center = element_center_point(el);
                    let white = Color::from_rgba8(255, 255, 255, 255);
                    let stroke = Stroke {
                        width: 1.5 / zoom,
                        ..Default::default()
                    };
                    let end_r = 5.0 / zoom;
                    let draw_endpoint = |painter: &mut Painter, pt: [f64; 2]| {
                        let gp = point_rotate_rads([el.x + pt[0], el.y + pt[1]], center, el.angle);
                        painter.fill_circle(gp[0] as f32, gp[1] as f32, end_r, white);
                        painter.stroke_circle(
                            gp[0] as f32,
                            gp[1] as f32,
                            end_r,
                            sel_color,
                            &stroke,
                        );
                    };
                    draw_endpoint(painter, pts[0]);
                    if pts.len() >= 2 {
                        draw_endpoint(painter, pts[pts.len() - 1]);
                    }

                    let is_curved = el.roundness.is_some() && !el.is_elbow_arrow();
                    if is_curved && pts.len() >= 2 {
                        let mid_local = if pts.len() == 2 {
                            [
                                (pts[0][0] + pts[1][0]) * 0.5,
                                (pts[0][1] + pts[1][1]) * 0.5,
                            ]
                        } else {
                            pts[pts.len() / 2]
                        };
                        let gp = point_rotate_rads(
                            [el.x + mid_local[0], el.y + mid_local[1]],
                            center,
                            el.angle,
                        );
                        let mid_r = 5.5 / zoom;
                        painter.fill_circle(gp[0] as f32, gp[1] as f32, mid_r, white);
                        painter.stroke_circle(
                            gp[0] as f32,
                            gp[1] as f32,
                            mid_r,
                            sel_color,
                            &stroke,
                        );
                        painter.fill_circle(gp[0] as f32, gp[1] as f32, 2.2 / zoom, sel_color);
                    }

                    if overlay
                        .editing_linear_element_id
                        .as_deref()
                        .is_some_and(|id| id == el.id)
                    {
                        for p in pts.iter().skip(1).take(pts.len().saturating_sub(2)) {
                            let gp =
                                point_rotate_rads([el.x + p[0], el.y + p[1]], center, el.angle);
                            painter.fill_circle(gp[0] as f32, gp[1] as f32, end_r, white);
                            painter.stroke_circle(
                                gp[0] as f32,
                                gp[1] as f32,
                                end_r,
                                sel_color,
                                &stroke,
                            );
                        }
                    }
                }
            }
        } else {
            let [x1, y1, x2, y2, cx, cy] = get_element_absolute_coords(el);
            let pad = (DEFAULT_TRANSFORM_HANDLE_SPACING * 2.0) as f32 / zoom;
            painter.save();
            painter.translate(cx as f32, cy as f32);
            painter.rotate(el.angle as f32);
            painter.translate(-cx as f32, -cy as f32);
            painter.stroke_rect_dashed(
                x1 as f32 - pad,
                y1 as f32 - pad,
                (x2 - x1) as f32 + pad * 2.0,
                (y2 - y1) as f32 + pad * 2.0,
                sel_color,
                1.0 / zoom,
                None,
            );
            painter.restore();

            let handles = get_transform_handles(el, scene.camera.zoom);
            draw_handles(painter, &handles, sel_color, zoom);
        }
    } else {
        // Individual dashed outlines for selected elements (matching DrawCraft multi-select)
        let pad = (DEFAULT_TRANSFORM_HANDLE_SPACING * 2.0) as f32 / zoom;
        let dash = [4.0 / zoom, 4.0 / zoom];
        for el in &selected {
            let [x1, y1, x2, y2, cx, cy] = get_element_absolute_coords(el);
            painter.save();
            painter.translate(cx as f32, cy as f32);
            painter.rotate(el.angle as f32);
            painter.translate(-cx as f32, -cy as f32);
            painter.stroke_rect_dashed(
                x1 as f32 - pad,
                y1 as f32 - pad,
                (x2 - x1) as f32 + pad * 2.0,
                (y2 - y1) as f32 + pad * 2.0,
                sel_color,
                1.0 / zoom,
                Some(&dash),
            );
            painter.restore();
        }

        if let Some(cb) = scene.selection_bounds() {
            let coords = [
                cb[0],
                cb[1],
                cb[2],
                cb[3],
                (cb[0] + cb[2]) / 2.0,
                (cb[1] + cb[3]) / 2.0,
            ];
            painter.stroke_rect_dashed(
                cb[0] as f32 - pad,
                cb[1] as f32 - pad,
                (cb[2] - cb[0]) as f32 + pad * 2.0,
                (cb[3] - cb[1]) as f32 + pad * 2.0,
                sel_color,
                1.0 / zoom,
                None,
            );
            let handles = get_transform_handles_from_coords(
                coords,
                0.0,
                scene.camera.zoom,
                false,
                true,
                DEFAULT_TRANSFORM_HANDLE_SPACING,
                DEFAULT_TRANSFORM_HANDLE_SPACING,
            );
            draw_handles(painter, &handles, sel_color, zoom);
        }
    }

    painter.restore();
}

fn draw_handles(
    painter: &mut Painter,
    handles: &drawcraft_core::TransformHandles,
    sel_color: Color,
    zoom: f32,
) {
    let white = Color::from_rgba8(255, 255, 255, 255);
    let stroke = Stroke {
        width: 1.0 / zoom,
        ..Default::default()
    };
    for (kind, h) in handles.iter() {
        let [hx, hy, hw, hh] = [h[0] as f32, h[1] as f32, h[2] as f32, h[3] as f32];
        if kind == drawcraft_core::TransformHandleType::Rotation {
            let cx = hx + hw / 2.0;
            let cy = hy + hh / 2.0;
            painter.fill_circle(cx, cy, hw / 2.0, white);
            painter.stroke_circle(cx, cy, hw / 2.0, sel_color, &stroke);
        } else {
            painter.fill_round_rect(hx, hy, hw, hh, 2.0 / zoom, white);
            painter.stroke_round_rect(hx, hy, hw, hh, 2.0 / zoom, sel_color, &stroke);
        }
    }
}

/// Renders object/grid snap alignment guides.
fn render_snap_lines(
    painter: &mut Painter,
    snap_lines: &[SnapLine],
    dark_mode: bool,
    zoom: f32,
    scroll_x: f32,
    scroll_y: f32,
) {
    let color = if dark_mode {
        Color::from_rgba8(0xff, 0x90, 0x90, 255)
    } else {
        Color::from_rgba8(0xff, 0x6b, 0x6b, 255)
    };
    let stroke = Stroke {
        width: 1.0 / zoom,
        ..Default::default()
    };
    let align = |v: f32, scroll: f32| -> f32 {
        (((v + scroll) * zoom - 0.5).round() + 0.5) / zoom - scroll
    };
    let cross_size = 2.0 / zoom;
    let draw_cross = |painter: &mut Painter, x: f32, y: f32| {
        painter.stroke_line(
            x - cross_size,
            y - cross_size,
            x + cross_size,
            y + cross_size,
            color,
            &stroke,
        );
        painter.stroke_line(
            x + cross_size,
            y - cross_size,
            x - cross_size,
            y + cross_size,
            color,
            &stroke,
        );
    };

    for line in snap_lines {
        match line {
            SnapLine::Points { points } => {
                if points.len() >= 2 {
                    let first = points[0];
                    let last = points[points.len() - 1];
                    let (mut x1, mut y1) = (first[0] as f32, first[1] as f32);
                    let (mut x2, mut y2) = (last[0] as f32, last[1] as f32);
                    if (x1 - x2).abs() < 1e-3 {
                        x1 = align(x1, scroll_x);
                        x2 = x1;
                    }
                    if (y1 - y2).abs() < 1e-3 {
                        y1 = align(y1, scroll_y);
                        y2 = y1;
                    }
                    painter.stroke_line(x1, y1, x2, y2, color, &stroke);
                }
                for p in points {
                    draw_cross(painter, p[0] as f32, p[1] as f32);
                }
            }
            SnapLine::Pointer { points, direction } => {
                draw_cross(painter, points[0][0] as f32, points[0][1] as f32);
                let (mut x1, mut y1) = (points[0][0] as f32, points[0][1] as f32);
                let (mut x2, mut y2) = (points[1][0] as f32, points[1][1] as f32);
                if *direction == SnapDirection::Vertical {
                    x1 = align(x1, scroll_x);
                    x2 = x1;
                } else {
                    y1 = align(y1, scroll_y);
                    y2 = y1;
                }
                painter.stroke_line(x1, y1, x2, y2, color, &stroke);
            }
            SnapLine::Gap { direction, points } => {
                let fx = points[0][0] as f32;
                let fy = points[0][1] as f32;
                let tx = points[1][0] as f32;
                let ty = points[1][1] as f32;
                let full = 8.0 / zoom;
                let half = full / 2.0;
                let quarter = full / 4.0;
                match direction {
                    SnapDirection::Horizontal => {
                        let y = align(fy, scroll_y);
                        let mx = (fx + tx) / 2.0;
                        painter.stroke_line(
                            align(fx, scroll_x),
                            y - full,
                            align(fx, scroll_x),
                            y + full,
                            color,
                            &stroke,
                        );
                        painter.stroke_line(
                            mx - quarter,
                            y - half,
                            mx - quarter,
                            y + half,
                            color,
                            &stroke,
                        );
                        painter.stroke_line(
                            mx + quarter,
                            y - half,
                            mx + quarter,
                            y + half,
                            color,
                            &stroke,
                        );
                        painter.stroke_line(
                            align(tx, scroll_x),
                            y - full,
                            align(tx, scroll_x),
                            y + full,
                            color,
                            &stroke,
                        );
                        painter.stroke_line(fx, y, tx, y, color, &stroke);
                    }
                    SnapDirection::Vertical => {
                        let x = align(fx, scroll_x);
                        let my = (fy + ty) / 2.0;
                        painter.stroke_line(
                            x - full,
                            align(fy, scroll_y),
                            x + full,
                            align(fy, scroll_y),
                            color,
                            &stroke,
                        );
                        painter.stroke_line(
                            x - half,
                            my - quarter,
                            x + half,
                            my - quarter,
                            color,
                            &stroke,
                        );
                        painter.stroke_line(
                            x - half,
                            my + quarter,
                            x + half,
                            my + quarter,
                            color,
                            &stroke,
                        );
                        painter.stroke_line(
                            x - full,
                            align(ty, scroll_y),
                            x + full,
                            align(ty, scroll_y),
                            color,
                            &stroke,
                        );
                        painter.stroke_line(x, fy, x, ty, color, &stroke);
                    }
                }
            }
        }
    }
}

fn draw_trail_polygon(painter: &mut Painter, pts: &[TrailPoint], color: Color) {
    if pts.len() < 3 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(pts[0][0] as f32, pts[0][1] as f32);
    for p in &pts[1..] {
        pb.line_to(p[0] as f32, p[1] as f32);
    }
    pb.close();
    if let Some(path) = pb.finish() {
        painter.fill(&path, color);
    }
}

fn render_frame_names(painter: &mut Painter, scene: &Scene, zoom: f32) {
    let color = if scene.dark_mode {
        parse_hex_color(FRAME_NAME_COLOR_DARK).unwrap_or(Color::from_rgba8(0x7a, 0x7a, 0x7a, 255))
    } else {
        parse_hex_color(FRAME_NAME_COLOR_LIGHT).unwrap_or(Color::from_rgba8(0x99, 0x99, 0x99, 255))
    };
    let z = zoom as f64;
    let fs = FRAME_NAME_FONT_SIZE / z;
    let lh_px = get_line_height_in_px(FRAME_NAME_FONT_SIZE, FRAME_NAME_LINE_HEIGHT) / z;
    let off_y = FRAME_NAME_OFFSET_Y / z;

    for el in &scene.elements {
        if el.is_deleted || !el.is_frame_like() {
            continue;
        }
        let max_w_px = (el.width * z).max(0.0);
        let truncated = truncate_frame_title(get_frame_like_title(el), max_w_px);
        if truncated.is_empty() {
            continue;
        }
        let ops = build_text_outline_ops(
            &truncated,
            FONT_FAMILY_HELVETICA,
            fs,
            FRAME_NAME_LINE_HEIGHT,
            el.width.max(1.0),
            "left",
        );
        if let Some(path) = text_ops_to_path(&ops) {
            painter.save();
            painter.translate(el.x as f32, (el.y - off_y - lh_px) as f32);
            painter.fill(&path, color);
            painter.restore();
        }
    }
}
