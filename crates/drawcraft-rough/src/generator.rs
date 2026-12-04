use crate::options::{Drawable, FillStyle, Op, OpSet, OpSetKind, RoughOptions};
use crate::points_on_curve::{curve_to_bezier, points_on_bezier_curves, points_on_path};
use crate::renderer::{Point2, RoughContext};

/// Port of `roughjs/bin/generator.js` (`RoughGenerator`).
#[derive(Clone, Debug, Default)]
pub struct RoughGenerator {
    pub default_options: RoughOptions,
}

impl RoughGenerator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn line(&self, x1: f64, y1: f64, x2: f64, y2: f64, o: &RoughOptions) -> Drawable {
        let mut ctx = RoughContext::new(o.clone());
        Drawable {
            shape: "line",
            sets: vec![ctx.line(x1, y1, x2, y2)],
        }
    }

    pub fn rectangle(
        &self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        o: &RoughOptions,
    ) -> Drawable {
        let mut ctx = RoughContext::new(o.clone());
        let mut sets = Vec::new();
        let outline = ctx.rectangle(x, y, width, height);
        if o.has_fill {
            let points = vec![
                [x, y],
                [x + width, y],
                [x + width, y + height],
                [x, y + height],
            ];
            if o.fill_style == FillStyle::Solid {
                sets.push(ctx.solid_fill_polygon(&[points]));
            } else {
                sets.push(ctx.pattern_fill_polygons(&[points]));
            }
        }
        if o.has_stroke {
            sets.push(outline);
        }
        Drawable {
            shape: "rectangle",
            sets,
        }
    }

    pub fn ellipse(
        &self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        o: &RoughOptions,
    ) -> Drawable {
        let mut ctx = RoughContext::new(o.clone());
        let mut sets = Vec::new();
        let (increment, rx, ry) = ctx.generate_ellipse_params(width, height);
        let (outline, estimated_points) = ctx.ellipse_with_params(x, y, increment, rx, ry);
        if o.has_fill {
            if o.fill_style == FillStyle::Solid {
                let (mut shape, _) = ctx.ellipse_with_params(x, y, increment, rx, ry);
                shape.kind = OpSetKind::FillPath;
                sets.push(shape);
            } else {
                sets.push(ctx.pattern_fill_polygons(&[estimated_points]));
            }
        }
        if o.has_stroke {
            sets.push(outline);
        }
        Drawable {
            shape: "ellipse",
            sets,
        }
    }

    pub fn circle(&self, x: f64, y: f64, diameter: f64, o: &RoughOptions) -> Drawable {
        let mut ret = self.ellipse(x, y, diameter, diameter, o);
        ret.shape = "circle";
        ret
    }

    pub fn polygon(&self, points: &[Point2], o: &RoughOptions) -> Drawable {
        let mut ctx = RoughContext::new(o.clone());
        let mut sets = Vec::new();
        let outline = ctx.linear_path(points, true);
        if o.has_fill {
            let pts = points.to_vec();
            if o.fill_style == FillStyle::Solid {
                sets.push(ctx.solid_fill_polygon(&[pts]));
            } else {
                sets.push(ctx.pattern_fill_polygons(&[pts]));
            }
        }
        if o.has_stroke {
            sets.push(outline);
        }
        Drawable {
            shape: "polygon",
            sets,
        }
    }

    pub fn linear_path(&self, points: &[Point2], o: &RoughOptions) -> Drawable {
        let mut ctx = RoughContext::new(o.clone());
        Drawable {
            shape: "linearPath",
            sets: vec![ctx.linear_path(points, false)],
        }
    }

    pub fn curve(&self, points: &[Point2], o: &RoughOptions) -> Drawable {
        let mut ctx = RoughContext::new(o.clone());
        let mut sets = Vec::new();
        let outline = ctx.curve(points);
        if o.has_fill && points.len() >= 3 {
            if o.fill_style == FillStyle::Solid {
                ctx.o.disable_multi_stroke = true;
                ctx.o.roughness = if o.roughness != 0.0 {
                    o.roughness + o.fill_shape_roughness_gain
                } else {
                    0.0
                };
                let fill_shape = ctx.curve(points);
                sets.push(OpSet {
                    kind: OpSetKind::FillPath,
                    ops: merged_shape(&fill_shape.ops),
                });
            } else {
                let bcurve = curve_to_bezier(points, o.curve_tightness);
                let poly_points =
                    points_on_bezier_curves(&bcurve, 10.0, Some((1.0 + o.roughness) / 2.0));
                sets.push(ctx.pattern_fill_polygons(&[poly_points]));
            }
        }
        if o.has_stroke {
            sets.push(outline);
        }
        Drawable {
            shape: "curve",
            sets,
        }
    }

    pub fn path(&self, d: &str, o: &RoughOptions) -> Drawable {
        let mut ctx = RoughContext::new(o.clone());
        let mut sets = Vec::new();
        if d.is_empty() {
            return Drawable {
                shape: "path",
                sets,
            };
        }
        let d = d.replace('\n', " ").replace("- ", "-");
        let simplified = o.simplification > 0.0 && o.simplification < 1.0;
        let distance = if simplified {
            4.0 - 4.0 * o.simplification
        } else {
            (1.0 + o.roughness) / 2.0
        };
        let pts_sets = points_on_path(&d, 1.0, Some(distance));
        let shape = ctx.svg_path(&d);
        if o.has_fill {
            if o.fill_style == FillStyle::Solid {
                if pts_sets.len() == 1 {
                    ctx.o.disable_multi_stroke = true;
                    ctx.o.roughness = if o.roughness != 0.0 {
                        o.roughness + o.fill_shape_roughness_gain
                    } else {
                        0.0
                    };
                    let fill_shape = ctx.svg_path(&d);
                    sets.push(OpSet {
                        kind: OpSetKind::FillPath,
                        ops: merged_shape(&fill_shape.ops),
                    });
                } else {
                    sets.push(ctx.solid_fill_polygon(&pts_sets));
                }
            } else {
                sets.push(ctx.pattern_fill_polygons(&pts_sets));
            }
        }
        if o.has_stroke {
            if simplified {
                for set in pts_sets {
                    sets.push(ctx.linear_path(&set, false));
                }
            } else {
                sets.push(shape);
            }
        }
        Drawable {
            shape: "path",
            sets,
        }
    }
}

pub fn merged_shape(input: &[Op]) -> Vec<Op> {
    input
        .iter()
        .enumerate()
        .filter_map(|(i, op)| {
            if i > 0 && matches!(op, Op::Move(_, _)) {
                None
            } else {
                Some(*op)
            }
        })
        .collect()
}
