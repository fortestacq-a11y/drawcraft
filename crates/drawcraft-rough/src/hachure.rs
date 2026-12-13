use std::cmp::Ordering;
use std::collections::VecDeque;

pub type Point2 = [f64; 2];

fn rotate_points(points: &mut [Point2], center: Point2, degrees: f64) {
    if points.is_empty() {
        return;
    }
    let [cx, cy] = center;
    let angle = degrees.to_radians();
    let (sin, cos) = angle.sin_cos();
    for p in points.iter_mut() {
        let [x, y] = *p;
        p[0] = ((x - cx) * cos) - ((y - cy) * sin) + cx;
        p[1] = ((x - cx) * sin) + ((y - cy) * cos) + cy;
    }
}

fn rotate_lines(lines: &mut [[Point2; 2]], center: Point2, degrees: f64) {
    let angle = degrees.to_radians();
    let (sin, cos) = angle.sin_cos();
    let [cx, cy] = center;
    for line in lines.iter_mut() {
        for p in line.iter_mut() {
            let [x, y] = *p;
            p[0] = ((x - cx) * cos) - ((y - cy) * sin) + cx;
            p[1] = ((x - cx) * sin) + ((y - cy) * cos) + cy;
        }
    }
}

/// Port of `hachure-fill`'s `hachureLines`.
pub fn hachure_lines(
    polygons: &[Vec<Point2>],
    hachure_gap: f64,
    hachure_angle: f64,
    hachure_step_offset: f64,
) -> Vec<[Point2; 2]> {
    if !hachure_gap.is_finite()
        || !hachure_angle.is_finite()
        || !hachure_step_offset.is_finite()
        || hachure_step_offset <= 0.0
    {
        return Vec::new();
    }
    let angle = hachure_angle;
    let gap = hachure_gap.max(0.1);
    let mut polygon_list = polygons.to_vec();
    let rotation_center = [0.0, 0.0];
    if angle != 0.0 {
        for polygon in &mut polygon_list {
            rotate_points(polygon, rotation_center, angle);
        }
    }
    let mut lines = straight_hachure_lines(&polygon_list, gap, hachure_step_offset);
    if angle != 0.0 {
        rotate_lines(&mut lines, rotation_center, -angle);
    }
    lines
}

fn straight_hachure_lines(
    polygons: &[Vec<Point2>],
    gap: f64,
    hachure_step_offset: f64,
) -> Vec<[Point2; 2]> {
    let mut vertex_array = Vec::new();
    for polygon in polygons {
        if polygon.is_empty() {
            continue;
        }
        let mut vertices = polygon.clone();
        if vertices[0] != vertices[vertices.len() - 1] {
            vertices.push(vertices[0]);
        }
        if vertices.len() > 2 {
            vertex_array.push(vertices);
        }
    }
    let mut lines = Vec::new();
    let gap = gap.max(0.1);
    struct Edge {
        ymin: f64,
        ymax: f64,
        x: f64,
        islope: f64,
    }
    let mut edges = Vec::new();
    for vertices in &vertex_array {
        for i in 0..vertices.len() - 1 {
            let p1 = vertices[i];
            let p2 = vertices[i + 1];
            if p1[1] != p2[1] {
                let ymin = p1[1].min(p2[1]);
                edges.push(Edge {
                    ymin,
                    ymax: p1[1].max(p2[1]),
                    x: if ymin == p1[1] { p1[0] } else { p2[0] },
                    islope: (p2[0] - p1[0]) / (p2[1] - p1[1]),
                });
            }
        }
    }
    edges.sort_by(|e1, e2| {
        e1.ymin
            .partial_cmp(&e2.ymin)
            .unwrap_or(Ordering::Equal)
            .then_with(|| e1.x.partial_cmp(&e2.x).unwrap_or(Ordering::Equal))
            .then_with(|| e1.ymax.partial_cmp(&e2.ymax).unwrap_or(Ordering::Equal))
    });
    if edges.is_empty() {
        return lines;
    }
    let mut pending: VecDeque<Edge> = edges.into_iter().collect();
    let mut active_edges: Vec<Edge> = Vec::new();
    let Some(first_pending) = pending.front() else {
        return lines;
    };
    if !hachure_step_offset.is_finite() || hachure_step_offset <= 0.0 {
        return lines;
    }
    const MAX_HACHURE_STEPS: usize = 50_000;
    const MAX_HACHURE_LINES: usize = 100_000;
    let mut y = first_pending.ymin;
    let mut iteration = 0usize;
    while (!active_edges.is_empty() || !pending.is_empty())
        && iteration < MAX_HACHURE_STEPS
        && lines.len() < MAX_HACHURE_LINES
        && y.is_finite()
    {
        while let Some(front) = pending.front() {
            if front.ymin > y {
                break;
            }
            if let Some(edge) = pending.pop_front() {
                active_edges.push(edge);
            }
        }
        active_edges.retain(|ae| ae.ymax > y);
        active_edges.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(Ordering::Equal));
        if ((hachure_step_offset != 1.0) || ((iteration as f64) % gap == 0.0))
            && active_edges.len() > 1
        {
            let mut i = 0;
            while i + 1 < active_edges.len() {
                let ce = &active_edges[i];
                let ne = &active_edges[i + 1];
                // JS Math.round(x) rounds half towards +inf; for typical coords round() matches,
                // wait: JS Math.round(-0.5) is -0, Rust (-0.5).round() is -1.0.
                // Match JS Math.round(x) = (x + 0.5).floor()!
                lines.push([[(ce.x + 0.5).floor(), y], [(ne.x + 0.5).floor(), y]]);
                i += 2;
            }
        }
        y += hachure_step_offset;
        for ae in &mut active_edges {
            ae.x += hachure_step_offset * ae.islope;
        }
        iteration += 1;
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn hachure_lines_terminates_on_huge_polygon_and_non_finite_gap() {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let poly = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 1e10], [0.0, 1e10]];
            let _ = hachure_lines(&[poly], 4.0, 0.0, 1.0);
            let _ = tx.send(());
        });
        rx.recv_timeout(Duration::from_millis(250))
            .expect("hachure_lines hung on 100 x 1e10 polygon");
    }
}
