use crate::line::Line;
use crate::point::{point_distance, point_from, point_from_vector, points_equal, Point};
use crate::segment::LineSegment;
use crate::utils::PRECISION;
use crate::vector::{vector, vector_add, vector_dot, vector_from_point, vector_scale};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ellipse {
    pub center: Point,
    pub half_width: f64,
    pub half_height: f64,
}

#[inline]
pub fn ellipse(center: Point, half_width: f64, half_height: f64) -> Ellipse {
    Ellipse {
        center,
        half_width,
        half_height,
    }
}

#[inline]
pub fn ellipse_includes_point(p: Point, e: Ellipse) -> bool {
    let nx = (p[0] - e.center[0]) / e.half_width;
    let ny = (p[1] - e.center[1]) / e.half_height;
    nx * nx + ny * ny <= 1.0
}

#[inline]
pub fn ellipse_touches_point(point: Point, e: Ellipse, threshold: Option<f64>) -> bool {
    ellipse_distance_from_point(point, e) <= threshold.unwrap_or(PRECISION)
}

/// Shortest Euclidean distance from `p` to the outline of `e`.
/// Pure-Rust 2D ellipse distance & tangent utilities.
pub fn ellipse_distance_from_point(p: Point, e: Ellipse) -> f64 {
    let a = e.half_width;
    let b = e.half_height;
    let translated = vector_add(
        vector_from_point(p, [0.0, 0.0]),
        vector_scale(vector_from_point(e.center, [0.0, 0.0]), -1.0),
    );
    if a == b {
        return (translated[0].hypot(translated[1]) - a).abs();
    }
    let px = translated[0].abs();
    let py = translated[1].abs();
    let mut tx = 0.707f64;
    let mut ty = 0.707f64;
    for _ in 0..3 {
        let x = a * tx;
        let y = b * ty;
        let ex = ((a * a - b * b) * tx.powi(3)) / a;
        let ey = ((b * b - a * a) * ty.powi(3)) / b;
        let rx = x - ex;
        let ry = y - ey;
        let qx = px - ex;
        let qy = py - ey;
        let r = ry.hypot(rx);
        let q = qy.hypot(qx);
        if q == 0.0 {
            break;
        }
        tx = (((qx * r) / q + ex) / a).clamp(0.0, 1.0);
        ty = (((qy * r) / q + ey) / b).clamp(0.0, 1.0);
        let t = ty.hypot(tx);
        tx /= t;
        ty /= t;
    }
    let min_x = a * tx * if translated[0] < 0.0 { -1.0 } else { 1.0 };
    let min_y = b * ty * if translated[1] < 0.0 { -1.0 } else { 1.0 };
    point_distance(
        point_from_vector(translated, [0.0, 0.0]),
        point_from(min_x, min_y),
    )
}

pub fn ellipse_segment_intercept_points(e: Ellipse, s: LineSegment) -> Vec<Point> {
    let rx = e.half_width;
    let ry = e.half_height;
    let dir = vector_from_point(s[1], s[0]);
    let diff = vector(s[0][0] - e.center[0], s[0][1] - e.center[1]);
    let m_dir = vector(dir[0] / (rx * rx), dir[1] / (ry * ry));
    let m_diff = vector(diff[0] / (rx * rx), diff[1] / (ry * ry));
    let a = vector_dot(dir, m_dir);
    let b = vector_dot(dir, m_diff);
    let c = vector_dot(diff, m_diff) - 1.0;
    let d = b * b - a * c;
    let mut intersections = Vec::new();
    if d > 0.0 {
        let sqrt_d = d.sqrt();
        let ta = (-b - sqrt_d) / a;
        let tb = (-b + sqrt_d) / a;
        if (0.0..=1.0).contains(&ta) {
            intersections.push(point_from(
                s[0][0] + (s[1][0] - s[0][0]) * ta,
                s[0][1] + (s[1][1] - s[0][1]) * ta,
            ));
        }
        if (0.0..=1.0).contains(&tb) {
            intersections.push(point_from(
                s[0][0] + (s[1][0] - s[0][0]) * tb,
                s[0][1] + (s[1][1] - s[0][1]) * tb,
            ));
        }
    } else if d == 0.0 {
        let t = -b / a;
        if (0.0..=1.0).contains(&t) {
            intersections.push(point_from(
                s[0][0] + (s[1][0] - s[0][0]) * t,
                s[0][1] + (s[1][1] - s[0][1]) * t,
            ));
        }
    }
    intersections
}

pub fn ellipse_line_intersection_points(e: Ellipse, l: Line) -> Vec<Point> {
    let [cx, cy] = e.center;
    let [g, h] = l;
    let x1 = g[0] - cx;
    let y1 = g[1] - cy;
    let x2 = h[0] - cx;
    let y2 = h[1] - cy;
    let hw2 = e.half_width.powi(2);
    let hh2 = e.half_height.powi(2);
    let a = (x2 - x1).powi(2) / hw2 + (y2 - y1).powi(2) / hh2;
    let b = 2.0 * ((x1 * (x2 - x1)) / hw2 + (y1 * (y2 - y1)) / hh2);
    let c = (x1 * x1) / hw2 + (y1 * y1) / hh2 - 1.0;
    let disc = (b * b - 4.0 * a * c).sqrt();
    let t1 = (-b + disc) / (2.0 * a);
    let t2 = (-b - disc) / (2.0 * a);
    let candidates: Vec<Point> = [
        point_from(x1 + t1 * (x2 - x1) + cx, y1 + t1 * (y2 - y1) + cy),
        point_from(x1 + t2 * (x2 - x1) + cx, y1 + t2 * (y2 - y1) + cy),
    ]
    .into_iter()
    .filter(|p| !p[0].is_nan() && !p[1].is_nan())
    .collect();
    if candidates.len() == 2 && points_equal(candidates[0], candidates[1], PRECISION) {
        return vec![candidates[0]];
    }
    candidates
}
