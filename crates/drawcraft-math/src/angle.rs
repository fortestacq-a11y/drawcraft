use std::f64::consts::{PI, TAU};

use crate::utils::PRECISION;

pub type Radians = f64;
pub type Degrees = f64;

/// Normalize angle to [0, 2π).
pub fn normalize_radians(angle: Radians) -> Radians {
    if angle < 0.0 {
        (angle % TAU) + TAU
    } else {
        angle % TAU
    }
}

/// Convert Cartesian (x, y) to polar [radius, angle_in_0_2pi].
pub fn cartesian_to_polar(p: [f64; 2]) -> [f64; 2] {
    [p[0].hypot(p[1]), normalize_radians(p[1].atan2(p[0]))]
}

#[inline]
pub fn degrees_to_radians(degrees: Degrees) -> Radians {
    (degrees * PI) / 180.0
}

#[inline]
pub fn radians_to_degrees(radians: Radians) -> Degrees {
    (radians * 180.0) / PI
}

pub fn is_right_angle_rads(rads: Radians) -> bool {
    (2.0 * rads).sin().abs() < PRECISION
}

pub fn radians_between_angles(a: Radians, min: Radians, max: Radians) -> bool {
    let a = normalize_radians(a);
    let min = normalize_radians(min);
    let max = normalize_radians(max);
    if min < max {
        a >= min && a <= max
    } else {
        a >= min || a <= max
    }
}

pub fn radians_difference(a: Radians, b: Radians) -> Radians {
    let a = normalize_radians(a);
    let b = normalize_radians(b);
    let mut diff = a - b;
    if diff < -PI {
        diff += TAU;
    } else if diff > PI {
        diff -= TAU;
    }
    diff.abs()
}
