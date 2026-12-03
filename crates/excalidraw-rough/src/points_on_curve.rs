use crate::path_data::{absolutize, normalize, parse_path};

pub type Point2 = [f64; 2];

#[inline]
fn distance(p1: Point2, p2: Point2) -> f64 {
    distance_sq(p1, p2).sqrt()
}

#[inline]
fn distance_sq(p1: Point2, p2: Point2) -> f64 {
    (p1[0] - p2[0]).powi(2) + (p1[1] - p2[1]).powi(2)
}

fn distance_to_segment_sq(p: Point2, v: Point2, w: Point2) -> f64 {
    let l2 = distance_sq(v, w);
    if l2 == 0.0 {
        return distance_sq(p, v);
    }
    let t = (((p[0] - v[0]) * (w[0] - v[0]) + (p[1] - v[1]) * (w[1] - v[1])) / l2).clamp(0.0, 1.0);
    distance_sq(p, lerp(v, w, t))
}

#[inline]
fn lerp(a: Point2, b: Point2, t: f64) -> Point2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn flatness(points: &[Point2], offset: usize) -> f64 {
    let p1 = points[offset];
    let p2 = points[offset + 1];
    let p3 = points[offset + 2];
    let p4 = points[offset + 3];
    let mut ux = 3.0 * p2[0] - 2.0 * p1[0] - p4[0];
    ux *= ux;
    let mut uy = 3.0 * p2[1] - 2.0 * p1[1] - p4[1];
    uy *= uy;
    let mut vx = 3.0 * p3[0] - 2.0 * p4[0] - p1[0];
    vx *= vx;
    let mut vy = 3.0 * p3[1] - 2.0 * p4[1] - p1[1];
    vy *= vy;
    if ux < vx {
        ux = vx;
    }
    if uy < vy {
        uy = vy;
    }
    ux + uy
}

fn get_points_on_bezier_curve_with_splitting(
    points: &[Point2],
    offset: usize,
    tolerance: f64,
    out_points: &mut Vec<Point2>,
) {
    if flatness(points, offset) < tolerance {
        let p0 = points[offset];
        if let Some(last) = out_points.last() {
            if distance(*last, p0) > 1.0 {
                out_points.push(p0);
            }
        } else {
            out_points.push(p0);
        }
        out_points.push(points[offset + 3]);
    } else {
        let t = 0.5;
        let p1 = points[offset];
        let p2 = points[offset + 1];
        let p3 = points[offset + 2];
        let p4 = points[offset + 3];
        let q1 = lerp(p1, p2, t);
        let q2 = lerp(p2, p3, t);
        let q3 = lerp(p3, p4, t);
        let r1 = lerp(q1, q2, t);
        let r2 = lerp(q2, q3, t);
        let red = lerp(r1, r2, t);
        get_points_on_bezier_curve_with_splitting(&[p1, q1, r1, red], 0, tolerance, out_points);
        get_points_on_bezier_curve_with_splitting(&[red, r2, q3, p4], 0, tolerance, out_points);
    }
}

pub fn simplify(points: &[Point2], distance: f64) -> Vec<Point2> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    simplify_points(points, 0, points.len(), distance, &mut out);
    out
}

fn simplify_points(
    points: &[Point2],
    start: usize,
    end: usize,
    epsilon: f64,
    out_points: &mut Vec<Point2>,
) {
    let s = points[start];
    let e = points[end - 1];
    let mut max_dist_sq = 0.0;
    let mut max_ndx = 1usize;
    for (i, p) in points.iter().enumerate().take(end - 1).skip(start + 1) {
        let dist_sq = distance_to_segment_sq(*p, s, e);
        if dist_sq > max_dist_sq {
            max_dist_sq = dist_sq;
            max_ndx = i;
        }
    }
    if max_dist_sq.sqrt() > epsilon {
        simplify_points(points, start, max_ndx + 1, epsilon, out_points);
        simplify_points(points, max_ndx, end, epsilon, out_points);
    } else {
        if out_points.is_empty() {
            out_points.push(s);
        }
        out_points.push(e);
    }
}

/// Port of `points-on-curve`'s `curveToBezier`.
pub fn curve_to_bezier(points_in: &[Point2], curve_tightness: f64) -> Vec<Point2> {
    let len = points_in.len();
    if len < 3 {
        return Vec::new();
    }
    let mut out = Vec::new();
    if len == 3 {
        out.push(points_in[0]);
        out.push(points_in[1]);
        out.push(points_in[2]);
        out.push(points_in[2]);
    } else {
        let mut points = Vec::with_capacity(len + 2);
        points.push(points_in[0]);
        points.push(points_in[0]);
        for i in 1..len {
            points.push(points_in[i]);
            if i == len - 1 {
                points.push(points_in[i]);
            }
        }
        let s = 1.0 - curve_tightness;
        out.push(points[0]);
        let mut i = 1usize;
        while i + 2 < points.len() {
            let v = points[i];
            let b1 = [
                v[0] + (s * points[i + 1][0] - s * points[i - 1][0]) / 6.0,
                v[1] + (s * points[i + 1][1] - s * points[i - 1][1]) / 6.0,
            ];
            let b2 = [
                points[i + 1][0] + (s * v[0] - s * points[i + 2][0]) / 6.0,
                points[i + 1][1] + (s * v[1] - s * points[i + 2][1]) / 6.0,
            ];
            let b3 = points[i + 1];
            out.push(b1);
            out.push(b2);
            out.push(b3);
            i += 1;
        }
    }
    out
}

/// Port of `points-on-curve`'s `pointsOnBezierCurves`.
pub fn points_on_bezier_curves(
    points: &[Point2],
    tolerance: f64,
    distance: Option<f64>,
) -> Vec<Point2> {
    let mut new_points = Vec::new();
    if points.len() < 4 {
        return new_points;
    }
    let num_segments = (points.len() - 1) / 3;
    for i in 0..num_segments {
        let offset = i * 3;
        get_points_on_bezier_curve_with_splitting(points, offset, tolerance, &mut new_points);
    }
    if let Some(d) = distance {
        if d > 0.0 {
            return simplify(&new_points, d);
        }
    }
    new_points
}

/// Port of `points-on-path`'s `pointsOnPath`.
pub fn points_on_path(path: &str, tolerance: f64, distance: Option<f64>) -> Vec<Vec<Point2>> {
    let segments = parse_path(path);
    let normalized = normalize(&absolutize(&segments));
    let mut sets: Vec<Vec<Point2>> = Vec::new();
    let mut current_points: Vec<Point2> = Vec::new();
    let mut start: Point2 = [0.0, 0.0];
    let mut pending_curve: Vec<Point2> = Vec::new();

    let append_pending_curve = |pending: &mut Vec<Point2>, curr: &mut Vec<Point2>| {
        if pending.len() >= 4 {
            curr.extend(points_on_bezier_curves(pending, tolerance, None));
        }
        pending.clear();
    };
    let append_pending_points =
        |pending: &mut Vec<Point2>, curr: &mut Vec<Point2>, sets: &mut Vec<Vec<Point2>>| {
            append_pending_curve(pending, curr);
            if !curr.is_empty() {
                sets.push(std::mem::take(curr));
            }
        };

    for seg in normalized {
        let d = &seg.data;
        match seg.key {
            'M' => {
                append_pending_points(&mut pending_curve, &mut current_points, &mut sets);
                start = [d[0], d[1]];
                current_points.push(start);
            }
            'L' => {
                append_pending_curve(&mut pending_curve, &mut current_points);
                current_points.push([d[0], d[1]]);
            }
            'C' => {
                if pending_curve.is_empty() {
                    let last = current_points.last().copied().unwrap_or(start);
                    pending_curve.push(last);
                }
                pending_curve.push([d[0], d[1]]);
                pending_curve.push([d[2], d[3]]);
                pending_curve.push([d[4], d[5]]);
            }
            'Z' => {
                append_pending_curve(&mut pending_curve, &mut current_points);
                current_points.push(start);
            }
            _ => {}
        }
    }
    append_pending_points(&mut pending_curve, &mut current_points, &mut sets);
    let Some(dist) = distance else {
        return sets;
    };
    if dist == 0.0 {
        return sets;
    }
    let mut out = Vec::new();
    for set in sets {
        let simplified = simplify(&set, dist);
        if !simplified.is_empty() {
            out.push(simplified);
        }
    }
    out
}
