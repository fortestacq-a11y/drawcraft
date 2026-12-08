use drawcraft_math::{
    curve, curve_intersect_line_segment, curve_point_distance, distance_to_line_segment, ellipse,
    ellipse_distance_from_point, ellipse_segment_intercept_points, is_point_within_bounds,
    line_segment, line_segment_intersection_points, point_from_vector, point_rotate_rads,
    points_equal_default, polygon_includes_point, polygon_includes_point_non_zero,
    vector_from_point, vector_normalize, vector_scale, Curve, LineSegment, Point,
};
use drawcraft_rough::Op;

use crate::bounds::{
    deconstruct_diamond_element, deconstruct_rectanguloid_element, deconstruct_triangle_element,
    element_center_point, get_center_for_bounds, get_element_bounds, Bounds,
};
use crate::element::{is_transparent, Element};
use crate::shape::{
    generate_linear_collision_ops, get_freedraw_fill_polygon, get_freedraw_max_stroke_radius,
    is_path_a_loop,
};

pub fn should_test_inside(element: &Element) -> bool {
    if element.kind == "arrow" {
        return false;
    }
    let is_draggable_from_inside = (element.has_background()
        && !is_transparent(&element.background_color))
        || element
            .bound_elements
            .as_ref()
            .is_some_and(|b| b.iter().any(|be| be.kind == "text"))
        || element.kind == "iframe"
        || element.kind == "embeddable"
        || element.is_text()
        || element.is_image();

    if element.kind == "line" || element.kind == "freedraw" {
        return element
            .points
            .as_deref()
            .is_some_and(|pts| is_draggable_from_inside && is_path_a_loop(pts));
    }

    is_draggable_from_inside
}

/// Deconstructs rotated collision `Op`s of a `line`, `arrow`, or `freedraw` into global-space
/// `LineSegment`s and `Curve`s (`deconstructLinearOrFreeDrawElement`).
pub fn deconstruct_linear_or_freedraw_element(element: &Element) -> (Vec<LineSegment>, Vec<Curve>) {
    let center = element_center_point(element);
    let ops = generate_linear_collision_ops(element, center);
    let mut lines = Vec::new();
    let mut curves = Vec::new();
    let mut prev: Option<Point> = None;

    for op in ops {
        match op {
            Op::Move(x, y) => {
                prev = Some([x, y]);
            }
            Op::LineTo(x, y) => {
                if let Some(p0) = prev {
                    lines.push(line_segment(
                        [element.x + p0[0], element.y + p0[1]],
                        [element.x + x, element.y + y],
                    ));
                }
                prev = Some([x, y]);
            }
            Op::BCurveTo(x1, y1, x2, y2, x, y) => {
                if let Some(p0) = prev {
                    curves.push(curve(
                        [element.x + p0[0], element.y + p0[1]],
                        [element.x + x1, element.y + y1],
                        [element.x + x2, element.y + y2],
                        [element.x + x, element.y + y],
                    ));
                }
                prev = Some([x, y]);
            }
        }
    }

    (lines, curves)
}

/// Port of `distanceToElement` from `packages/element/src/distance.ts`.
pub fn distance_to_element(element: &Element, p: Point) -> f64 {
    match element.kind.as_str() {
        "triangle" => {
            let center = element_center_point(element);
            let rotated = point_rotate_rads(p, center, -element.angle);
            let (sides, curves) = deconstruct_triangle_element(element, 0.0);
            min_distance_sides_and_curves(rotated, &sides, &curves)
        }
        "diamond" => {
            let center = element_center_point(element);
            let rotated = point_rotate_rads(p, center, -element.angle);
            let (sides, curves) = deconstruct_diamond_element(element, 0.0);
            min_distance_sides_and_curves(rotated, &sides, &curves)
        }
        "ellipse" => {
            let center = element_center_point(element);
            let rotated = point_rotate_rads(p, center, -element.angle);
            ellipse_distance_from_point(
                rotated,
                ellipse(center, element.width / 2.0, element.height / 2.0),
            )
        }
        "line" | "arrow" => {
            let (lines, curves) = deconstruct_linear_or_freedraw_element(element);
            if lines.is_empty() && curves.is_empty() {
                if let Some(p0) = element.points.as_deref().and_then(|pts| pts.first()) {
                    let center = element_center_point(element);
                    let rp = point_rotate_rads(
                        [element.x + p0[0], element.y + p0[1]],
                        center,
                        element.angle,
                    );
                    return (p[0] - rp[0]).hypot(p[1] - rp[1]);
                }
                return f64::INFINITY;
            }
            min_distance_sides_and_curves(p, &lines, &curves)
        }
        "freedraw" => {
            let (lines, _) = deconstruct_linear_or_freedraw_element(element);
            if lines.is_empty() {
                return f64::INFINITY;
            }
            let polygon: Vec<Point> = lines.iter().map(|l| l[0]).collect();
            if polygon_includes_point_non_zero(p, &polygon) {
                return 0.0;
            }
            let mut best = f64::INFINITY;
            for seg in lines {
                best = best.min(distance_to_line_segment(p, seg));
            }
            best
        }
        _ => {
            let center = element_center_point(element);
            let rotated = point_rotate_rads(p, center, -element.angle);
            let (sides, corners) = deconstruct_rectanguloid_element(element, 0.0);
            min_distance_sides_and_curves(rotated, &sides, &corners)
        }
    }
}

fn min_distance_sides_and_curves(p: Point, sides: &[LineSegment], curves: &[Curve]) -> f64 {
    let mut best = f64::INFINITY;
    for s in sides {
        best = best.min(distance_to_line_segment(p, *s));
    }
    for c in curves {
        best = best.min(curve_point_distance(*c, p, 1e-3));
    }
    best
}

pub fn hit_element_bounding_box(point: Point, element: &Element, tolerance: f64) -> bool {
    let bounds = get_element_bounds(element, true);
    is_point_in_rotated_bounds(point, bounds, element.angle, tolerance)
}

pub fn is_point_in_rotated_bounds(
    point: Point,
    bounds: Bounds,
    angle: f64,
    tolerance: f64,
) -> bool {
    let adjusted = if angle == 0.0 {
        point
    } else {
        point_rotate_rads(point, get_center_for_bounds(bounds), -angle)
    };
    is_point_within_bounds(
        [bounds[0] - tolerance, bounds[1] - tolerance],
        adjusted,
        [bounds[2] + tolerance, bounds[3] + tolerance],
    )
}

/// Port of `isPointInElement` from `packages/element/src/collision.ts`.
pub fn is_point_in_element(point: Point, element: &Element) -> bool {
    if (element.is_linear() || element.is_freedraw())
        && !element.points.as_deref().is_some_and(is_path_a_loop)
    {
        return false;
    }

    if element.is_freedraw() {
        let [x1, y1, x2, y2] = get_element_bounds(element, true);
        let [px, py] = point_rotate_rads(point, [(x1 + x2) / 2.0, (y1 + y2) / 2.0], -element.angle);
        let poly = get_freedraw_fill_polygon(element);
        return polygon_includes_point([px - element.x, py - element.y], &poly);
    }

    let [x1, y1, x2, y2] = get_element_bounds(element, false);
    if !is_point_within_bounds([x1, y1], point, [x2, y2]) {
        return false;
    }
    let center = [(x1 + x2) / 2.0, (y1 + y2) / 2.0];
    let dir = vector_normalize(vector_from_point_safe(point, center));
    let other_point = point_from_vector(
        vector_scale(dir, element.width.max(element.height) * 2.0),
        center,
    );
    let intersector = line_segment(point, other_point);
    let intersections = intersect_element_with_line_segment(element, intersector, 0.0);
    let mut unique: Vec<Point> = Vec::new();
    for p in intersections {
        if !unique.iter().any(|q| points_equal_default(*q, p)) {
            unique.push(p);
        }
    }
    unique.len() % 2 == 1
}

fn vector_from_point_safe(p: Point, origin: Point) -> [f64; 2] {
    let v = vector_from_point(p, origin);
    if v[0] * v[0] + v[1] * v[1] < 0.01 {
        [0.0, 1.0]
    } else {
        v
    }
}

pub fn intersect_element_with_line_segment(
    element: &Element,
    seg: LineSegment,
    offset: f64,
) -> Vec<Point> {
    let center = element_center_point(element);
    match element.kind.as_str() {
        "ellipse" => {
            let ra = point_rotate_rads(seg[0], center, -element.angle);
            let rb = point_rotate_rads(seg[1], center, -element.angle);
            ellipse_segment_intercept_points(
                ellipse(
                    center,
                    element.width / 2.0 + offset,
                    element.height / 2.0 + offset,
                ),
                line_segment(ra, rb),
            )
            .into_iter()
            .map(|p| point_rotate_rads(p, center, element.angle))
            .collect()
        }
        "triangle" => {
            let ra = point_rotate_rads(seg[0], center, -element.angle);
            let rb = point_rotate_rads(seg[1], center, -element.angle);
            let rot_seg = line_segment(ra, rb);
            let (sides, corners) = deconstruct_triangle_element(element, offset);
            collect_intersections(&sides, &corners, rot_seg, center, element.angle)
        }
        "diamond" => {
            let ra = point_rotate_rads(seg[0], center, -element.angle);
            let rb = point_rotate_rads(seg[1], center, -element.angle);
            let rot_seg = line_segment(ra, rb);
            let (sides, corners) = deconstruct_diamond_element(element, offset);
            collect_intersections(&sides, &corners, rot_seg, center, element.angle)
        }
        "line" | "arrow" => {
            let (lines, curves) = deconstruct_linear_or_freedraw_element(element);
            collect_intersections(&lines, &curves, seg, [0.0, 0.0], 0.0)
        }
        _ => {
            let ra = point_rotate_rads(seg[0], center, -element.angle);
            let rb = point_rotate_rads(seg[1], center, -element.angle);
            let rot_seg = line_segment(ra, rb);
            let (sides, corners) = deconstruct_rectanguloid_element(element, offset);
            collect_intersections(&sides, &corners, rot_seg, center, element.angle)
        }
    }
}

fn collect_intersections(
    sides: &[LineSegment],
    curves: &[Curve],
    rot_seg: LineSegment,
    center: Point,
    angle: f64,
) -> Vec<Point> {
    let mut out = Vec::new();
    let rotate_back = |p: Point| {
        if angle == 0.0 {
            p
        } else {
            point_rotate_rads(p, center, angle)
        }
    };
    for s in sides {
        if let Some(hit) = line_segment_intersection_points(*s, rot_seg, None) {
            out.push(rotate_back(hit));
        }
    }
    for c in curves {
        for hit in curve_intersect_line_segment(*c, rot_seg, None, None) {
            out.push(rotate_back(hit));
        }
    }
    out
}

/// Port of `hitElementItself` from `packages/element/src/collision.ts`.
pub fn hit_element_itself(
    point: Point,
    element: &Element,
    threshold: f64,
    override_should_test_inside: bool,
) -> bool {
    let bounds = get_element_bounds(element, true);
    let bounds_tol = if element.is_freedraw() {
        threshold + get_freedraw_max_stroke_radius(element)
    } else {
        threshold
    };
    if !is_point_in_rotated_bounds(point, bounds, element.angle, bounds_tol) {
        return false;
    }
    if override_should_test_inside || should_test_inside(element) {
        is_point_in_element(point, element) || distance_to_element(element, point) <= threshold
    } else {
        distance_to_element(element, point) <= threshold
    }
}
