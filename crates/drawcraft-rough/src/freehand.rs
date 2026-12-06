use std::f64::consts::PI;

const RATE_OF_PRESSURE_CHANGE: f64 = 0.275;
const FIXED_PI: f64 = PI + 0.0001;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FreehandInputPoint {
    pub x: f64,
    pub y: f64,
    pub pressure: Option<f64>,
}

impl From<[f64; 2]> for FreehandInputPoint {
    fn from(p: [f64; 2]) -> Self {
        Self {
            x: p[0],
            y: p[1],
            pressure: None,
        }
    }
}

impl From<[f64; 3]> for FreehandInputPoint {
    fn from(p: [f64; 3]) -> Self {
        Self {
            x: p[0],
            y: p[1],
            pressure: Some(p[2]),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FreehandStrokePoint {
    pub point: [f64; 2],
    pub pressure: f64,
    pub distance: f64,
    pub vector: [f64; 2],
    pub running_length: f64,
}

#[derive(Clone, Copy, Debug)]
pub enum TaperOption {
    Bool(bool),
    Length(f64),
}

impl Default for TaperOption {
    fn default() -> Self {
        Self::Bool(false)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum EasingFn {
    Linear,
    EaseOutSine,
    StartCapDefault,
    EndCapDefault,
    Custom(fn(f64) -> f64),
}

impl EasingFn {
    #[inline]
    pub fn eval(self, t: f64) -> f64 {
        match self {
            Self::Linear => t,
            Self::EaseOutSine => (t * PI / 2.0).sin(),
            Self::StartCapDefault => t * (2.0 - t),
            Self::EndCapDefault => {
                let r = t - 1.0;
                r * r * r + 1.0
            }
            Self::Custom(f) => f(t),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CapOptions {
    pub cap: bool,
    pub taper: TaperOption,
    pub easing: EasingFn,
}

#[derive(Clone, Copy, Debug)]
pub struct StrokeOptions {
    pub size: f64,
    pub thinning: f64,
    pub smoothing: f64,
    pub streamline: f64,
    pub easing: EasingFn,
    pub simulate_pressure: bool,
    pub start: CapOptions,
    pub end: CapOptions,
    pub last: bool,
}

impl Default for StrokeOptions {
    fn default() -> Self {
        Self {
            size: 16.0,
            thinning: 0.5,
            smoothing: 0.5,
            streamline: 0.5,
            easing: EasingFn::Linear,
            simulate_pressure: true,
            start: CapOptions {
                cap: true,
                taper: TaperOption::Bool(false),
                easing: EasingFn::StartCapDefault,
            },
            end: CapOptions {
                cap: true,
                taper: TaperOption::Bool(false),
                easing: EasingFn::EndCapDefault,
            },
            last: false,
        }
    }
}

#[inline]
fn get_stroke_radius(size: f64, thinning: f64, pressure: f64, easing: EasingFn) -> f64 {
    size * easing.eval(0.5 - thinning * (0.5 - pressure))
}

#[inline]
fn neg(a: [f64; 2]) -> [f64; 2] {
    [-a[0], -a[1]]
}

#[inline]
fn add(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

#[inline]
fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

#[inline]
fn mul(a: [f64; 2], n: f64) -> [f64; 2] {
    [a[0] * n, a[1] * n]
}

#[inline]
fn div(a: [f64; 2], n: f64) -> [f64; 2] {
    [a[0] / n, a[1] / n]
}

#[inline]
fn per(a: [f64; 2]) -> [f64; 2] {
    [a[1], -a[0]]
}

#[inline]
fn dpr(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

#[inline]
fn is_equal(a: [f64; 2], b: [f64; 2]) -> bool {
    a[0] == b[0] && a[1] == b[1]
}

#[inline]
fn len(a: [f64; 2]) -> f64 {
    a[0].hypot(a[1])
}

#[inline]
fn len2(a: [f64; 2]) -> f64 {
    a[0] * a[0] + a[1] * a[1]
}

#[inline]
fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    len2(sub(a, b))
}

#[inline]
fn uni(a: [f64; 2]) -> [f64; 2] {
    div(a, len(a))
}

#[inline]
fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[1] - b[1]).hypot(a[0] - b[0])
}

#[inline]
fn rot_around(a: [f64; 2], c: [f64; 2], r: f64) -> [f64; 2] {
    let s = r.sin();
    let cos = r.cos();
    let px = a[0] - c[0];
    let py = a[1] - c[1];
    let nx = px * cos - py * s;
    let ny = px * s + py * cos;
    [nx + c[0], ny + c[1]]
}

#[inline]
fn lrp(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    add(a, mul(sub(b, a), t))
}

#[inline]
fn mul_v(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    add(a, mul(b, t))
}

/// Port of `getStrokePoints` from `perfect-freehand`.
pub fn get_stroke_points(
    points: &[FreehandInputPoint],
    options: StrokeOptions,
) -> Vec<FreehandStrokePoint> {
    if points.is_empty() {
        return Vec::new();
    }

    let t = 0.15 + (1.0 - options.streamline) * 0.85;
    let mut pts: Vec<FreehandInputPoint> = points.to_vec();

    if pts.len() == 2 {
        let last = pts[1];
        pts.pop();
        let p0 = [pts[0].x, pts[0].y];
        let p1 = [last.x, last.y];
        for i in 1..5 {
            let q = lrp(p0, p1, i as f64 / 4.0);
            pts.push(FreehandInputPoint {
                x: q[0],
                y: q[1],
                pressure: None,
            });
        }
    }

    if pts.len() == 1 {
        let first = pts[0];
        pts.push(FreehandInputPoint {
            x: first.x + 1.0,
            y: first.y + 1.0,
            pressure: first.pressure,
        });
    }

    let first_pressure = pts[0].pressure.filter(|&p| p >= 0.0).unwrap_or(0.25);

    let mut stroke_points = vec![FreehandStrokePoint {
        point: [pts[0].x, pts[0].y],
        pressure: first_pressure,
        vector: [1.0, 1.0],
        distance: 0.0,
        running_length: 0.0,
    }];

    let mut has_reached_minimum_length = false;
    let mut running_length = 0.0;
    let mut prev = stroke_points[0];
    let max = pts.len() - 1;

    for (i, item) in pts.iter().enumerate().skip(1) {
        let point = if options.last && i == max {
            [item.x, item.y]
        } else {
            lrp(prev.point, [item.x, item.y], t)
        };

        if is_equal(prev.point, point) {
            continue;
        }

        let distance = dist(point, prev.point);
        running_length += distance;

        if i < max && !has_reached_minimum_length {
            if running_length < options.size {
                continue;
            }
            has_reached_minimum_length = true;
        }

        prev = FreehandStrokePoint {
            point,
            pressure: item.pressure.filter(|&p| p >= 0.0).unwrap_or(0.5),
            vector: uni(sub(prev.point, point)),
            distance,
            running_length,
        };

        stroke_points.push(prev);
    }

    stroke_points[0].vector = stroke_points.get(1).map(|p| p.vector).unwrap_or([0.0, 0.0]);

    stroke_points
}

/// Port of `getStrokeOutlinePoints` from `perfect-freehand`.
pub fn get_stroke_outline_points(
    points: &[FreehandStrokePoint],
    options: StrokeOptions,
) -> Vec<[f64; 2]> {
    let Some(last_pt_ref) = points.last() else {
        return Vec::new();
    };
    if options.size <= 0.0 {
        return Vec::new();
    }

    let total_length = last_pt_ref.running_length;

    let taper_start = match options.start.taper {
        TaperOption::Bool(false) => 0.0,
        TaperOption::Bool(true) => options.size.max(total_length),
        TaperOption::Length(v) => v,
    };

    let taper_end = match options.end.taper {
        TaperOption::Bool(false) => 0.0,
        TaperOption::Bool(true) => options.size.max(total_length),
        TaperOption::Length(v) => v,
    };

    let min_distance = (options.size * options.smoothing).powi(2);

    let mut left_pts: Vec<[f64; 2]> = Vec::new();
    let mut right_pts: Vec<[f64; 2]> = Vec::new();

    let mut prev_pressure = points
        .iter()
        .take(10)
        .fold(points[0].pressure, |acc, curr| {
            let mut pressure = curr.pressure;
            if options.simulate_pressure {
                let sp = (curr.distance / options.size).min(1.0);
                let rp = (1.0 - sp).min(1.0);
                pressure = (acc + (rp - acc) * (sp * RATE_OF_PRESSURE_CHANGE)).min(1.0);
            }
            (acc + pressure) / 2.0
        });

    let mut radius = get_stroke_radius(
        options.size,
        options.thinning,
        last_pt_ref.pressure,
        options.easing,
    );
    let mut first_radius: Option<f64> = None;

    let mut prev_vector = points[0].vector;
    let mut pl = points[0].point;
    let mut pr = pl;
    let mut tl = pl;
    let mut tr = pr;
    let mut is_sharp_corner = false;

    for (i, pt) in points.iter().enumerate() {
        let mut pressure = pt.pressure;
        let curr = pt.point;
        let vector = pt.vector;
        let distance = pt.distance;
        let running_length = pt.running_length;

        if i < points.len() - 1 && total_length - running_length < 3.0 {
            continue;
        }

        if options.thinning != 0.0 {
            if options.simulate_pressure {
                let sp = (distance / options.size).min(1.0);
                let rp = (1.0 - sp).min(1.0);
                pressure = (prev_pressure + (rp - prev_pressure) * (sp * RATE_OF_PRESSURE_CHANGE))
                    .min(1.0);
            }
            radius = get_stroke_radius(options.size, options.thinning, pressure, options.easing);
        } else {
            radius = options.size / 2.0;
        }

        if first_radius.is_none() {
            first_radius = Some(radius);
        }

        let ts = if running_length < taper_start {
            options.start.easing.eval(running_length / taper_start)
        } else {
            1.0
        };
        let te = if total_length - running_length < taper_end {
            options
                .end
                .easing
                .eval((total_length - running_length) / taper_end)
        } else {
            1.0
        };

        radius = (radius * ts.min(te)).max(0.01);

        let next_vector = if i < points.len() - 1 {
            points[i + 1].vector
        } else {
            vector
        };
        let next_dpr = if i < points.len() - 1 {
            dpr(vector, next_vector)
        } else {
            1.0
        };
        let prev_dpr = dpr(vector, prev_vector);

        let is_prev_point_sharp_corner = prev_dpr < 0.0 && !is_sharp_corner;
        let is_next_point_sharp_corner = next_dpr < 0.0;

        if is_prev_point_sharp_corner || is_next_point_sharp_corner {
            let offset = mul(per(prev_vector), radius);
            let step = 1.0 / 13.0;
            let mut t = 0.0;
            while t <= 1.0 {
                tl = rot_around(sub(curr, offset), curr, FIXED_PI * t);
                left_pts.push(tl);
                tr = rot_around(add(curr, offset), curr, FIXED_PI * -t);
                right_pts.push(tr);
                t += step;
            }
            pl = tl;
            pr = tr;
            if is_next_point_sharp_corner {
                is_sharp_corner = true;
            }
            continue;
        }

        is_sharp_corner = false;

        if i == points.len() - 1 {
            let offset = mul(per(vector), radius);
            left_pts.push(sub(curr, offset));
            right_pts.push(add(curr, offset));
            continue;
        }

        let offset = mul(per(lrp(next_vector, vector, next_dpr)), radius);
        tl = sub(curr, offset);
        if i <= 1 || dist2(pl, tl) > min_distance {
            left_pts.push(tl);
            pl = tl;
        }
        tr = add(curr, offset);
        if i <= 1 || dist2(pr, tr) > min_distance {
            right_pts.push(tr);
            pr = tr;
        }

        prev_pressure = pressure;
        prev_vector = vector;
    }

    let first_point = points[0].point;
    let last_point = if points.len() > 1 {
        points[points.len() - 1].point
    } else {
        add(points[0].point, [1.0, 1.0])
    };

    let mut start_cap: Vec<[f64; 2]> = Vec::new();
    let mut end_cap: Vec<[f64; 2]> = Vec::new();

    if points.len() == 1 {
        if !(taper_start != 0.0 || taper_end != 0.0) || options.last {
            let start = mul_v(
                first_point,
                uni(per(sub(first_point, last_point))),
                -(first_radius.unwrap_or(radius)),
            );
            let mut dot_pts = Vec::new();
            let step = 1.0 / 13.0;
            let mut t = step;
            while t <= 1.0 {
                dot_pts.push(rot_around(start, first_point, FIXED_PI * 2.0 * t));
                t += step;
            }
            return dot_pts;
        }
    } else {
        if !(taper_start != 0.0 || (taper_end != 0.0 && points.len() == 1)) {
            if options.start.cap {
                let step = 1.0 / 13.0;
                let mut t = step;
                while t <= 1.0 {
                    start_cap.push(rot_around(right_pts[0], first_point, FIXED_PI * t));
                    t += step;
                }
            } else {
                let corners_vec = sub(left_pts[0], right_pts[0]);
                let offset_a = mul(corners_vec, 0.5);
                let offset_b = mul(corners_vec, 0.51);
                start_cap.push(sub(first_point, offset_a));
                start_cap.push(sub(first_point, offset_b));
                start_cap.push(add(first_point, offset_b));
                start_cap.push(add(first_point, offset_a));
            }
        }

        let direction = per(neg(last_pt_ref.vector));
        if taper_end != 0.0 || (taper_start != 0.0 && points.len() == 1) {
            end_cap.push(last_point);
        } else if options.end.cap {
            let start = mul_v(last_point, direction, radius);
            let step = 1.0 / 29.0;
            let mut t = step;
            while t < 1.0 {
                end_cap.push(rot_around(start, last_point, FIXED_PI * 3.0 * t));
                t += step;
            }
        } else {
            end_cap.push(add(last_point, mul(direction, radius)));
            end_cap.push(add(last_point, mul(direction, radius * 0.99)));
            end_cap.push(sub(last_point, mul(direction, radius * 0.99)));
            end_cap.push(sub(last_point, mul(direction, radius)));
        }
    }

    right_pts.reverse();
    let mut result =
        Vec::with_capacity(left_pts.len() + end_cap.len() + right_pts.len() + start_cap.len());
    result.extend(left_pts);
    result.extend(end_cap);
    result.extend(right_pts);
    result.extend(start_cap);
    result
}

/// Port of `getStroke` from `perfect-freehand`.
pub fn get_stroke(points: &[FreehandInputPoint], options: StrokeOptions) -> Vec<[f64; 2]> {
    get_stroke_outline_points(&get_stroke_points(points, options), options)
}
