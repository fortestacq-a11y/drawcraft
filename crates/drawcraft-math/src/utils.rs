pub const PRECISION: f64 = 1e-4; // 10e-5 in JS = 10 * 10^-5 = 1e-4

#[inline]
pub fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.clamp(min, max)
}

#[inline]
pub fn average(a: f64, b: f64) -> f64 {
    (a + b) / 2.0
}

#[inline]
pub fn is_close_to(a: f64, b: f64, precision: f64) -> bool {
    (a - b).abs() < precision
}

#[inline]
pub fn round(value: f64, precision: i32) -> f64 {
    let multiplier = 10f64.powi(precision);
    ((value + f64::EPSILON) * multiplier).round() / multiplier
}
