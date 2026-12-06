use crate::angle::Radians;
use crate::line::{line, lines_intersect_at};
use crate::point::{
    point_center, point_distance, point_from, point_from_vector, point_rotate_rads, Point,
};
use crate::utils::PRECISION;
use crate::vector::{vector_add, vector_cross, vector_from_point, vector_scale, vector_subtract};

pub type LineSegment = [Point; 2];

#[inline]
pub fn line_segment(a: Point, b: Point) -> LineSegment {
    [a, b]
}

pub fn line_segment_rotate(l: LineSegment, angle: Radians, origin: Option<Point>) -> LineSegment {
    let o = origin.unwrap_or_else(|| point_center(l[0], l[1]));
    [
        point_rotate_rads(l[0], o, angle),
        point_rotate_rads(l[1], o, angle),
    ]
}

pub fn segments_intersect_at(a: LineSegment, b: LineSegment) -> Option<Point> {
    let a0 = vector_from_point(a[0], [0.0, 0.0]);
    let a1 = vector_from_point(a[1], [0.0, 0.0]);
    let b0 = vector_from_point(b[0], [0.0, 0.0]);
    let b1 = vector_from_point(b[1], [0.0, 0.0]);
    let r = vector_subtract(a1, a0);
    let s = vector_subtract(b1, b0);
    let denominator = vector_cross(r, s);
    if denominator == 0.0 {
        return None;
    }
    let i = vector_subtract(b0, a0);
    let u = vector_cross(i, r) / denominator;
    let t = vector_cross(i, s) / denominator;
    if u == 0.0 {
        return None;
    }
    let p = vector_add(a0, vector_scale(r, t));
    if (0.0..1.0).contains(&t) && (0.0..1.0).contains(&u) {
        Some(point_from_vector(p, [0.0, 0.0]))
    } else {
        None
    }
}

pub fn point_on_line_segment(point: Point, seg: LineSegment, threshold: Option<f64>) -> bool {
    let threshold = threshold.unwrap_or(PRECISION);
    let distance = distance_to_line_segment(point, seg);
    if distance == 0.0 {
        true
    } else {
        distance < threshold
    }
}

pub fn distance_to_line_segment(point: Point, seg: LineSegment) -> f64 {
    point_distance(
        point,
        line_segment_point_at(seg, line_segment_closest_parameter(point, seg)),
    )
}

pub fn line_segment_point_at(seg: LineSegment, t: f64) -> Point {
    let [[x1, y1], [x2, y2]] = seg;
    point_from(x1 + t * (x2 - x1), y1 + t * (y2 - y1))
}

pub fn line_segment_intersection_points(
    l: LineSegment,
    s: LineSegment,
    threshold: Option<f64>,
) -> Option<Point> {
    let candidate = lines_intersect_at(line(l[0], l[1]), line(s[0], s[1]))?;
    if !point_on_line_segment(candidate, s, threshold)
        || !point_on_line_segment(candidate, l, threshold)
    {
        return None;
    }
    Some(candidate)
}

pub fn line_segments_distance(s1: LineSegment, s2: LineSegment) -> f64 {
    if line_segment_intersection_points(s1, s2, None).is_some() {
        return 0.0;
    }
    distance_to_line_segment(s1[0], s2)
        .min(distance_to_line_segment(s1[1], s2))
        .min(distance_to_line_segment(s2[0], s1))
        .min(distance_to_line_segment(s2[1], s1))
}

pub fn line_segment_closest_parameter(point: Point, seg: LineSegment) -> f64 {
    let [x, y] = point;
    let [[x1, y1], [x2, y2]] = seg;
    let a = x - x1;
    let b = y - y1;
    let c = x2 - x1;
    let d = y2 - y1;
    let dot = a * c + b * d;
    let len_sq = c * c + d * d;
    let param = if len_sq != 0.0 { dot / len_sq } else { 0.0 };
    param.clamp(0.0, 1.0)
}
