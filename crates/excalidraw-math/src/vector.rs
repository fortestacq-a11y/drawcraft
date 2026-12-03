use crate::point::{Point, Vector};

#[inline]
pub fn vector(x: f64, y: f64) -> Vector {
    [x, y]
}

#[inline]
pub fn vector_from_origin(x: f64, y: f64, origin_x: f64, origin_y: f64) -> Vector {
    [x - origin_x, y - origin_y]
}

#[inline]
pub fn vector_from_point(p: Point, origin: Point) -> Vector {
    [p[0] - origin[0], p[1] - origin[1]]
}

#[inline]
pub fn vector_from_point_with_threshold(
    p: Point,
    origin: Point,
    threshold: f64,
    default_value: Vector,
) -> Vector {
    let vec = [p[0] - origin[0], p[1] - origin[1]];
    if threshold > 0.0 && vector_magnitude_sq(vec) < threshold * threshold {
        default_value
    } else {
        vec
    }
}

#[inline]
pub fn vector_cross(a: Vector, b: Vector) -> f64 {
    a[0] * b[1] - b[0] * a[1]
}

#[inline]
pub fn vector_dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

#[inline]
pub fn vector_add(a: Vector, b: Vector) -> Vector {
    [a[0] + b[0], a[1] + b[1]]
}

#[inline]
pub fn vector_subtract(a: Vector, b: Vector) -> Vector {
    [a[0] - b[0], a[1] - b[1]]
}

#[inline]
pub fn vector_scale(v: Vector, scalar: f64) -> Vector {
    [v[0] * scalar, v[1] * scalar]
}

#[inline]
pub fn vector_magnitude_sq(v: Vector) -> f64 {
    v[0] * v[0] + v[1] * v[1]
}

#[inline]
pub fn vector_magnitude(v: Vector) -> f64 {
    vector_magnitude_sq(v).sqrt()
}

#[inline]
pub fn vector_normalize(v: Vector) -> Vector {
    let m = vector_magnitude(v);
    if m == 0.0 {
        [0.0, 0.0]
    } else {
        [v[0] / m, v[1] / m]
    }
}

#[inline]
pub fn vector_normal(v: Vector) -> Vector {
    [v[1], -v[0]]
}
