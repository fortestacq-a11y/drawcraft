#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FillStyle {
    Hachure,
    Backslash,
    CrossHatch,
    Horizontal,
    Vertical,
    Solid,
    Zigzag,
    Dots,
    Dashed,
    ZigzagLine,
}

impl FillStyle {
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Self {
        match s {
            "backslash" => Self::Backslash,
            "cross-hatch" => Self::CrossHatch,
            "horizontal" => Self::Horizontal,
            "vertical" => Self::Vertical,
            "solid" => Self::Solid,
            "zigzag" => Self::Zigzag,
            "dots" => Self::Dots,
            "dashed" => Self::Dashed,
            "zigzag-line" => Self::ZigzagLine,
            _ => Self::Hachure,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Hachure => "hachure",
            Self::Backslash => "backslash",
            Self::CrossHatch => "cross-hatch",
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
            Self::Solid => "solid",
            Self::Zigzag => "zigzag",
            Self::Dots => "dots",
            Self::Dashed => "dashed",
            Self::ZigzagLine => "zigzag-line",
        }
    }
}

#[derive(Clone, Debug)]
pub struct RoughOptions {
    pub max_randomness_offset: f64,
    pub roughness: f64,
    pub bowing: f64,
    pub has_stroke: bool,
    pub stroke_width: f64,
    pub curve_tightness: f64,
    pub curve_fitting: f64,
    pub curve_step_count: f64,
    pub has_fill: bool,
    pub fill_style: FillStyle,
    pub fill_weight: f64,
    pub hachure_angle: f64,
    pub hachure_gap: f64,
    pub dash_offset: f64,
    pub dash_gap: f64,
    pub zigzag_offset: f64,
    pub seed: u32,
    pub disable_multi_stroke: bool,
    pub disable_multi_stroke_fill: bool,
    pub preserve_vertices: bool,
    pub fill_shape_roughness_gain: f64,
    pub simplification: f64,
}

impl Default for RoughOptions {
    fn default() -> Self {
        Self {
            max_randomness_offset: 2.0,
            roughness: 1.0,
            bowing: 1.0,
            has_stroke: true,
            stroke_width: 1.0,
            curve_tightness: 0.0,
            curve_fitting: 0.95,
            curve_step_count: 9.0,
            has_fill: false,
            fill_style: FillStyle::Hachure,
            fill_weight: -1.0,
            hachure_angle: -41.0,
            hachure_gap: -1.0,
            dash_offset: -1.0,
            dash_gap: -1.0,
            zigzag_offset: -1.0,
            seed: 0,
            disable_multi_stroke: false,
            disable_multi_stroke_fill: false,
            preserve_vertices: false,
            fill_shape_roughness_gain: 0.8,
            simplification: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Move(f64, f64),
    LineTo(f64, f64),
    BCurveTo(f64, f64, f64, f64, f64, f64),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OpSetKind {
    Path,
    FillPath,
    FillSketch,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpSet {
    pub kind: OpSetKind,
    pub ops: Vec<Op>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drawable {
    pub shape: &'static str,
    pub sets: Vec<OpSet>,
}
