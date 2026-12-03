use excalidraw_math::{
    curve_intersect_line_segment, curve_point_distance, distance_to_line_segment, ellipse,
    ellipse_distance_from_point, ellipse_segment_intercept_points, is_point_within_bounds,
    line_segment, line_segment_intersection_points, point_from_vector, point_rotate_rads,
    points_equal_default, vector_from_point, vector_normalize, vector_scale, Curve, LineSegment,
    Point,
};

use crate::bounds::{
    deconstruct_diamond_element, deconstruct_rectanguloid_element, element_center_point,
    get_center_for_bounds, get_element_bounds, Bounds,
};
use crate::element::{is_transparent, Element};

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
        if let Some(pts) = &element.points {
            if pts.len() >= 3 {
                let dx = pts[0][0] - pts[pts.len() - 1][0];
                let dy = pts[0][1] - pts[pts.len() - 1][1];
                return is_draggable_from_inside && dx.hypot(dy) <= 8.0;
            }
        }
        return false;
    }

    is_draggable_from_inside
}

/// Port of `distanceToElement` from `packages/element/src/distance.ts`.
pub fn distance_to_element(element: &Element, p: Point) -> f64 {
    match element.kind.as_str() {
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
        "line" | "arrow" | "freedraw" => {
            let pts = element.points.as_deref().unwrap_or(&[]);
            if pts.is_empty() {
                return f64::INFINITY;
            }
            let center = element_center_point(element);
            let rotated = point_rotate_rads(p, center, -element.angle);
            let mut best = f64::INFINITY;
            for i in 0..pts.len().saturating_sub(1) {
                let seg = line_segment(
                    [element.x + pts[i][0], element.y + pts[i][1]],
                    [element.x + pts[i + 1][0], element.y + pts[i + 1][1]],
                );
                best = best.min(distance_to_line_segment(rotated, seg));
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
    let intersections = intersect_element_with_line_segment(element, intersector);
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

fn intersect_element_with_line_segment(element: &Element, seg: LineSegment) -> Vec<Point> {
    let center = element_center_point(element);
    match element.kind.as_str() {
        "ellipse" => {
            let ra = point_rotate_rads(seg[0], center, -element.angle);
            let rb = point_rotate_rads(seg[1], center, -element.angle);
            ellipse_segment_intercept_points(
                ellipse(center, element.width / 2.0, element.height / 2.0),
                line_segment(ra, rb),
            )
            .into_iter()
            .map(|p| point_rotate_rads(p, center, element.angle))
            .collect()
        }
        "diamond" => {
            let ra = point_rotate_rads(seg[0], center, -element.angle);
            let rb = point_rotate_rads(seg[1], center, -element.angle);
            let rot_seg = line_segment(ra, rb);
            let (sides, corners) = deconstruct_diamond_element(element, 0.0);
            collect_intersections(&sides, &corners, rot_seg, center, element.angle)
        }
        _ => {
            let ra = point_rotate_rads(seg[0], center, -element.angle);
            let rb = point_rotate_rads(seg[1], center, -element.angle);
            let rot_seg = line_segment(ra, rb);
            let (sides, corners) = deconstruct_rectanguloid_element(element, 0.0);
            collect_intersections(&sides, &corners, rot_seg, center, element.angle)
        }
    }
}

fn collect_intersections(
    sides: &[LineSegment],
    corners: &[Curve],
    rot_seg: LineSegment,
    center: Point,
    angle: f64,
) -> Vec<Point> {
    let mut out = Vec::new();
    for s in sides {
        if let Some(hit) = line_segment_intersection_points(*s, rot_seg, None) {
            out.push(point_rotate_rads(hit, center, angle));
        }
    }
    for c in corners {
        for hit in curve_intersect_line_segment(*c, rot_seg, None, None) {
            out.push(point_rotate_rads(hit, center, angle));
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
    if !is_point_in_rotated_bounds(point, bounds, element.angle, threshold) {
        return false;
    }
    if override_should_test_inside || should_test_inside(element) {
        is_point_in_element(point, element)
            || distance_to_element(element, point) <= threshold
    } else {
        distance_to_element(element, point) <= threshold
    }
}
