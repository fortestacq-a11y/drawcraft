use excalidraw_core::{
    element_center_point, get_binding_gap, get_element_absolute_coords, get_transform_handles,
    get_transform_handles_from_coords, Bounds, DEFAULT_TRANSFORM_HANDLE_SPACING, Scene,
    SELECTION_COLOR_DARK, SELECTION_COLOR_LIGHT,
};
use excalidraw_math::point_rotate_rads;
use tiny_skia::{Color, PathBuilder, Rect, Stroke};

use crate::color::parse_hex_color;
use crate::painter::Painter;

#[derive(Clone, Debug, Default)]
pub struct InteractiveOverlay {
    pub marquee: Option<Bounds>,
    pub editing_linear_element_id: Option<String>,
    pub highlighted_binding_target_ids: Vec<String>,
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
    let sel_color = parse_hex_color(sel_hex).unwrap_or(Color::from_rgba8(0x69, 0x65, 0xdb, 255));
    let zoom = scene.camera.zoom.max(0.01) as f32;

    painter.save();
    painter.scale_by(zoom, zoom);
    painter.translate(scene.camera.scroll_x as f32, scene.camera.scroll_y as f32);

    // Suggested binding target highlights (exact shape contour + padding gap)
    if !overlay.highlighted_binding_target_ids.is_empty() {
        let bind_color = if scene.dark_mode {
            Color::from_rgba8(0xa5, 0xa2, 0xf5, 220)
        } else {
            Color::from_rgba8(0x69, 0x65, 0xdb, 220)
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

    let selected = scene.selected_elements();
    if selected.is_empty() {
        painter.restore();
        return;
    }

    if selected.len() == 1 {
        let el = selected[0];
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

        if overlay
            .editing_linear_element_id
            .as_deref()
            .is_some_and(|id| id == el.id)
        {
            if let Some(pts) = &el.points {
                let center = element_center_point(el);
                let white = Color::from_rgba8(255, 255, 255, 255);
                let stroke = Stroke {
                    width: 1.5 / zoom,
                    ..Default::default()
                };
                let r = 5.0 / zoom;
                for p in pts {
                    let gp = point_rotate_rads([el.x + p[0], el.y + p[1]], center, el.angle);
                    painter.fill_circle(gp[0] as f32, gp[1] as f32, r, white);
                    painter.stroke_circle(gp[0] as f32, gp[1] as f32, r, sel_color, &stroke);
                }
            }
        }
    } else {
        // Individual dashed outlines for selected elements (matching Excalidraw multi-select)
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
    handles: &excalidraw_core::TransformHandles,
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
        if kind == excalidraw_core::TransformHandleType::Rotation {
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
