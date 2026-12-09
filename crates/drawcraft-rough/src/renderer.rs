use std::f64::consts::PI;

use crate::hachure::hachure_lines;
use crate::options::{FillStyle, Op, OpSet, OpSetKind, RoughOptions};
use crate::path_data::{absolutize, normalize, parse_path};
use crate::random::Random;

pub type Point2 = [f64; 2];

pub struct RoughContext {
    pub o: RoughOptions,
    rng: Option<Random>,
}

impl RoughContext {
    pub fn new(o: RoughOptions) -> Self {
        Self { o, rng: None }
    }

    pub fn random(&mut self) -> f64 {
        self.rng
            .get_or_insert_with(|| Random::new(self.o.seed))
            .next()
    }

    pub fn clone_alter_seed(&self) -> Self {
        let mut o = self.o.clone();
        if o.seed != 0 {
            o.seed = o.seed.wrapping_add(1);
        }
        Self { o, rng: None }
    }

    #[inline]
    pub fn offset(&mut self, min: f64, max: f64, roughness_gain: f64) -> f64 {
        self.o.roughness * roughness_gain * (self.random() * (max - min) + min)
    }

    #[inline]
    pub fn offset_opt(&mut self, x: f64, roughness_gain: f64) -> f64 {
        self.offset(-x, x, roughness_gain)
    }

    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64) -> OpSet {
        OpSet {
            kind: OpSetKind::Path,
            ops: self.double_line(x1, y1, x2, y2, false),
        }
    }

    pub fn linear_path(&mut self, points: &[Point2], close: bool) -> OpSet {
        let len = points.len();
        if len > 2 {
            let mut ops = Vec::new();
            for i in 0..len - 1 {
                ops.extend(self.double_line(
                    points[i][0],
                    points[i][1],
                    points[i + 1][0],
                    points[i + 1][1],
                    false,
                ));
            }
            if close {
                ops.extend(self.double_line(
                    points[len - 1][0],
                    points[len - 1][1],
                    points[0][0],
                    points[0][1],
                    false,
                ));
            }
            OpSet {
                kind: OpSetKind::Path,
                ops,
            }
        } else if len == 2 {
            self.line(points[0][0], points[0][1], points[1][0], points[1][1])
        } else {
            OpSet {
                kind: OpSetKind::Path,
                ops: Vec::new(),
            }
        }
    }

    pub fn polygon(&mut self, points: &[Point2]) -> OpSet {
        self.linear_path(points, true)
    }

    pub fn rectangle(&mut self, x: f64, y: f64, width: f64, height: f64) -> OpSet {
        let points = [
            [x, y],
            [x + width, y],
            [x + width, y + height],
            [x, y + height],
        ];
        self.polygon(&points)
    }

    pub fn curve(&mut self, points: &[Point2]) -> OpSet {
        let offset = 1.0 * (1.0 + self.o.roughness * 0.2);
        let mut o1 = self.curve_with_offset(points, offset);
        if !self.o.disable_multi_stroke {
            let mut o2 = self.clone_alter_seed();
            let offset2 = 1.5 * (1.0 + o2.o.roughness * 0.22);
            o1.extend(o2.curve_with_offset(points, offset2));
        }
        OpSet {
            kind: OpSetKind::Path,
            ops: o1,
        }
    }

    fn curve_with_offset(&mut self, points: &[Point2], offset: f64) -> Vec<Op> {
        let mut ps = Vec::new();
        if points.is_empty() {
            return Vec::new();
        }
        ps.push([
            points[0][0] + self.offset_opt(offset, 1.0),
            points[0][1] + self.offset_opt(offset, 1.0),
        ]);
        ps.push([
            points[0][0] + self.offset_opt(offset, 1.0),
            points[0][1] + self.offset_opt(offset, 1.0),
        ]);
        for i in 1..points.len() {
            ps.push([
                points[i][0] + self.offset_opt(offset, 1.0),
                points[i][1] + self.offset_opt(offset, 1.0),
            ]);
            if i == points.len() - 1 {
                ps.push([
                    points[i][0] + self.offset_opt(offset, 1.0),
                    points[i][1] + self.offset_opt(offset, 1.0),
                ]);
            }
        }
        self.curve_op(&ps, None)
    }

    pub fn curve_op(&mut self, points: &[Point2], close_point: Option<Point2>) -> Vec<Op> {
        let len = points.len();
        let mut ops = Vec::new();
        if len > 3 {
            let s = 1.0 - self.o.curve_tightness;
            ops.push(Op::Move(points[1][0], points[1][1]));
            let mut i = 1usize;
            while i + 2 < len {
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
                ops.push(Op::BCurveTo(b1[0], b1[1], b2[0], b2[1], b3[0], b3[1]));
                i += 1;
            }
            if let Some(cp) = close_point {
                let ro = self.o.max_randomness_offset;
                ops.push(Op::LineTo(
                    cp[0] + self.offset_opt(ro, 1.0),
                    cp[1] + self.offset_opt(ro, 1.0),
                ));
            }
        } else if len == 3 {
            ops.push(Op::Move(points[1][0], points[1][1]));
            ops.push(Op::BCurveTo(
                points[1][0],
                points[1][1],
                points[2][0],
                points[2][1],
                points[2][0],
                points[2][1],
            ));
        } else if len == 2 {
            ops.extend(self.double_line(
                points[0][0],
                points[0][1],
                points[1][0],
                points[1][1],
                false,
            ));
        }
        ops
    }

    pub fn generate_ellipse_params(&mut self, width: f64, height: f64) -> (f64, f64, f64) {
        const MAX_ELLIPSE_STEPS: f64 = 4096.0;
        let w = if width.is_finite() { width } else { 0.0 };
        let h = if height.is_finite() { height } else { 0.0 };
        let mut rx = (w / 2.0).abs();
        let mut ry = (h / 2.0).abs();
        let psq = (PI * 2.0 * ((rx.powi(2) + ry.powi(2)) / 2.0).sqrt()).sqrt();
        let step_count = self
            .o
            .curve_step_count
            .max((self.o.curve_step_count / 200.0f64.sqrt()) * psq)
            .ceil();
        let bounded_steps = if step_count.is_finite() {
            step_count.clamp(4.0, MAX_ELLIPSE_STEPS)
        } else {
            MAX_ELLIPSE_STEPS
        };
        let increment = (PI * 2.0) / bounded_steps;
        let curve_fit_randomness = 1.0 - self.o.curve_fitting;
        rx += self.offset_opt(rx * curve_fit_randomness, 1.0);
        ry += self.offset_opt(ry * curve_fit_randomness, 1.0);
        (increment, rx, ry)
    }

    pub fn ellipse_with_params(
        &mut self,
        x: f64,
        y: f64,
        increment: f64,
        rx: f64,
        ry: f64,
    ) -> (OpSet, Vec<Point2>) {
        let inner = self.offset(0.4, 1.0, 1.0);
        let overlap = increment * self.offset(0.1, inner, 1.0);
        let (ap1, cp1) = self.compute_ellipse_points(increment, x, y, rx, ry, 1.0, overlap);
        let mut o1 = self.curve_op(&ap1, None);
        if !self.o.disable_multi_stroke && self.o.roughness != 0.0 {
            let (ap2, _) = self.compute_ellipse_points(increment, x, y, rx, ry, 1.5, 0.0);
            let o2 = self.curve_op(&ap2, None);
            o1.extend(o2);
        }
        (
            OpSet {
                kind: OpSetKind::Path,
                ops: o1,
            },
            cp1,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn compute_ellipse_points(
        &mut self,
        mut increment: f64,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        offset: f64,
        overlap: f64,
    ) -> (Vec<Point2>, Vec<Point2>) {
        let core_only = self.o.roughness == 0.0;
        let mut core_points = Vec::new();
        let mut all_points = Vec::new();
        if !increment.is_finite() || increment <= 0.0 || !rx.is_finite() || !ry.is_finite() {
            return (all_points, core_points);
        }
        const MAX_ELLIPSE_ITERS: usize = 32_768;
        let two_pi = PI * 2.0;
        if core_only {
            increment /= 4.0;
            all_points.push([cx + rx * (-increment).cos(), cy + ry * (-increment).sin()]);
            let mut angle = 0.0;
            let mut iters = 0usize;
            while angle <= two_pi && iters < MAX_ELLIPSE_ITERS {
                let p = [cx + rx * angle.cos(), cy + ry * angle.sin()];
                core_points.push(p);
                all_points.push(p);
                angle += increment;
                iters += 1;
            }
            all_points.push([cx + rx * 0.0f64.cos(), cy + ry * 0.0f64.sin()]);
            all_points.push([cx + rx * increment.cos(), cy + ry * increment.sin()]);
        } else {
            let rad_offset = self.offset_opt(0.5, 1.0) - (PI / 2.0);
            all_points.push([
                self.offset_opt(offset, 1.0) + cx + 0.9 * rx * (rad_offset - increment).cos(),
                self.offset_opt(offset, 1.0) + cy + 0.9 * ry * (rad_offset - increment).sin(),
            ]);
            let end_angle = two_pi + rad_offset - 0.01;
            let mut angle = rad_offset;
            let mut iters = 0usize;
            while angle < end_angle && iters < MAX_ELLIPSE_ITERS {
                let p = [
                    self.offset_opt(offset, 1.0) + cx + rx * angle.cos(),
                    self.offset_opt(offset, 1.0) + cy + ry * angle.sin(),
                ];
                core_points.push(p);
                all_points.push(p);
                angle += increment;
                iters += 1;
            }
            all_points.push([
                self.offset_opt(offset, 1.0)
                    + cx
                    + rx * (rad_offset + two_pi + overlap * 0.5).cos(),
                self.offset_opt(offset, 1.0)
                    + cy
                    + ry * (rad_offset + two_pi + overlap * 0.5).sin(),
            ]);
            all_points.push([
                self.offset_opt(offset, 1.0) + cx + 0.98 * rx * (rad_offset + overlap).cos(),
                self.offset_opt(offset, 1.0) + cy + 0.98 * ry * (rad_offset + overlap).sin(),
            ]);
            all_points.push([
                self.offset_opt(offset, 1.0) + cx + 0.9 * rx * (rad_offset + overlap * 0.5).cos(),
                self.offset_opt(offset, 1.0) + cy + 0.9 * ry * (rad_offset + overlap * 0.5).sin(),
            ]);
        }
        (all_points, core_points)
    }

    pub fn svg_path(&mut self, path: &str) -> OpSet {
        let segments = normalize(&absolutize(&parse_path(path)));
        let mut ops = Vec::new();
        let mut first = [0.0, 0.0];
        let mut current = [0.0, 0.0];
        for seg in segments {
            let d = &seg.data;
            match seg.key {
                'M' => {
                    current = [d[0], d[1]];
                    first = [d[0], d[1]];
                }
                'L' => {
                    ops.extend(self.double_line(current[0], current[1], d[0], d[1], false));
                    current = [d[0], d[1]];
                }
                'C' => {
                    ops.extend(self.bezier_to(d[0], d[1], d[2], d[3], d[4], d[5], current));
                    current = [d[4], d[5]];
                }
                'Z' => {
                    ops.extend(self.double_line(current[0], current[1], first[0], first[1], false));
                    current = first;
                }
                _ => {}
            }
        }
        OpSet {
            kind: OpSetKind::Path,
            ops,
        }
    }

    pub fn double_line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, filling: bool) -> Vec<Op> {
        let single_stroke = if filling {
            self.o.disable_multi_stroke_fill
        } else {
            self.o.disable_multi_stroke
        };
        let mut o1 = self.line_ops(x1, y1, x2, y2, true, false);
        if single_stroke {
            return o1;
        }
        let o2 = self.line_ops(x1, y1, x2, y2, true, true);
        o1.extend(o2);
        o1
    }

    fn line_ops(
        &mut self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        do_move: bool,
        overlay: bool,
    ) -> Vec<Op> {
        let length_sq = (x1 - x2).powi(2) + (y1 - y2).powi(2);
        let length = length_sq.sqrt();
        let roughness_gain = if length < 200.0 {
            1.0
        } else if length > 500.0 {
            0.4
        } else {
            -0.0016668 * length + 1.233334
        };
        let mut offset = self.o.max_randomness_offset;
        if (offset * offset * 100.0) > length_sq {
            offset = length / 10.0;
        }
        let half_offset = offset / 2.0;
        let diverge_point = 0.2 + self.random() * 0.2;
        let mut mid_disp_x = self.o.bowing * self.o.max_randomness_offset * (y2 - y1) / 200.0;
        let mut mid_disp_y = self.o.bowing * self.o.max_randomness_offset * (x1 - x2) / 200.0;
        mid_disp_x = self.offset_opt(mid_disp_x, roughness_gain);
        mid_disp_y = self.offset_opt(mid_disp_y, roughness_gain);
        let mut ops = Vec::new();
        let preserve_vertices = self.o.preserve_vertices;
        if do_move {
            let r = if overlay { half_offset } else { offset };
            let mx = x1
                + if preserve_vertices {
                    0.0
                } else {
                    self.offset_opt(r, roughness_gain)
                };
            let my = y1
                + if preserve_vertices {
                    0.0
                } else {
                    self.offset_opt(r, roughness_gain)
                };
            ops.push(Op::Move(mx, my));
        }
        let r = if overlay { half_offset } else { offset };
        let c1x = mid_disp_x + x1 + (x2 - x1) * diverge_point + self.offset_opt(r, roughness_gain);
        let c1y = mid_disp_y + y1 + (y2 - y1) * diverge_point + self.offset_opt(r, roughness_gain);
        let c2x =
            mid_disp_x + x1 + 2.0 * (x2 - x1) * diverge_point + self.offset_opt(r, roughness_gain);
        let c2y =
            mid_disp_y + y1 + 2.0 * (y2 - y1) * diverge_point + self.offset_opt(r, roughness_gain);
        let ex = x2
            + if preserve_vertices {
                0.0
            } else {
                self.offset_opt(r, roughness_gain)
            };
        let ey = y2
            + if preserve_vertices {
                0.0
            } else {
                self.offset_opt(r, roughness_gain)
            };
        ops.push(Op::BCurveTo(c1x, c1y, c2x, c2y, ex, ey));
        ops
    }

    #[allow(clippy::too_many_arguments)]
    fn bezier_to(
        &mut self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        x: f64,
        y: f64,
        current: Point2,
    ) -> Vec<Op> {
        let mut ops = Vec::new();
        let base_ro = if self.o.max_randomness_offset != 0.0 {
            self.o.max_randomness_offset
        } else {
            1.0
        };
        let ros = [base_ro, base_ro + 0.3];
        let iterations = if self.o.disable_multi_stroke { 1 } else { 2 };
        let preserve_vertices = self.o.preserve_vertices;
        for ro in ros.iter().take(iterations).enumerate() {
            let (i, &r) = ro;
            if i == 0 {
                ops.push(Op::Move(current[0], current[1]));
            } else {
                let mx = current[0]
                    + if preserve_vertices {
                        0.0
                    } else {
                        self.offset_opt(ros[0], 1.0)
                    };
                let my = current[1]
                    + if preserve_vertices {
                        0.0
                    } else {
                        self.offset_opt(ros[0], 1.0)
                    };
                ops.push(Op::Move(mx, my));
            }
            let fx = if preserve_vertices {
                x
            } else {
                x + self.offset_opt(r, 1.0)
            };
            let fy = if preserve_vertices {
                y
            } else {
                y + self.offset_opt(r, 1.0)
            };
            ops.push(Op::BCurveTo(
                x1 + self.offset_opt(r, 1.0),
                y1 + self.offset_opt(r, 1.0),
                x2 + self.offset_opt(r, 1.0),
                y2 + self.offset_opt(r, 1.0),
                fx,
                fy,
            ));
        }
        ops
    }

    pub fn solid_fill_polygon(&mut self, polygon_list: &[Vec<Point2>]) -> OpSet {
        let mut ops = Vec::new();
        for points in polygon_list {
            if points.len() > 2 {
                let offset = self.o.max_randomness_offset;
                ops.push(Op::Move(
                    points[0][0] + self.offset_opt(offset, 1.0),
                    points[0][1] + self.offset_opt(offset, 1.0),
                ));
                for p in points.iter().skip(1) {
                    ops.push(Op::LineTo(
                        p[0] + self.offset_opt(offset, 1.0),
                        p[1] + self.offset_opt(offset, 1.0),
                    ));
                }
            }
        }
        OpSet {
            kind: OpSetKind::FillPath,
            ops,
        }
    }

    pub fn pattern_fill_polygons(&mut self, polygon_list: &[Vec<Point2>]) -> OpSet {
        match self.o.fill_style {
            FillStyle::Backslash => {
                self.hachure_fill_polygons(polygon_list, self.o.hachure_angle + 180.0)
            }
            FillStyle::Horizontal => self.hachure_fill_polygons(polygon_list, 0.0),
            FillStyle::Vertical => self.hachure_fill_polygons(polygon_list, 90.0),
            FillStyle::CrossHatch => {
                let mut set = self.hachure_fill_polygons(polygon_list, self.o.hachure_angle + 90.0);
                let set2 = self.hachure_fill_polygons(polygon_list, self.o.hachure_angle + 180.0);
                set.ops.extend(set2.ops);
                set
            }
            FillStyle::Zigzag => {
                let gap = self.effective_hachure_gap();
                let lines =
                    self.polygon_hachure_lines(polygon_list, gap, self.o.hachure_angle + 90.0);
                let zig_zag_angle = self.o.hachure_angle.to_radians();
                let dgx = gap * 0.5 * zig_zag_angle.cos();
                let dgy = gap * 0.5 * zig_zag_angle.sin();
                let mut zigzag_lines = Vec::new();
                for [p1, p2] in lines {
                    let ll = ((p1[0] - p2[0]).powi(2) + (p1[1] - p2[1]).powi(2)).sqrt();
                    if ll > 0.0 {
                        zigzag_lines.push([[p1[0] - dgx, p1[1] + dgy], p2]);
                        zigzag_lines.push([[p1[0] + dgx, p1[1] - dgy], p2]);
                    }
                }
                self.render_hachure_lines(&zigzag_lines)
            }
            _ => self.hachure_fill_polygons(polygon_list, self.o.hachure_angle + 90.0),
        }
    }

    fn effective_hachure_gap(&self) -> f64 {
        let gap = if self.o.hachure_gap < 0.0 {
            self.o.stroke_width * 4.0
        } else {
            self.o.hachure_gap
        };
        gap.max(0.1)
    }

    fn hachure_fill_polygons(&mut self, polygon_list: &[Vec<Point2>], angle: f64) -> OpSet {
        let gap = self.effective_hachure_gap();
        let lines = self.polygon_hachure_lines(polygon_list, gap, angle);
        self.render_hachure_lines(&lines)
    }

    fn render_hachure_lines(&mut self, lines: &[[Point2; 2]]) -> OpSet {
        let mut ops = Vec::new();
        for [p1, p2] in lines {
            ops.extend(self.double_line(p1[0], p1[1], p2[0], p2[1], true));
        }
        OpSet {
            kind: OpSetKind::FillSketch,
            ops,
        }
    }

    fn polygon_hachure_lines(
        &mut self,
        polygon_list: &[Vec<Point2>],
        gap: f64,
        angle: f64,
    ) -> Vec<[Point2; 2]> {
        let mut skip_offset = 1.0;
        if self.o.roughness >= 1.0 && self.random() > 0.7 {
            skip_offset = gap;
        }
        hachure_lines(polygon_list, gap, angle, skip_offset)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn huge_ellipse_dimensions_do_not_overflow_increment_or_hang() {
        let mut r = RoughContext::new(RoughOptions::default());
        let (inc, rx, ry) = r.generate_ellipse_params(1e200, 1e200);
        assert!(
            inc.is_finite() && inc > 0.0,
            "increment must be finite and positive, got {inc}"
        );

        let (tx, rx_chan) = mpsc::channel();
        std::thread::spawn(move || {
            let mut gen = RoughContext::new(RoughOptions::default());
            let _ = gen.ellipse_with_params(0.0, 0.0, inc, rx, ry);
            let _ = tx.send(());
        });
        rx_chan
            .recv_timeout(Duration::from_millis(250))
            .expect("ellipse_with_params hung on huge ellipse dimensions");
    }
}
