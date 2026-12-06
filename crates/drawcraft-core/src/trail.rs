//! Pure-Rust laser pointer and trail decay utilities
//! plus `easeOut` and DrawCraft's `LaserTrails` / `EraserTrail` decay curve parameters.

use std::f64::consts::PI;

pub const DEFAULT_LASER_COLOR: &str = "#ff0000";
pub const LASER_SIZE: f64 = 2.0;
pub const LASER_STREAMLINE: f64 = 0.4;
pub const LASER_DECAY_TIME_MS: f64 = 1000.0;
pub const LASER_DECAY_LENGTH: f64 = 50.0;

pub const ERASER_SIZE: f64 = 5.0;
pub const ERASER_STREAMLINE: f64 = 0.2;
pub const ERASER_DECAY_TIME_MS: f64 = 200.0;
pub const ERASER_DECAY_LENGTH: f64 = 10.0;

/// Point `[x, y, timestamp_ms_or_pressure]` for pointer trails.
pub type TrailPoint = [f64; 3];

#[inline]
pub fn ease_out(k: f64) -> f64 {
    1.0 - (1.0 - k).powi(4)
}

#[inline]
fn add(a: TrailPoint, b: TrailPoint) -> TrailPoint {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn sub(a: TrailPoint, b: TrailPoint) -> TrailPoint {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn smul(p: TrailPoint, s: f64) -> TrailPoint {
    [p[0] * s, p[1] * s, p[2] * s]
}

#[inline]
fn mag(p: TrailPoint) -> f64 {
    p[0].hypot(p[1])
}

#[inline]
fn dist(a: TrailPoint, b: TrailPoint) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

#[inline]
fn norm(p: TrailPoint) -> TrailPoint {
    let m = mag(p);
    [p[0] / m, p[1] / m, p[2]]
}

#[inline]
fn rot(p: TrailPoint, rad: f64) -> TrailPoint {
    let (s, c) = rad.sin_cos();
    [c * p[0] - s * p[1], s * p[0] + c * p[1], p[2]]
}

#[inline]
fn plerp(a: TrailPoint, b: TrailPoint, t: f64) -> TrailPoint {
    add(a, smul(sub(b, a), t))
}

#[inline]
fn angle(p: TrailPoint, p1: TrailPoint, p2: TrailPoint) -> f64 {
    (p2[1] - p[1]).atan2(p2[0] - p[0]) - (p1[1] - p[1]).atan2(p1[0] - p[0])
}

#[inline]
fn norm_angle(a: f64) -> f64 {
    a.sin().atan2(a.cos())
}

fn run_length(ps: &[TrailPoint]) -> f64 {
    if ps.len() < 2 {
        return 0.0;
    }
    let mut len = 0.0;
    for w in ps.windows(2) {
        len += dist(w[0], w[1]);
    }
    // Matches packages/laser-pointer/src/math.ts:76
    len += dist(ps[ps.len() - 2], ps[ps.len() - 1]);
    len
}

fn distance_point_to_segment(p3: TrailPoint, p1: TrailPoint, p2: TrailPoint) -> f64 {
    let s_mag = dist(p1, p2);
    if s_mag == 0.0 {
        return dist(p3, p1);
    }
    let u = (((p3[0] - p1[0]) * (p2[0] - p1[0]) + (p3[1] - p1[1]) * (p2[1] - p1[1]))
        / (s_mag * s_mag))
        .clamp(0.0, 1.0);
    let pi = [
        p1[0] + u * (p2[0] - p1[0]),
        p1[1] + u * (p2[1] - p1[1]),
        p3[2],
    ];
    dist(pi, p3)
}

pub fn douglas_peucker(points: &[TrailPoint], epsilon: f64) -> Vec<TrailPoint> {
    if epsilon == 0.0 || points.len() <= 2 {
        return points.to_vec();
    }
    let first = points[0];
    let last = points[points.len() - 1];
    let mut max_distance = 0.0;
    let mut max_index = None;
    for (idx, &pt) in points.iter().enumerate() {
        let d = distance_point_to_segment(pt, first, last);
        if d > max_distance {
            max_distance = d;
            max_index = Some(idx);
        }
    }
    if let Some(idx) = max_index.filter(|_| max_distance >= epsilon) {
        let left_in: Vec<TrailPoint> = points[..=idx].to_vec();
        let right_in: Vec<TrailPoint> = points[idx..].to_vec();
        let left = douglas_peucker(&left_in, epsilon);
        let right = douglas_peucker(&right_in, epsilon);
        let mut out = Vec::with_capacity(left.len() + right.len());
        if !left.is_empty() {
            out.extend_from_slice(&left[..left.len() - 1]);
        }
        out.push(points[idx]);
        if right.len() > 1 {
            out.extend_from_slice(&right[1..]);
        }
        out
    } else {
        vec![first, last]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LaserPointerConfig {
    pub size: f64,
    pub streamline: f64,
    pub simplify: f64,
    pub keep_head: bool,
    pub decay_time_ms: f64,
    pub decay_length: f64,
}

impl LaserPointerConfig {
    pub fn laser(keep_head: bool) -> Self {
        Self {
            size: LASER_SIZE,
            streamline: LASER_STREAMLINE,
            simplify: 0.0,
            keep_head,
            decay_time_ms: LASER_DECAY_TIME_MS,
            decay_length: LASER_DECAY_LENGTH,
        }
    }

    pub fn eraser(keep_head: bool) -> Self {
        Self {
            size: ERASER_SIZE,
            streamline: ERASER_STREAMLINE,
            simplify: 0.1,
            keep_head,
            decay_time_ms: ERASER_DECAY_TIME_MS,
            decay_length: ERASER_DECAY_LENGTH,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LaserPointerTrail {
    pub config: LaserPointerConfig,
    pub original_points: Vec<TrailPoint>,
    stable_points: Vec<TrailPoint>,
    tail_points: Vec<TrailPoint>,
    is_fresh: bool,
}

impl LaserPointerTrail {
    const CORNER_DETECTION_MAX_ANGLE: f64 = 75.0;
    const MAX_TAIL_LENGTH: f64 = 50.0;

    pub fn new(config: LaserPointerConfig) -> Self {
        Self {
            config,
            original_points: Vec::new(),
            stable_points: Vec::new(),
            tail_points: Vec::new(),
            is_fresh: true,
        }
    }

    fn last_point(&self) -> TrailPoint {
        self.tail_points
            .last()
            .copied()
            .unwrap_or_else(|| self.stable_points[self.stable_points.len() - 1])
    }

    pub fn add_point(&mut self, point: TrailPoint) {
        if let Some(&last) = self.original_points.last() {
            if last[0] == point[0] && last[1] == point[1] {
                return;
            }
        }
        self.original_points.push(point);

        if self.is_fresh {
            self.is_fresh = false;
            self.stable_points.push(point);
            return;
        }

        let smoothed = if self.config.streamline > 0.0 {
            plerp(self.last_point(), point, 1.0 - self.config.streamline)
        } else {
            point
        };
        self.tail_points.push(smoothed);

        if run_length(&self.tail_points) > Self::MAX_TAIL_LENGTH {
            self.stabilize_tail();
        }
    }

    pub fn close(&mut self) {
        self.stabilize_tail();
        self.config.keep_head = false;
    }

    fn stabilize_tail(&mut self) {
        self.stable_points.append(&mut self.tail_points);
    }

    fn size_at(
        &self,
        size_override: Option<f64>,
        pressure: f64,
        index: usize,
        total_length: usize,
        now_ms: f64,
    ) -> f64 {
        let base = size_override.unwrap_or(self.config.size);
        let t = (1.0 - (now_ms - pressure) / self.config.decay_time_ms).max(0.0);
        let l = (self.config.decay_length
            - self.config.decay_length.min((total_length - index) as f64))
            / self.config.decay_length;
        base * ease_out(l).min(ease_out(t))
    }

    /// Computes closed outline polygon points in the same coordinate space as the added points.
    /// `size_override` mirrors `options.size / zoom` from `AnimatedTrail`.
    pub fn stroke_outline(&self, size_override: Option<f64>, now_ms: f64) -> Vec<TrailPoint> {
        if self.is_fresh {
            return Vec::new();
        }
        let mut points = Vec::with_capacity(self.stable_points.len() + self.tail_points.len());
        points.extend_from_slice(&self.stable_points);
        points.extend_from_slice(&self.tail_points);

        let len = points.len();
        if len == 0 {
            return Vec::new();
        }

        if len == 1 {
            let c = points[0];
            let size = self.size_at(size_override, c[2], 0, len, now_ms);
            if size < 0.5 {
                return Vec::new();
            }
            let mut ps = Vec::new();
            let mut theta = 0.0;
            while theta <= PI * 2.0 {
                ps.push(add(c, smul(rot([1.0, 0.0, 0.0], theta), size)));
                theta += PI / 16.0;
            }
            ps.push(add(c, smul([1.0, 0.0, 0.0], size)));
            return ps;
        }

        if len == 2 {
            let c = points[0];
            let n = points[1];
            let c_size = self.size_at(size_override, c[2], 0, len, now_ms);
            let n_size = self.size_at(size_override, n[2], 0, len, now_ms);
            if c_size < 0.5 || n_size < 0.5 {
                return Vec::new();
            }
            let mut ps = Vec::new();
            let p_angle = angle(c, [c[0], c[1] - 100.0, c[2]], n);
            let mut theta = p_angle;
            while theta <= PI + p_angle {
                ps.push(add(c, smul(rot([1.0, 0.0, 0.0], theta), c_size)));
                theta += PI / 16.0;
            }
            let mut theta2 = PI + p_angle;
            while theta2 <= PI * 2.0 + p_angle {
                ps.push(add(n, smul(rot([1.0, 0.0, 0.0], theta2), n_size)));
                theta2 += PI / 16.0;
            }
            ps.push(ps[0]);
            return ps;
        }

        let mut forward_points = Vec::new();
        let mut backward_points = Vec::new();
        let mut prev_speed = 0.0;
        let mut visible_start_index = 0usize;
        let mut running_length = 0.0;

        for i in 1..(len - 1) {
            let p = points[i - 1];
            let c = points[i];
            let n = points[i + 1];
            let d = dist(p, c);
            running_length += d;
            let _ = running_length;
            let speed = prev_speed + (d - prev_speed) * 0.2;
            let c_size = self.size_at(size_override, c[2], i, len, now_ms);
            if c_size == 0.0 {
                visible_start_index = i + 1;
                continue;
            }
            let raw_pc = sub(p, c);
            let raw_nc = sub(n, c);
            if mag(raw_pc) < 1e-9 || mag(raw_nc) < 1e-9 {
                prev_speed = speed;
                continue;
            }
            let dir_pc = norm(raw_pc);
            let dir_nc = norm(raw_nc);
            let p1dir_pc = rot(dir_pc, PI / 2.0);
            let p2dir_pc = rot(dir_pc, -PI / 2.0);
            let p1dir_nc = rot(dir_nc, PI / 2.0);
            let p2dir_nc = rot(dir_nc, -PI / 2.0);

            let p1_pc = add(c, smul(p1dir_pc, c_size));
            let p2_pc = add(c, smul(p2dir_pc, c_size));
            let p1_nc = add(c, smul(p1dir_nc, c_size));
            let p2_nc = add(c, smul(p2dir_nc, c_size));

            let ftdir = add(p1dir_pc, p2dir_nc);
            let btdir = add(p2dir_pc, p1dir_nc);

            let pa_pc = add(
                c,
                smul(
                    if mag(ftdir) == 0.0 {
                        dir_pc
                    } else {
                        norm(ftdir)
                    },
                    c_size,
                ),
            );
            let pa_nc = add(
                c,
                smul(
                    if mag(btdir) == 0.0 {
                        dir_nc
                    } else {
                        norm(btdir)
                    },
                    c_size,
                ),
            );

            let c_angle = norm_angle(angle(c, p, n));
            let corner_variance = if speed > 35.0 { 0.5 } else { 1.0 };
            let d_angle = (Self::CORNER_DETECTION_MAX_ANGLE / 180.0) * PI * corner_variance;

            if c_angle.abs() < d_angle {
                let t_angle = norm_angle(PI - c_angle).abs();
                if t_angle == 0.0 {
                    continue;
                }
                if c_angle < 0.0 {
                    backward_points.push(p2_pc);
                    backward_points.push(pa_nc);
                    let mut theta = 0.0;
                    while theta <= t_angle {
                        forward_points.push(add(c, rot(smul(p1dir_pc, c_size), theta)));
                        theta += t_angle / 4.0;
                    }
                    let mut theta2 = t_angle;
                    while theta2 >= 0.0 {
                        backward_points.push(add(c, rot(smul(p1dir_pc, c_size), theta2)));
                        theta2 -= t_angle / 4.0;
                    }
                    backward_points.push(pa_nc);
                    backward_points.push(p1_nc);
                } else {
                    forward_points.push(p1_pc);
                    forward_points.push(pa_pc);
                    let mut theta = 0.0;
                    while theta <= t_angle {
                        backward_points.push(add(c, rot(smul(p1dir_pc, -c_size), -theta)));
                        theta += t_angle / 4.0;
                    }
                    let mut theta2 = t_angle;
                    while theta2 >= 0.0 {
                        forward_points.push(add(c, rot(smul(p1dir_pc, -c_size), -theta2)));
                        theta2 -= t_angle / 4.0;
                    }
                    forward_points.push(pa_pc);
                    forward_points.push(p2_nc);
                }
            } else {
                forward_points.push(pa_pc);
                backward_points.push(pa_nc);
            }
            prev_speed = speed;
        }

        if visible_start_index >= len - 2 {
            if self.config.keep_head {
                let c = points[len - 1];
                let head_size = size_override.unwrap_or(self.config.size);
                let mut ps = Vec::new();
                let mut theta = 0.0;
                while theta <= PI * 2.0 {
                    ps.push(add(c, smul(rot([1.0, 0.0, 0.0], theta), head_size)));
                    theta += PI / 16.0;
                }
                ps.push(add(c, smul([1.0, 0.0, 0.0], head_size)));
                return ps;
            }
            return Vec::new();
        }

        let first = points[visible_start_index];
        let second = points[visible_start_index + 1];
        let penultimate = points[len - 2];
        let ultimate = points[len - 1];

        let raw_fs = sub(second, first);
        let raw_pu = sub(penultimate, ultimate);
        if mag(raw_fs) < 1e-9 || mag(raw_pu) < 1e-9 {
            return Vec::new();
        }
        let dir_fs = norm(raw_fs);
        let dir_pu = norm(raw_pu);
        let ppdir_fs = rot(dir_fs, -PI / 2.0);
        let ppdir_pu = rot(dir_pu, PI / 2.0);

        let start_cap_size = self.size_at(size_override, first[2], 0, len, now_ms);
        let mut start_cap = Vec::new();
        let end_cap_size = if self.config.keep_head {
            size_override.unwrap_or(self.config.size)
        } else {
            self.size_at(size_override, penultimate[2], len - 2, len, now_ms)
        };
        let mut end_cap = Vec::new();

        if start_cap_size > 0.1 {
            let mut theta = 0.0;
            while theta <= PI {
                start_cap.insert(0, add(first, rot(smul(ppdir_fs, start_cap_size), -theta)));
                theta += PI / 16.0;
            }
            start_cap.insert(0, add(first, smul(ppdir_fs, -start_cap_size)));
        } else {
            start_cap.push(first);
        }

        let mut theta = 0.0;
        while theta <= PI * 3.0 {
            end_cap.push(add(ultimate, rot(smul(ppdir_pu, -end_cap_size), -theta)));
            theta += PI / 16.0;
        }
        end_cap.reverse();
        backward_points.reverse();

        let mut outline = Vec::with_capacity(
            start_cap.len() + forward_points.len() + end_cap.len() + backward_points.len() + 1,
        );
        outline.extend(start_cap.iter().copied());
        outline.extend(forward_points);
        outline.extend(end_cap);
        outline.extend(backward_points);
        if let Some(&first_cap) = start_cap.first() {
            outline.push(first_cap);
        }

        if self.config.simplify > 0.0 {
            douglas_peucker(&outline, self.config.simplify)
        } else {
            outline
        }
    }
}
