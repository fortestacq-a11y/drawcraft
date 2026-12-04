pub type Point = [f64; 2];
pub type Vector = [f64; 2];

use crate::angle::{degrees_to_radians, Degrees, Radians};
use crate::utils::PRECISION;
use crate::vector::{vector_from_point, vector_scale};

#[inline]
pub fn point_from(x: f64, y: f64) -> Point {
    [x, y]
}

#[inline]
pub fn point_from_vector(v: Vector, offset: Point) -> Point {
    [offset[0] + v[0], offset[1] + v[1]]
}

#[inline]
pub fn points_equal(a: Point, b: Point, tolerance: f64) -> bool {
    (a[0] - b[0]).abs() < tolerance && (a[1] - b[1]).abs() < tolerance
}

#[inline]
pub fn points_equal_default(a: Point, b: Point) -> bool {
    points_equal(a, b, PRECISION)
}

/// Rotate `point` around `center` by `angle` radians.
#[inline]
pub fn point_rotate_rads(point: Point, center: Point, angle: Radians) -> Point {
    if angle == 0.0 {
        return point;
    }
    let [x, y] = point;
    let [cx, cy] = center;
    let (sin, cos) = angle.sin_cos();
    [
        (x - cx) * cos - (y - cy) * sin + cx,
        (x - cx) * sin + (y - cy) * cos + cy,
    ]
}

#[inline]
pub fn point_rotate_degs(point: Point, center: Point, angle: Degrees) -> Point {
    point_rotate_rads(point, center, degrees_to_radians(angle))
}

#[inline]
pub fn point_translate(p: Point, v: Vector) -> Point {
    [p[0] + v[0], p[1] + v[1]]
}

#[inline]
pub fn point_center(a: Point, b: Point) -> Point {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

#[inline]
pub fn point_distance(a: Point, b: Point) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

#[inline]
pub fn point_distance_sq(a: Point, b: Point) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    dx * dx + dy * dy
}

#[inline]
pub fn point_scale_from_origin(p: Point, mid: Point, multiplier: f64) -> Point {
    point_translate(mid, vector_scale(vector_from_point(p, mid), multiplier))
}

#[inline]
pub fn is_point_within_bounds(p: Point, q: Point, r: Point) -> bool {
    q[0] <= p[0].max(r[0])
        && q[0] >= p[0].min(r[0])
        && q[1] <= p[1].max(r[1])
        && q[1] >= p[1].min(r[1])
}
