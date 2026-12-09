use std::f64::consts::PI;

use crate::point::{points_equal, Point};
use crate::utils::PRECISION;

pub fn polygon_from_points(points: &[Point]) -> Vec<Point> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut out = points.to_vec();
    if !polygon_is_closed(&out, PRECISION) {
        out.push(out[0]);
    }
    out
}

pub fn polygon_is_closed(polygon: &[Point], tolerance: f64) -> bool {
    if polygon.is_empty() {
        return false;
    }
    points_equal(polygon[0], polygon[polygon.len() - 1], tolerance)
}

pub fn polygon_includes_point(point: Point, polygon: &[Point]) -> bool {
    if polygon.is_empty() {
        return false;
    }
    let x = point[0];
    let y = point[1];
    let mut inside = false;
    let n = polygon.len();
    let mut j = n - 1;
    for i in 0..n {
        let xi = polygon[i][0];
        let yi = polygon[i][1];
        let xj = polygon[j][0];
        let yj = polygon[j][1];
        if ((yi > y && yj <= y) || (yi <= y && yj > y))
            && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

pub fn polygon_includes_point_non_zero(point: Point, polygon: &[Point]) -> bool {
    if polygon.is_empty() {
        return false;
    }
    let [x, y] = point;
    let mut winding_number = 0i32;
    for i in 0..polygon.len() {
        let j = (i + 1) % polygon.len();
        let [xi, yi] = polygon[i];
        let [xj, yj] = polygon[j];
        if yi <= y {
            if yj > y && (xj - xi) * (y - yi) - (x - xi) * (yj - yi) > 0.0 {
                winding_number += 1;
            }
        } else if yj <= y && (xj - xi) * (y - yi) - (x - xi) * (yj - yi) < 0.0 {
            winding_number -= 1;
        }
    }
    winding_number != 0
}

pub fn polygon_signed_area(polygon: &[Point], tolerance: f64) -> f64 {
    if polygon.len() < 3 {
        return 0.0;
    }
    let pts = if polygon_is_closed(polygon, tolerance) {
        &polygon[..polygon.len() - 1]
    } else {
        polygon
    };
    let mut sum = 0.0;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        sum += pts[j][0] * pts[i][1] - pts[i][0] * pts[j][1];
        j = i;
    }
    sum / 2.0
}

pub fn polygon_area(polygon: &[Point], tolerance: f64) -> f64 {
    polygon_signed_area(polygon, tolerance).abs()
}

pub fn convex_hull(points: &[Point]) -> Vec<Point> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| {
        if a[0] == b[0] {
            a[1].total_cmp(&b[1])
        } else {
            a[0].total_cmp(&b[0])
        }
    });
    let cross = |o: Point, a: Point, b: Point| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let half = |pts: &[Point]| -> Vec<Point> {
        let mut chain: Vec<Point> = Vec::new();
        for &p in pts {
            while chain.len() >= 2
                && cross(chain[chain.len() - 2], chain[chain.len() - 1], p) <= 0.0
            {
                chain.pop();
            }
            chain.push(p);
        }
        chain.pop();
        chain
    };
    let mut hull = half(&sorted);
    sorted.reverse();
    hull.extend(half(&sorted));
    if hull.len() >= 3 {
        hull
    } else {
        points.to_vec()
    }
}

pub fn simplify_convex_polygon(polygon: &[Point], angle_threshold: f64) -> Vec<Point> {
    if polygon.len() < 3 {
        return polygon.to_vec();
    }
    let n = polygon.len();
    let turn_at = |i: usize| -> f64 {
        let prev = polygon[(i + n - 1) % n];
        let curr = polygon[i];
        let next = polygon[(i + 1) % n];
        let in_angle = (curr[1] - prev[1]).atan2(curr[0] - prev[0]);
        let out_angle = (next[1] - curr[1]).atan2(next[0] - curr[0]);
        normalize_turn(out_angle - in_angle).abs()
    };
    let mut start = 0usize;
    let mut best_turn = turn_at(0);
    for i in 1..n {
        let t = turn_at(i);
        if t > best_turn {
            best_turn = t;
            start = i;
        }
    }
    let mut simplified = Vec::new();
    let mut accumulated = 0.0;
    for k in 0..n {
        let i = (start + k) % n;
        accumulated += turn_at(i);
        if accumulated >= angle_threshold {
            simplified.push(polygon[i]);
            accumulated = 0.0;
        }
    }
    if simplified.len() >= 3 {
        simplified
    } else {
        polygon.to_vec()
    }
}

fn normalize_turn(angle: f64) -> f64 {
    if !angle.is_finite() {
        return 0.0;
    }
    if (-PI..=PI).contains(&angle) {
        return angle;
    }
    (angle + PI).rem_euclid(2.0 * PI) - PI
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn normalize_turn_handles_large_or_non_finite_angles() {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let a = normalize_turn(1e18);
            let b = normalize_turn(f64::INFINITY);
            let _ = tx.send((a, b));
        });
        let (a, b) = rx
            .recv_timeout(Duration::from_millis(250))
            .expect("normalize_turn hung on huge/infinite angle");
        assert!(a.is_finite() && (-PI..=PI).contains(&a));
        assert!(b.is_finite());
    }
}
