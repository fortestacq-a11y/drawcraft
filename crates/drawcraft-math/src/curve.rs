use crate::constants::{LEGENDRE_GAUSS_N24_C, LEGENDRE_GAUSS_N24_T};
use crate::point::{point_distance, point_from, point_from_vector, Point};
use crate::segment::LineSegment;
use crate::vector::{vector, vector_normal, vector_normalize, vector_scale};

pub type Curve = [Point; 4];

#[inline]
pub fn curve(a: Point, b: Point, c: Point, d: Point) -> Curve {
    [a, b, c, d]
}

#[inline]
pub fn bezier_equation(c: Curve, t: f64) -> Point {
    let omt = 1.0 - t;
    let omt2 = omt * omt;
    let omt3 = omt2 * omt;
    let t2 = t * t;
    let t3 = t2 * t;
    point_from(
        omt3 * c[0][0] + 3.0 * omt2 * t * c[1][0] + 3.0 * omt * t2 * c[2][0] + t3 * c[3][0],
        omt3 * c[0][1] + 3.0 * omt2 * t * c[1][1] + 3.0 * omt * t2 * c[2][1] + t3 * c[3][1],
    )
}

fn solve_with_analytical_jacobian(
    c: Curve,
    seg: LineSegment,
    mut t0: f64,
    mut s0: f64,
    tolerance: f64,
    iter_limit: usize,
) -> Option<[f64; 2]> {
    let mut error = f64::INFINITY;
    let mut iter = 0;
    while error >= tolerance {
        if iter >= iter_limit {
            return None;
        }
        let bt = 1.0 - t0;
        let bt2 = bt * bt;
        let bt3 = bt2 * bt;
        let t0_2 = t0 * t0;
        let t0_3 = t0_2 * t0;
        let bezier_x =
            bt3 * c[0][0] + 3.0 * bt2 * t0 * c[1][0] + 3.0 * bt * t0_2 * c[2][0] + t0_3 * c[3][0];
        let bezier_y =
            bt3 * c[0][1] + 3.0 * bt2 * t0 * c[1][1] + 3.0 * bt * t0_2 * c[2][1] + t0_3 * c[3][1];
        let line_x = seg[0][0] + s0 * (seg[1][0] - seg[0][0]);
        let line_y = seg[0][1] + s0 * (seg[1][1] - seg[0][1]);
        let fx = bezier_x - line_x;
        let fy = bezier_y - line_y;
        error = fx.abs() + fy.abs();
        if error < tolerance {
            break;
        }
        let dfx_dt = -3.0 * bt2 * c[0][0] + 3.0 * bt2 * c[1][0]
            - 6.0 * bt * t0 * c[1][0]
            - 3.0 * t0_2 * c[2][0]
            + 6.0 * bt * t0 * c[2][0]
            + 3.0 * t0_2 * c[3][0];
        let dfy_dt = -3.0 * bt2 * c[0][1] + 3.0 * bt2 * c[1][1]
            - 6.0 * bt * t0 * c[1][1]
            - 3.0 * t0_2 * c[2][1]
            + 6.0 * bt * t0 * c[2][1]
            + 3.0 * t0_2 * c[3][1];
        let dfx_ds = -(seg[1][0] - seg[0][0]);
        let dfy_ds = -(seg[1][1] - seg[0][1]);
        let det = dfx_dt * dfy_ds - dfx_ds * dfy_dt;
        if det.abs() < 1e-12 {
            return None;
        }
        let inv_det = 1.0 / det;
        let dt = inv_det * (dfy_ds * -fx - dfx_ds * -fy);
        let ds = inv_det * (-dfy_dt * -fx + dfx_dt * -fy);
        t0 += dt;
        s0 += ds;
        iter += 1;
    }
    Some([t0, s0])
}

pub fn curve_intersect_line_segment(
    c: Curve,
    l: LineSegment,
    tolerance: Option<f64>,
    iter_limit: Option<usize>,
) -> Vec<Point> {
    let tol = tolerance.unwrap_or(1e-2);
    let limit = iter_limit.unwrap_or(4);
    for [t0, s0] in [[0.5, 0.0], [0.2, 0.0], [0.8, 0.0]] {
        if let Some([t, s]) = solve_with_analytical_jacobian(c, l, t0, s0, tol, limit) {
            if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s) {
                return vec![bezier_equation(c, t)];
            }
        }
    }
    Vec::new()
}

pub fn curve_closest_parameter(c: Curve, p: Point, tolerance: f64) -> f64 {
    let max_steps = 30usize;
    let mut min_d = f64::INFINITY;
    let mut closest_step = 0usize;
    for step in 0..=max_steps {
        let d = point_distance(p, bezier_equation(c, step as f64 / max_steps as f64));
        if d < min_d {
            min_d = d;
            closest_step = step;
        }
    }
    if !p[0].is_finite()
        || !p[1].is_finite()
        || c.iter().any(|pt| !pt[0].is_finite() || !pt[1].is_finite())
    {
        return 0.0;
    }
    let tol = if tolerance.is_finite() {
        tolerance.max(1e-9)
    } else {
        1e-4
    };
    let mut m = ((closest_step as isize - 1) as f64 / max_steps as f64).max(0.0);
    let mut n = ((closest_step + 1) as f64 / max_steps as f64).min(1.0);
    let mut k = closest_step as f64 / max_steps as f64;
    const MAX_SEARCH_ITERS: usize = 64;
    let mut iters = 0usize;
    while n - m > tol && iters < MAX_SEARCH_ITERS {
        k = (n + m) / 2.0;
        if point_distance(p, bezier_equation(c, k - tol))
            < point_distance(p, bezier_equation(c, k + tol))
        {
            n = k;
        } else {
            m = k;
        }
        iters += 1;
    }
    k
}

pub fn curve_closest_point(c: Curve, p: Point, tolerance: f64) -> Point {
    bezier_equation(c, curve_closest_parameter(c, p, tolerance))
}

pub fn curve_point_distance(c: Curve, p: Point, tolerance: f64) -> f64 {
    point_distance(p, curve_closest_point(c, p, tolerance))
}

pub fn curve_tangent(c: Curve, t: f64) -> [f64; 2] {
    let [p0, p1, p2, p3] = c;
    let omt = 1.0 - t;
    let omt2 = omt * omt;
    let t2 = t * t;
    vector(
        -3.0 * omt2 * p0[0] + 3.0 * omt2 * p1[0] - 6.0 * t * omt * p1[0] - 3.0 * t2 * p2[0]
            + 6.0 * t * omt * p2[0]
            + 3.0 * t2 * p3[0],
        -3.0 * omt2 * p0[1] + 3.0 * omt2 * p1[1] - 6.0 * t * omt * p1[1] - 3.0 * t2 * p2[1]
            + 6.0 * t * omt * p2[1]
            + 3.0 * t2 * p3[1],
    )
}

pub fn curve_catmull_rom_cubic_approx_points(points: &[Point], tension: f64) -> Vec<Curve> {
    if points.len() < 2 {
        return Vec::new();
    }
    let mut point_sets = Vec::with_capacity(points.len() - 1);
    for i in 0..points.len() - 1 {
        let p0 = points[i.saturating_sub(1)];
        let p1 = points[i];
        let p2 = points[(i + 1).min(points.len() - 1)];
        let p3 = points[(i + 2).min(points.len() - 1)];
        let t1 = [(p2[0] - p0[0]) * tension, (p2[1] - p0[1]) * tension];
        let t2 = [(p3[0] - p1[0]) * tension, (p3[1] - p1[1]) * tension];
        point_sets.push(curve(
            p1,
            point_from(p1[0] + t1[0] / 3.0, p1[1] + t1[1] / 3.0),
            point_from(p2[0] - t2[0] / 3.0, p2[1] - t2[1] / 3.0),
            p2,
        ));
    }
    point_sets
}

pub fn curve_offset_points(c: Curve, offset: f64, steps: usize) -> Vec<Point> {
    let mut out = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let pt = bezier_equation(c, t);
        let tan = vector_normalize(curve_tangent(c, t));
        let norm = vector_normal(tan);
        out.push(point_from_vector(vector_scale(norm, offset), pt));
    }
    out
}

pub fn curve_length(c: Curve) -> f64 {
    let z2 = 0.5;
    let mut sum = 0.0;
    for i in 0..24 {
        let t = z2 * LEGENDRE_GAUSS_N24_T[i] + z2;
        let dv = curve_tangent(c, t);
        let mag = (dv[0] * dv[0] + dv[1] * dv[1]).sqrt();
        sum += LEGENDRE_GAUSS_N24_C[i] * mag;
    }
    z2 * sum
}

pub fn curve_length_at_parameter(c: Curve, t: f64) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return curve_length(c);
    }
    let z1 = t / 2.0;
    let z2 = t / 2.0;
    let mut sum = 0.0;
    for i in 0..24 {
        let p = z1 * LEGENDRE_GAUSS_N24_T[i] + z2;
        let dv = curve_tangent(c, p);
        let mag = (dv[0] * dv[0] + dv[1] * dv[1]).sqrt();
        sum += LEGENDRE_GAUSS_N24_C[i] * mag;
    }
    z1 * sum
}

pub fn curve_point_at_length(c: Curve, percent: f64, total_length: Option<f64>) -> Point {
    if percent <= 0.0 {
        return bezier_equation(c, 0.0);
    }
    if percent >= 1.0 {
        return bezier_equation(c, 1.0);
    }
    let total_length = total_length.unwrap_or_else(|| curve_length(c));
    let target_length = total_length * percent;
    let mut t_min = 0.0;
    let mut t_max = 1.0;
    let mut t = percent;
    let tolerance = total_length * 0.0001;
    for _ in 0..20 {
        let current_length = curve_length_at_parameter(c, t);
        if (current_length - target_length).abs() < tolerance {
            break;
        }
        if current_length < target_length {
            t_min = t;
        } else {
            t_max = t;
        }
        t = (t_min + t_max) / 2.0;
    }
    bezier_equation(c, t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point::point_from;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn curve_closest_parameter_terminates_on_zero_tolerance() {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let c = curve(
                point_from(0.0, 0.0),
                point_from(10.0, 40.0),
                point_from(90.0, 40.0),
                point_from(100.0, 0.0),
            );
            let t = curve_closest_parameter(c, point_from(50.0, 20.0), 0.0);
            let _ = tx.send(t);
        });
        let t = rx
            .recv_timeout(Duration::from_millis(250))
            .expect("curve_closest_parameter hung when tolerance == 0.0");
        assert!((0.0..=1.0).contains(&t) && t.is_finite());
    }
}
