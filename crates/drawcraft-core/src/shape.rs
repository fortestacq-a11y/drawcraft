use std::f64::consts::PI;

use drawcraft_math::{clamp, degrees_to_radians, point_distance, point_rotate_rads};
use drawcraft_rough::{
    get_stroke, points_on_bezier_curves, simplify, Drawable, EasingFn, FreehandInputPoint, Op,
    OpSet, OpSetKind, RoughGenerator, RoughOptions, StrokeOptions,
};

use crate::bounds::{get_diamond_points, get_triangle_points};
use crate::constants::ROUGHNESS_CARTOONIST;
use crate::element::{is_transparent, Element, StrokeStyle};

pub const ELBOW_ARROW_CORNER_RADIUS: f64 = 16.0;
pub const LINE_CONFIRM_THRESHOLD: f64 = 8.0;
pub const DEFAULT_STROKE_STREAMLINE: f64 = 0.5;

const VARIABLE_WIDTH_SIZE_FACTOR: f64 = 4.25;
const VARIABLE_WIDTH_THINNING: f64 = 0.6;
const VARIABLE_WIDTH_SMOOTHING: f64 = 0.5;

const CARDINALITY_MARKER_SIZE: f64 = 20.0;
const CROWFOOT_ARROWHEAD_SIZE: f64 = 15.0;
const CARDINALITY_ONE_OR_MANY_BAR_OFFSET: f64 = -0.25;
const CARDINALITY_INNER_BAR_OFFSET: f64 = -0.5;
const CARDINALITY_ZERO_CIRCLE_OFFSET: f64 = 1.5;
const CARDINALITY_ZERO_CIRCLE_SCALE: f64 = 0.8;

const ARROW_ARROWHEAD_ANGLE: f64 = 20.0;
const ARROW_ARROWHEAD_WIDEST_ANGLE: f64 = 30.0;
const ARROW_ARROWHEAD_WIDEST_SIZE: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillColorRole {
    ElementBackground,
    ElementStroke,
    CanvasBackground,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LinearSegment {
    Line {
        p1: [f64; 2],
        p2: [f64; 2],
    },
    Cubic {
        p1: [f64; 2],
        c1: [f64; 2],
        c2: [f64; 2],
        p2: [f64; 2],
    },
}

fn clamp_catmull_tangent(tangent: [f64; 2], chord: [f64; 2], seg_len: f64) -> [f64; 2] {
    if seg_len < 1e-6 {
        return [0.0, 0.0];
    }
    let ux = chord[0] / seg_len;
    let uy = chord[1] / seg_len;
    let dot = tangent[0] * ux + tangent[1] * uy;
    let mut tx = tangent[0];
    let mut ty = tangent[1];
    if dot < 0.0 {
        tx -= dot * ux;
        ty -= dot * uy;
    }
    let t_len = tx.hypot(ty);
    let max_arm = seg_len * 0.4;
    if t_len > max_arm && t_len > 1e-9 {
        let s = max_arm / t_len;
        tx *= s;
        ty *= s;
    }
    [tx, ty]
}

/// Computes exact segments for any non-elbow linear element (`line` / `arrow`).
/// Single source of truth for rendering, hit-testing, bounds, export, and handle placement.
pub fn linear_element_segments(element: &Element) -> Vec<LinearSegment> {
    let points = match element.points.as_deref() {
        Some(p) if p.len() >= 2 => p,
        _ => return Vec::new(),
    };
    let curved = element.roundness.is_some() && !element.is_elbow_arrow() && points.len() >= 3;
    let mut segments = Vec::with_capacity(points.len() - 1);
    for i in 0..points.len() - 1 {
        let p1 = points[i];
        let p2 = points[i + 1];
        if !curved {
            segments.push(LinearSegment::Line { p1, p2 });
            continue;
        }
        let p0 = if i == 0 { p1 } else { points[i - 1] };
        let p3 = if i + 2 >= points.len() {
            p2
        } else {
            points[i + 2]
        };
        let chord = [p2[0] - p1[0], p2[1] - p1[1]];
        let seg_len = chord[0].hypot(chord[1]);
        if seg_len < 1e-6 {
            segments.push(LinearSegment::Line { p1, p2 });
            continue;
        }
        let raw_t1 = [(p2[0] - p0[0]) / 6.0, (p2[1] - p0[1]) / 6.0];
        let raw_t2 = [(p3[0] - p1[0]) / 6.0, (p3[1] - p1[1]) / 6.0];
        let t1 = clamp_catmull_tangent(raw_t1, chord, seg_len);
        let t2 = clamp_catmull_tangent(raw_t2, chord, seg_len);
        segments.push(LinearSegment::Cubic {
            p1,
            c1: [p1[0] + t1[0], p1[1] + t1[1]],
            c2: [p2[0] - t2[0], p2[1] - t2[1]],
            p2,
        });
    }
    segments
}

/// Evaluates `seg` at parameter `t` in `[0, 1]`.
pub fn linear_segment_point_at(seg: &LinearSegment, t: f64) -> [f64; 2] {
    match *seg {
        LinearSegment::Line { p1, p2 } => {
            [p1[0] + (p2[0] - p1[0]) * t, p1[1] + (p2[1] - p1[1]) * t]
        }
        LinearSegment::Cubic { p1, c1, c2, p2 } => {
            let u = 1.0 - t;
            let w0 = u * u * u;
            let w1 = 3.0 * u * u * t;
            let w2 = 3.0 * u * t * t;
            let w3 = t * t * t;
            [
                w0 * p1[0] + w1 * c1[0] + w2 * c2[0] + w3 * p2[0],
                w0 * p1[1] + w1 * c1[1] + w2 * c2[1] + w3 * p2[1],
            ]
        }
    }
}

/// Evaluates `seg` at `t = 0.5` (always sits directly on the rendered polyline or spline).
pub fn linear_segment_midpoint(seg: &LinearSegment) -> [f64; 2] {
    linear_segment_point_at(seg, 0.5)
}

/// Finds the closest segment index, closest point in local coords, and distance to `local_pt`.
pub fn nearest_point_on_linear_segments(
    element: &Element,
    local_pt: [f64; 2],
) -> Option<(usize, [f64; 2], f64)> {
    let segs = linear_element_segments(element);
    let mut best: Option<(usize, [f64; 2], f64)> = None;
    for (idx, seg) in segs.iter().enumerate() {
        let candidate = match *seg {
            LinearSegment::Line { p1, p2 } => {
                let dx = p2[0] - p1[0];
                let dy = p2[1] - p1[1];
                let len_sq = dx * dx + dy * dy;
                let t = if len_sq > 1e-12 {
                    (((local_pt[0] - p1[0]) * dx + (local_pt[1] - p1[1]) * dy) / len_sq)
                        .clamp(0.0, 1.0)
                } else {
                    0.0
                };
                [p1[0] + dx * t, p1[1] + dy * t]
            }
            LinearSegment::Cubic { .. } => {
                const SAMPLES: usize = 32;
                let mut best_t = 0.0;
                let mut best_d2 = f64::INFINITY;
                for s in 0..=SAMPLES {
                    let t = s as f64 / SAMPLES as f64;
                    let p = linear_segment_point_at(seg, t);
                    let d2 = (p[0] - local_pt[0]).powi(2) + (p[1] - local_pt[1]).powi(2);
                    if d2 < best_d2 {
                        best_d2 = d2;
                        best_t = t;
                    }
                }
                let mut lo = (best_t - 1.0 / SAMPLES as f64).max(0.0);
                let mut hi = (best_t + 1.0 / SAMPLES as f64).min(1.0);
                for _ in 0..8 {
                    let m1 = lo + (hi - lo) / 3.0;
                    let m2 = hi - (hi - lo) / 3.0;
                    let p1 = linear_segment_point_at(seg, m1);
                    let p2 = linear_segment_point_at(seg, m2);
                    let d1 = (p1[0] - local_pt[0]).powi(2) + (p1[1] - local_pt[1]).powi(2);
                    let d2 = (p2[0] - local_pt[0]).powi(2) + (p2[1] - local_pt[1]).powi(2);
                    if d1 < d2 {
                        hi = m2;
                    } else {
                        lo = m1;
                    }
                }
                linear_segment_point_at(seg, (lo + hi) * 0.5)
            }
        };
        let d = (candidate[0] - local_pt[0]).hypot(candidate[1] - local_pt[1]);
        if best.is_none_or(|(_, _, bd)| d < bd) {
            best = Some((idx, candidate, d));
        }
    }
    best
}

#[derive(Clone, Debug, PartialEq)]
pub enum FreehandOp {
    Move(f64, f64),
    QuadTo(f64, f64, f64, f64),
    LineTo(f64, f64),
    Close,
}

#[derive(Clone, Debug)]
pub enum GeneratedShapeItem {
    Rough {
        drawable: Drawable,
        fill_role: FillColorRole,
        is_arrowhead: bool,
    },
    FreedrawStroke {
        ops: Vec<FreehandOp>,
    },
}

/// Port of `isPathALoop` from `packages/element/src/utils.ts` (at zoom = 1).
pub fn is_path_a_loop(points: &[[f64; 2]]) -> bool {
    if points.len() >= 3 {
        let first = points[0];
        let last = points[points.len() - 1];
        return point_distance(first, last) <= LINE_CONFIRM_THRESHOLD;
    }
    false
}

/// Port of `adjustRoughness` from `packages/element/src/shape.ts`.
pub fn adjust_roughness(element: &Element) -> f64 {
    let roughness = element.roughness as f64;
    let max_size = element.width.max(element.height);
    let min_size = element.width.min(element.height);

    if (min_size >= 20.0 && max_size >= 50.0)
        || (min_size >= 15.0 && element.roundness.is_some() && element.can_change_roundness())
        || (element.is_linear() && max_size >= 50.0)
    {
        return roughness;
    }

    (roughness / if max_size < 10.0 { 3.0 } else { 2.0 }).min(2.5)
}

/// Port of `generateRoughOptions` from `packages/element/src/shape.ts`.
pub fn generate_rough_options(element: &Element, continuous_path: bool) -> RoughOptions {
    let is_solid = element.stroke_style == StrokeStyle::Solid;
    let mut options = RoughOptions {
        seed: element.seed,
        disable_multi_stroke: !is_solid,
        stroke_width: if !is_solid {
            element.stroke_width + 0.5
        } else {
            element.stroke_width
        },
        fill_weight: element.stroke_width / 2.0,
        hachure_gap: element.stroke_width * 4.0,
        roughness: adjust_roughness(element),
        has_stroke: !is_transparent(&element.stroke_color),
        preserve_vertices: continuous_path || element.roughness < ROUGHNESS_CARTOONIST,
        ..Default::default()
    };

    match element.kind.as_str() {
        "rectangle" | "iframe" | "embeddable" | "triangle" | "diamond" | "ellipse" => {
            options.fill_style = element.fill_style.as_rough_fill();
            options.has_fill = !is_transparent(&element.background_color);
            if element.kind == "ellipse" {
                options.curve_fitting = 1.0;
            }
        }
        "line" | "freedraw" if element.points.as_deref().is_some_and(is_path_a_loop) => {
            options.fill_style = element.fill_style.as_rough_fill();
            options.has_fill = !is_transparent(&element.background_color);
        }
        _ => {}
    }

    options
}

pub fn get_curve_path_ops(shape: &Drawable) -> &[Op] {
    for set in &shape.sets {
        if set.kind == OpSetKind::Path {
            return &set.ops;
        }
    }
    shape.sets.first().map(|s| s.ops.as_slice()).unwrap_or(&[])
}

fn heading_for_point_is_horizontal(a: [f64; 2], b: [f64; 2]) -> bool {
    let dx = (b[0] - a[0]).abs();
    let dy = (b[1] - a[1]).abs();
    dx > dy
}

/// Port of `generateElbowArrowShape` from `packages/element/src/shape.ts`.
pub fn generate_elbow_arrow_shape(route_points: &[[f64; 2]], radius: f64) -> String {
    if route_points.is_empty() {
        return String::new();
    }
    if route_points.len() == 1 {
        return format!("M {} {}", route_points[0][0], route_points[0][1]);
    }
    let is_jog = |i: usize| -> bool {
        if i < 2 || i + 1 >= route_points.len() {
            return false;
        }
        let a = route_points[i - 2];
        let b = route_points[i - 1];
        let c = route_points[i];
        let d = route_points[i + 1];
        point_distance(b, c) < 1.0
            && point_distance(a, b) >= 1.0
            && point_distance(c, d) >= 1.0
            && (b[0] - a[0]) * (d[0] - c[0]) + (b[1] - a[1]) * (d[1] - c[1]) > 0.0
    };

    let points: Vec<[f64; 2]> = route_points
        .iter()
        .enumerate()
        .filter(|&(i, _)| !is_jog(i) && !is_jog(i + 1))
        .map(|(_, &p)| p)
        .collect();
    if points.is_empty() {
        return String::new();
    }

    let mut subpoints: Vec<[f64; 2]> = Vec::new();
    for i in 1..points.len().saturating_sub(1) {
        let prev = points[i - 1];
        let next = points[i + 1];
        let point = points[i];
        let prev_is_h = heading_for_point_is_horizontal(point, prev);
        let next_is_h = heading_for_point_is_horizontal(next, point);
        let corner = radius
            .min(point_distance(point, next) / 2.0)
            .min(point_distance(point, prev) / 2.0);

        if prev_is_h {
            if prev[0] < point[0] {
                subpoints.push([point[0] - corner, point[1]]);
            } else {
                subpoints.push([point[0] + corner, point[1]]);
            }
        } else if prev[1] < point[1] {
            subpoints.push([point[0], point[1] - corner]);
        } else {
            subpoints.push([point[0], point[1] + corner]);
        }

        subpoints.push(point);

        if next_is_h {
            if next[0] < point[0] {
                subpoints.push([point[0] - corner, point[1]]);
            } else {
                subpoints.push([point[0] + corner, point[1]]);
            }
        } else if next[1] < point[1] {
            subpoints.push([point[0], point[1] - corner]);
        } else {
            subpoints.push([point[0], point[1] + corner]);
        }
    }

    let mut d = vec![format!("M {} {}", points[0][0], points[0][1])];
    for chunk in subpoints.as_chunks::<3>().0 {
        d.push(format!("L {} {}", chunk[0][0], chunk[0][1]));
        d.push(format!(
            "Q {} {}, {} {}",
            chunk[1][0], chunk[1][1], chunk[2][0], chunk[2][1]
        ));
    }
    let last = points[points.len() - 1];
    d.push(format!("L {} {}", last[0], last[1]));
    d.join(" ")
}

/// Normalizes legacy arrowhead names (`dot`, `crowfoot_*`) to canonical names.
pub fn normalize_arrowhead(arrowhead: &str) -> &str {
    match arrowhead {
        "dot" => "circle",
        "crowfoot_one" => "cardinality_one",
        "crowfoot_many" => "cardinality_many",
        "crowfoot_one_or_many" => "cardinality_one_or_many",
        other => other,
    }
}

pub fn get_arrowhead_size(arrowhead: &str) -> f64 {
    match normalize_arrowhead(arrowhead) {
        "arrow" => 25.0,
        "diamond" | "diamond_outline" => 12.0,
        "cardinality_many" | "cardinality_one_or_many" | "cardinality_zero_or_many" => {
            CROWFOOT_ARROWHEAD_SIZE
        }
        "cardinality_one" | "cardinality_exactly_one" | "cardinality_zero_or_one" => {
            CARDINALITY_MARKER_SIZE
        }
        _ => 15.0,
    }
}

pub fn get_arrowhead_angle(arrowhead: &str, size: Option<f64>) -> f64 {
    let arrowhead = normalize_arrowhead(arrowhead);
    let size = size.unwrap_or_else(|| get_arrowhead_size(arrowhead));
    match arrowhead {
        "bar" => 90.0,
        "arrow" => {
            let full_size = get_arrowhead_size(arrowhead);
            let shrinkage = clamp(
                (full_size - size) / (full_size - ARROW_ARROWHEAD_WIDEST_SIZE),
                0.0,
                1.0,
            );
            ARROW_ARROWHEAD_ANGLE
                + (ARROW_ARROWHEAD_WIDEST_ANGLE - ARROW_ARROWHEAD_ANGLE) * shrinkage
        }
        _ => 25.0,
    }
}

fn is_cardinality_arrowhead(arrowhead: &str) -> bool {
    arrowhead.starts_with("cardinality_")
}

struct ArrowheadCorner {
    length: f64,
    prev_length: f64,
    turn: f64,
}

fn get_arrowhead_corner(element: &Element, position: &str) -> Option<ArrowheadCorner> {
    let points = element.points.as_deref()?;
    if points.len() < 3 {
        return None;
    }
    let (tip, corner, prev) = if position == "end" {
        (
            points[points.len() - 1],
            points[points.len() - 2],
            points[points.len() - 3],
        )
    } else {
        (points[0], points[1], points[2])
    };
    let mut length = point_distance(tip, corner);
    let mut prev_length = point_distance(corner, prev);
    if length == 0.0 || prev_length == 0.0 {
        return None;
    }
    if element.is_elbow_arrow() {
        let rounding = ELBOW_ARROW_CORNER_RADIUS
            .min(length / 2.0)
            .min(prev_length / 2.0)
            / 2.0;
        length -= rounding;
        prev_length -= rounding;
    }
    let vx1 = corner[0] - tip[0];
    let vy1 = corner[1] - tip[1];
    let vx2 = prev[0] - corner[0];
    let vy2 = prev[1] - corner[1];
    let dot = clamp((vx1 * vx2 + vy1 * vy2) / (length * prev_length), -1.0, 1.0);
    Some(ArrowheadCorner {
        length,
        prev_length,
        turn: dot.acos(),
    })
}

fn get_sides_clear_size(corner: &ArrowheadCorner, side_angle_deg: f64, clearance: f64) -> f64 {
    let angle = degrees_to_radians(side_angle_deg);
    if corner.turn <= angle {
        return f64::INFINITY;
    }
    (corner.length * corner.turn.sin() - clearance) / (corner.turn - angle).sin()
}

fn get_cardinality_marker_scale(marker: &str, corner: &ArrowheadCorner, stroke_width: f64) -> f64 {
    let bar = |offset: f64| -> f64 {
        let angle = degrees_to_radians(get_arrowhead_angle("cardinality_one", None));
        corner.length
            / (get_arrowhead_size("cardinality_one")
                * (offset + angle.cos() + angle.sin() * (corner.turn / 2.0).tan()))
    };
    let crows_foot = || corner.length / get_arrowhead_size("cardinality_many");
    let circle = || {
        (corner.length
            - ((stroke_width - 2.0) * CARDINALITY_ZERO_CIRCLE_SCALE) / 2.0
            - stroke_width)
            / (get_arrowhead_size("circle_outline")
                * (CARDINALITY_ZERO_CIRCLE_OFFSET + CARDINALITY_ZERO_CIRCLE_SCALE / 2.0))
    };

    match marker {
        "cardinality_one" => 1.0f64.min(bar(0.0)),
        "cardinality_many" => 1.0f64.min(crows_foot()),
        "cardinality_one_or_many" => 1.0f64
            .min(crows_foot())
            .min(bar(CARDINALITY_ONE_OR_MANY_BAR_OFFSET)),
        "cardinality_exactly_one" => 1.0f64.min(bar(CARDINALITY_INNER_BAR_OFFSET)).min(bar(0.0)),
        "cardinality_zero_or_one" => 1.0f64.min(circle()).min(bar(CARDINALITY_INNER_BAR_OFFSET)),
        "cardinality_zero_or_many" => 1.0f64.min(crows_foot()).min(circle()),
        _ => 1.0,
    }
}

fn get_arrowhead_size_beyond_last_segment(
    element: &Element,
    position: &str,
    arrowhead: &str,
) -> f64 {
    let Some(corner) = get_arrowhead_corner(element, position) else {
        return 0.0;
    };
    let max_size = (corner.length + corner.prev_length) / 2.0;
    let is_curved = element.roundness.is_some() && !element.is_elbow_arrow();
    let marker = if position == "start" {
        element.start_arrowhead.as_deref()
    } else {
        element.end_arrowhead.as_deref()
    };

    if let Some(m) = marker {
        if is_cardinality_arrowhead(m) {
            return if is_curved {
                0.0
            } else {
                get_arrowhead_size(arrowhead)
                    * get_cardinality_marker_scale(m, &corner, element.stroke_width)
            };
        }
    }

    if arrowhead == "circle" || arrowhead == "circle_outline" {
        return max_size;
    }
    if is_curved {
        return 0.0;
    }

    match arrowhead {
        "bar" => max_size.min(corner.length / (corner.turn / 2.0).tan()),
        "diamond" | "diamond_outline" => corner.length / 2.0,
        "triangle" | "triangle_outline" => max_size.min(get_sides_clear_size(
            &corner,
            get_arrowhead_angle(arrowhead, None),
            0.0,
        )),
        "arrow" => {
            let legible_size = get_arrowhead_size(arrowhead) / 2.0;
            legible_size
                .min(max_size)
                .min(get_sides_clear_size(
                    &corner,
                    get_arrowhead_angle(arrowhead, Some(legible_size)),
                    element.stroke_width,
                ))
                .min(get_sides_clear_size(
                    &corner,
                    get_arrowhead_angle(arrowhead, Some(0.0)),
                    element.stroke_width,
                ))
        }
        _ => 0.0,
    }
}

pub enum ArrowheadPoints {
    Circle([f64; 3]),
    TriangleOrArrow([f64; 6]),
    Diamond([f64; 8]),
}

/// Port of `getArrowheadPoints` from `packages/element/src/bounds.ts`.
pub fn get_arrowhead_points(
    element: &Element,
    shape: &[Drawable],
    position: &str,
    arrowhead: &str,
    offset_multiplier: f64,
) -> Option<ArrowheadPoints> {
    let arrowhead = normalize_arrowhead(arrowhead);
    let first = shape.first()?;
    let ops = get_curve_path_ops(first);
    if ops.len() < 2 {
        return None;
    }

    let index = if position == "start" {
        1
    } else {
        ops.len() - 1
    };
    let p0 = match ops[index - 1] {
        Op::Move(x, y) => [x, y],
        Op::BCurveTo(_, _, _, _, x, y) => [x, y],
        Op::LineTo(x, y) => [x, y],
    };

    let (x1, y1, x2, y2, p3) = match ops[index] {
        Op::BCurveTo(d0, d1, d2, d3, d4, d5) => {
            let p3 = [d4, d5];
            let p2 = [d2, d3];
            let p1 = [d0, d1];
            let equation = |t: f64, idx: usize| -> f64 {
                (1.0 - t).powi(3) * p3[idx]
                    + 3.0 * t * (1.0 - t).powi(2) * p2[idx]
                    + 3.0 * t.powi(2) * (1.0 - t) * p1[idx]
                    + p0[idx] * t.powi(3)
            };
            let [tx2, ty2] = if position == "start" { p0 } else { p3 };
            let [tx1, ty1] = if position == "start" {
                [equation(0.7, 0), equation(0.7, 1)]
            } else {
                [equation(0.3, 0), equation(0.3, 1)]
            };
            (tx1, ty1, tx2, ty2, p3)
        }
        Op::LineTo(d4, d5) => {
            let p3 = [d4, d5];
            if position == "start" {
                (p3[0], p3[1], p0[0], p0[1], p3)
            } else {
                (p0[0], p0[1], p3[0], p3[1], p3)
            }
        }
        Op::Move(..) => return None,
    };

    let _ = p3;
    let distance = (x2 - x1).hypot(y2 - y1);
    if distance == 0.0 || !distance.is_finite() {
        return None;
    }
    let nx = (x2 - x1) / distance;
    let ny = (y2 - y1) / distance;

    let size = if arrowhead == "arrow" {
        13.0 + element.stroke_width * 1.2
    } else {
        get_arrowhead_size(arrowhead)
    };
    let points = element.points.as_deref().unwrap_or(&[]);
    let length = if points.is_empty() {
        0.0
    } else {
        let [cx, cy] = if position == "end" {
            points[points.len() - 1]
        } else {
            points[0]
        };
        let [px, py] = if points.len() > 1 {
            if position == "end" {
                points[points.len() - 2]
            } else {
                points[1]
            }
        } else {
            [0.0, 0.0]
        };
        (cx - px).hypot(cy - py)
    };

    let length_multiplier = if arrowhead == "diamond" || arrowhead == "diamond_outline" {
        0.25
    } else {
        0.5
    };
    let mut min_size = size.min(length * length_multiplier);
    if min_size < size {
        min_size = size.min(min_size.max(get_arrowhead_size_beyond_last_segment(
            element, position, arrowhead,
        )));
    }

    let tx = x2 - nx * min_size * offset_multiplier;
    let ty = y2 - ny * min_size * offset_multiplier;
    let xs = tx - nx * min_size;
    let ys = ty - ny * min_size;

    if arrowhead == "circle" || arrowhead == "circle_outline" {
        let diameter = (ys - ty).hypot(xs - tx) + element.stroke_width - 2.0;
        return Some(ArrowheadPoints::Circle([tx, ty, diameter]));
    }

    let angle = get_arrowhead_angle(arrowhead, Some(min_size));

    if arrowhead == "cardinality_many" || arrowhead == "cardinality_one_or_many" {
        let [x3, y3] = point_rotate_rads([tx, ty], [xs, ys], degrees_to_radians(-angle));
        let [x4, y4] = point_rotate_rads([tx, ty], [xs, ys], degrees_to_radians(angle));
        return Some(ArrowheadPoints::TriangleOrArrow([xs, ys, x3, y3, x4, y4]));
    }

    let [x3, y3] = point_rotate_rads([xs, ys], [tx, ty], -angle * PI / 180.0);
    let [x4, y4] = point_rotate_rads([xs, ys], [tx, ty], degrees_to_radians(angle));

    if arrowhead == "diamond" || arrowhead == "diamond_outline" {
        let [ox, oy] = if position == "start" {
            let [px, py] = if points.len() > 1 {
                points[1]
            } else {
                [0.0, 0.0]
            };
            point_rotate_rads(
                [tx + min_size * 2.0, ty],
                [tx, ty],
                (py - ty).atan2(px - tx),
            )
        } else {
            let [px, py] = if points.len() > 1 {
                points[points.len() - 2]
            } else {
                [0.0, 0.0]
            };
            point_rotate_rads(
                [tx - min_size * 2.0, ty],
                [tx, ty],
                (ty - py).atan2(tx - px),
            )
        };
        return Some(ArrowheadPoints::Diamond([tx, ty, x3, y3, ox, oy, x4, y4]));
    }

    Some(ArrowheadPoints::TriangleOrArrow([tx, ty, x3, y3, x4, y4]))
}

pub fn get_freedraw_streamline(element: &Element) -> f64 {
    element
        .stroke_options
        .as_ref()
        .map(|s| s.streamline)
        .unwrap_or(DEFAULT_STROKE_STREAMLINE)
}

pub fn get_freedraw_max_stroke_radius(element: &Element) -> f64 {
    if element
        .stroke_options
        .as_ref()
        .is_some_and(|s| s.variability == "constant")
    {
        element.stroke_width * 1.4
    } else {
        element.stroke_width * VARIABLE_WIDTH_SIZE_FACTOR + 3.0
    }
}

/// Port of `getVariableWidthFreedrawOutline` / `getFreedrawOutlinePoints` from `shape.ts`.
pub fn get_freedraw_outline_points(element: &Element) -> Vec<[f64; 2]> {
    let simulate = element.simulate_pressure.unwrap_or(true);
    let points = element.points.as_deref().unwrap_or(&[]);
    let pressures = element.pressures.as_deref().unwrap_or(&[]);

    let input_points: Vec<FreehandInputPoint> = if simulate {
        points
            .iter()
            .map(|&p| FreehandInputPoint::from(p))
            .collect()
    } else if !points.is_empty() {
        points
            .iter()
            .enumerate()
            .map(|(i, p)| FreehandInputPoint {
                x: p[0],
                y: p[1],
                pressure: Some(pressures.get(i).copied().unwrap_or(0.5)),
            })
            .collect()
    } else {
        vec![FreehandInputPoint::from([0.0, 0.0, 0.5])]
    };

    get_stroke(
        &input_points,
        StrokeOptions {
            simulate_pressure: simulate,
            size: element.stroke_width * VARIABLE_WIDTH_SIZE_FACTOR,
            thinning: VARIABLE_WIDTH_THINNING,
            smoothing: VARIABLE_WIDTH_SMOOTHING,
            streamline: get_freedraw_streamline(element),
            easing: EasingFn::EaseOutSine,
            last: true,
            ..Default::default()
        },
    )
}

/// Port of `getSvgPathFromStroke` (`packages/element/src/shape.ts`) as path ops.
pub fn freedraw_stroke_ops(points: &[[f64; 2]]) -> Vec<FreehandOp> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut ops = Vec::with_capacity(points.len() + 3);
    ops.push(FreehandOp::Move(points[0][0], points[0][1]));
    let max = points.len() - 1;
    for (i, point) in points.iter().enumerate() {
        let next = if i == max { points[0] } else { points[i + 1] };
        let mid_x = (point[0] + next[0]) / 2.0;
        let mid_y = (point[1] + next[1]) / 2.0;
        ops.push(FreehandOp::QuadTo(point[0], point[1], mid_x, mid_y));
        if i == max {
            ops.push(FreehandOp::LineTo(points[0][0], points[0][1]));
            ops.push(FreehandOp::Close);
        }
    }
    ops
}

/// Simplified centerline points used for freedraw loop fill (`simplify(points, 0.75)`).
pub fn get_freedraw_fill_curve_points(element: &Element) -> Vec<[f64; 2]> {
    let pts = element.points.as_deref().unwrap_or(&[]);
    if pts.is_empty() {
        return Vec::new();
    }
    simplify(pts, 0.75)
}

/// Flattened contour of a freedraw loop fill in local unrotated coordinates.
pub fn get_freedraw_fill_polygon(element: &Element) -> Vec<[f64; 2]> {
    let curve_pts = get_freedraw_fill_curve_points(element);
    if curve_pts.len() < 2 {
        return curve_pts;
    }
    let rg = RoughGenerator::new();
    let drawable = rg.curve(
        &curve_pts,
        &RoughOptions {
            roughness: 0.0,
            disable_multi_stroke: true,
            ..Default::default()
        },
    );
    let Some(first) = drawable.sets.first() else {
        return Vec::new();
    };
    let mut bezier_points: Vec<[f64; 2]> = Vec::new();
    for op in &first.ops {
        match *op {
            Op::Move(x, y) | Op::LineTo(x, y) => bezier_points.push([x, y]),
            Op::BCurveTo(x1, y1, x2, y2, x, y) => {
                bezier_points.push([x1, y1]);
                bezier_points.push([x2, y2]);
                bezier_points.push([x, y]);
            }
        }
    }
    points_on_bezier_curves(&bezier_points, 0.5, None)
}

/// Generates all `roughjs`/freehand shapes needed to render `element` in local coordinates.
pub fn generate_element_shapes(element: &Element) -> Vec<GeneratedShapeItem> {
    let rg = RoughGenerator::new();
    match element.kind.as_str() {
        "rectangle" | "iframe" | "embeddable" => {
            let w = element.width;
            let h = element.height;
            let drawable = if element.roundness.is_some() {
                let r = element.corner_radius(w.min(h));
                let d = format!(
                    "M {r} 0 L {} 0 Q {w} 0, {w} {r} L {w} {} Q {w} {h}, {} {h} L {r} {h} Q 0 {h}, 0 {} L 0 {r} Q 0 0, {r} 0",
                    w - r,
                    h - r,
                    w - r,
                    h - r,
                );
                rg.path(&d, &generate_rough_options(element, true))
            } else {
                rg.rectangle(0.0, 0.0, w, h, &generate_rough_options(element, false))
            };
            vec![GeneratedShapeItem::Rough {
                drawable,
                fill_role: FillColorRole::ElementBackground,
                is_arrowhead: false,
            }]
        }
        "triangle" => {
            let [top_x, top_y, right_x, right_y, left_x, left_y] = get_triangle_points(element);
            let drawable = rg.polygon(
                &[[top_x, top_y], [right_x, right_y], [left_x, left_y]],
                &generate_rough_options(element, false),
            );
            vec![GeneratedShapeItem::Rough {
                drawable,
                fill_role: FillColorRole::ElementBackground,
                is_arrowhead: false,
            }]
        }
        "diamond" => {
            let [top_x, top_y, right_x, right_y, bottom_x, bottom_y, left_x, left_y] =
                get_diamond_points(element);
            let drawable = if element.roundness.is_some() {
                let vertical_radius = element.corner_radius((top_x - left_x).abs());
                let horizontal_radius = element.corner_radius((right_y - top_y).abs());
                let d = format!(
                    "M {} {} L {} {} \
                     C {right_x} {right_y}, {right_x} {right_y}, {} {} \
                     L {} {} \
                     C {bottom_x} {bottom_y}, {bottom_x} {bottom_y}, {} {} \
                     L {} {} \
                     C {left_x} {left_y}, {left_x} {left_y}, {} {} \
                     L {} {} \
                     C {top_x} {top_y}, {top_x} {top_y}, {} {}",
                    top_x + vertical_radius,
                    top_y + horizontal_radius,
                    right_x - vertical_radius,
                    right_y - horizontal_radius,
                    right_x - vertical_radius,
                    right_y + horizontal_radius,
                    bottom_x + vertical_radius,
                    bottom_y - horizontal_radius,
                    bottom_x - vertical_radius,
                    bottom_y - horizontal_radius,
                    left_x + vertical_radius,
                    left_y + horizontal_radius,
                    left_x + vertical_radius,
                    left_y - horizontal_radius,
                    top_x - vertical_radius,
                    top_y + horizontal_radius,
                    top_x + vertical_radius,
                    top_y + horizontal_radius,
                );
                rg.path(&d, &generate_rough_options(element, true))
            } else {
                rg.polygon(
                    &[
                        [top_x, top_y],
                        [right_x, right_y],
                        [bottom_x, bottom_y],
                        [left_x, left_y],
                    ],
                    &generate_rough_options(element, false),
                )
            };
            vec![GeneratedShapeItem::Rough {
                drawable,
                fill_role: FillColorRole::ElementBackground,
                is_arrowhead: false,
            }]
        }
        "ellipse" => {
            let drawable = rg.ellipse(
                element.width / 2.0,
                element.height / 2.0,
                element.width,
                element.height,
                &generate_rough_options(element, false),
            );
            vec![GeneratedShapeItem::Rough {
                drawable,
                fill_role: FillColorRole::ElementBackground,
                is_arrowhead: false,
            }]
        }
        "line" | "arrow" => {
            let default_pts = [[0.0, 0.0]];
            let points = match element.points.as_deref() {
                Some(p) if !p.is_empty() => p,
                _ => &default_pts,
            };

            let mut items = Vec::new();
            let shaft_drawable = if element.is_elbow_arrow() {
                if !points
                    .iter()
                    .all(|p| p[0].abs() <= 1e6 && p[1].abs() <= 1e6)
                {
                    return Vec::new();
                }
                let mut elbow_opts = generate_rough_options(element, true);
                elbow_opts.disable_multi_stroke = true;
                elbow_opts.roughness = 0.0;
                rg.path(
                    &generate_elbow_arrow_shape(points, ELBOW_ARROW_CORNER_RADIUS),
                    &elbow_opts,
                )
            } else {
                let has_loop_fill = element.kind == "line"
                    && is_path_a_loop(points)
                    && !is_transparent(&element.background_color);
                if has_loop_fill {
                    let mut fill_opts = generate_rough_options(element, false);
                    fill_opts.has_stroke = false;
                    fill_opts.has_fill = true;
                    fill_opts.disable_multi_stroke = true;
                    fill_opts.disable_multi_stroke_fill = true;
                    let fill_drawable = rg.polygon(points, &fill_opts);
                    items.push(GeneratedShapeItem::Rough {
                        drawable: fill_drawable,
                        fill_role: FillColorRole::ElementBackground,
                        is_arrowhead: false,
                    });
                }

                let segments = linear_element_segments(element);
                let mut ops = Vec::with_capacity(segments.len() + 1);
                if !segments.is_empty() {
                    ops.push(Op::Move(points[0][0], points[0][1]));
                    for seg in &segments {
                        match *seg {
                            LinearSegment::Line { p2, .. } => ops.push(Op::LineTo(p2[0], p2[1])),
                            LinearSegment::Cubic { c1, c2, p2, .. } => {
                                ops.push(Op::BCurveTo(c1[0], c1[1], c2[0], c2[1], p2[0], p2[1]))
                            }
                        }
                    }
                }
                let curved = element.roundness.is_some() && points.len() >= 3;
                Drawable {
                    shape: if curved { "curve" } else { "linearPath" },
                    sets: if ops.is_empty() {
                        Vec::new()
                    } else {
                        vec![OpSet {
                            kind: OpSetKind::Path,
                            ops,
                        }]
                    },
                }
            };

            let arrowhead = if element.is_arrow()
                && points.len() >= 2
                && element.end_arrowhead.as_deref() != Some("none")
            {
                let head_kind = element.end_arrowhead.as_deref().unwrap_or("arrow");
                get_arrowhead_points(
                    element,
                    std::slice::from_ref(&shaft_drawable),
                    "end",
                    head_kind,
                    0.0,
                )
                .and_then(|pts| match pts {
                    ArrowheadPoints::TriangleOrArrow([tx, ty, x3, y3, x4, y4]) => Some(Drawable {
                        shape: "linearPath",
                        sets: vec![OpSet {
                            kind: OpSetKind::Path,
                            ops: vec![Op::Move(x3, y3), Op::LineTo(tx, ty), Op::LineTo(x4, y4)],
                        }],
                    }),
                    _ => None,
                })
            } else {
                None
            };

            items.push(GeneratedShapeItem::Rough {
                drawable: shaft_drawable,
                fill_role: FillColorRole::ElementBackground,
                is_arrowhead: false,
            });
            if let Some(head_drawable) = arrowhead {
                items.push(GeneratedShapeItem::Rough {
                    drawable: head_drawable,
                    fill_role: FillColorRole::ElementStroke,
                    is_arrowhead: true,
                });
            }
            items
        }
        "freedraw" => {
            let mut items = Vec::new();
            if element.points.as_deref().is_some_and(is_path_a_loop) {
                let mut opts = generate_rough_options(element, false);
                opts.has_stroke = false;
                let curve_pts = get_freedraw_fill_curve_points(element);
                let drawable = rg.curve(&curve_pts, &opts);
                items.push(GeneratedShapeItem::Rough {
                    drawable,
                    fill_role: FillColorRole::ElementBackground,
                    is_arrowhead: false,
                });
            }
            let outline = get_freedraw_outline_points(element);
            items.push(GeneratedShapeItem::FreedrawStroke {
                ops: freedraw_stroke_ops(&outline),
            });
            items
        }
        _ => Vec::new(),
    }
}

/// Primary `roughjs`-equivalent `Drawable` (backward-compatible helper).
pub fn generate_element_shape(element: &Element) -> Option<Drawable> {
    let mut fallback = None;
    for item in generate_element_shapes(element) {
        if let GeneratedShapeItem::Rough {
            drawable,
            is_arrowhead: false,
            ..
        } = item
        {
            if drawable.sets.iter().any(|s| s.kind == OpSetKind::Path) {
                return Some(drawable);
            }
            if fallback.is_none() {
                fallback = Some(drawable);
            }
        }
    }
    fallback
}

/// Generates collision path operations for `line`, `arrow`, and `freedraw` elements
/// in rotated coordinates relative to `(element.x, element.y)`, matching `generateLinearCollisionShape`.
pub fn generate_linear_collision_ops(element: &Element, center: [f64; 2]) -> Vec<Op> {
    let rg = RoughGenerator::new();
    let options = RoughOptions {
        seed: element.seed,
        disable_multi_stroke: true,
        disable_multi_stroke_fill: true,
        roughness: 0.0,
        preserve_vertices: true,
        ..Default::default()
    };

    let rotate_local = |lx: f64, ly: f64| -> [f64; 2] {
        let p = point_rotate_rads([element.x + lx, element.y + ly], center, element.angle);
        [p[0] - element.x, p[1] - element.y]
    };

    match element.kind.as_str() {
        "line" | "arrow" => {
            let default_pts = [[0.0, 0.0]];
            let points = match element.points.as_deref() {
                Some(p) if !p.is_empty() => p,
                _ => &default_pts,
            };

            if element.is_elbow_arrow() {
                let d = generate_elbow_arrow_shape(points, ELBOW_ARROW_CORNER_RADIUS);
                let drawable = rg.path(&d, &options);
                return drawable
                    .sets
                    .into_iter()
                    .next()
                    .map(|s| {
                        s.ops
                            .into_iter()
                            .map(|op| match op {
                                Op::Move(x, y) => {
                                    let r = rotate_local(x, y);
                                    Op::Move(r[0], r[1])
                                }
                                Op::LineTo(x, y) => {
                                    let r = rotate_local(x, y);
                                    Op::LineTo(r[0], r[1])
                                }
                                Op::BCurveTo(x1, y1, x2, y2, x, y) => {
                                    let r1 = rotate_local(x1, y1);
                                    let r2 = rotate_local(x2, y2);
                                    let r3 = rotate_local(x, y);
                                    Op::BCurveTo(r1[0], r1[1], r2[0], r2[1], r3[0], r3[1])
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            }

            let segs = linear_element_segments(element);
            let mut ops = Vec::with_capacity(segs.len() + 1);
            if !segs.is_empty() {
                let r0 = rotate_local(points[0][0], points[0][1]);
                ops.push(Op::Move(r0[0], r0[1]));
                for seg in &segs {
                    match *seg {
                        LinearSegment::Line { p2, .. } => {
                            let r = rotate_local(p2[0], p2[1]);
                            ops.push(Op::LineTo(r[0], r[1]));
                        }
                        LinearSegment::Cubic { c1, c2, p2, .. } => {
                            let rc1 = rotate_local(c1[0], c1[1]);
                            let rc2 = rotate_local(c2[0], c2[1]);
                            let rp2 = rotate_local(p2[0], p2[1]);
                            ops.push(Op::BCurveTo(rc1[0], rc1[1], rc2[0], rc2[1], rp2[0], rp2[1]));
                        }
                    }
                }
            }
            ops
        }
        "freedraw" => {
            let outline = get_freedraw_outline_points(element);
            if outline.len() < 2 {
                return Vec::new();
            }
            let first = outline[0];
            let last = outline[outline.len() - 1];
            let mut closed = outline;
            if first != last {
                closed.push(first);
            }
            closed
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let r = rotate_local(p[0], p[1]);
                    if i == 0 {
                        Op::Move(r[0], r[1])
                    } else {
                        Op::LineTo(r[0], r[1])
                    }
                })
                .collect()
        }
        _ => Vec::new(),
    }
}
