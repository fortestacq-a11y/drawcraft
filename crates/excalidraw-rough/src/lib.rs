//! Pure-Rust port of `roughjs@4.6.4`, `path-data-parser`, `points-on-curve`,
//! `points-on-path`, and `hachure-fill`.

pub mod freehand;
pub mod generator;
pub mod hachure;
pub mod options;
pub mod path_data;
pub mod points_on_curve;
pub mod random;
pub mod renderer;

pub use freehand::{
    get_stroke, get_stroke_outline_points, get_stroke_points, CapOptions, EasingFn,
    FreehandInputPoint, FreehandStrokePoint, StrokeOptions, TaperOption,
};
pub use generator::RoughGenerator;
pub use options::{Drawable, FillStyle, Op, OpSet, OpSetKind, RoughOptions};
pub use points_on_curve::{curve_to_bezier, points_on_bezier_curves, points_on_path, simplify};
