use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::constants::{
    COLOR_CHARCOAL_BLACK, DEFAULT_ADAPTIVE_RADIUS, DEFAULT_PROPORTIONAL_RADIUS,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(into = "i64", try_from = "serde_json::Value")]
pub enum RoundnessType {
    Legacy = 1,
    ProportionalRadius = 2,
    AdaptiveRadius = 3,
}

impl From<RoundnessType> for i64 {
    fn from(v: RoundnessType) -> Self {
        match v {
            RoundnessType::Legacy => 1,
            RoundnessType::ProportionalRadius => 2,
            RoundnessType::AdaptiveRadius => 3,
        }
    }
}

impl TryFrom<serde_json::Value> for RoundnessType {
    type Error = String;
    fn try_from(value: serde_json::Value) -> Result<Self, Self::Error> {
        match value {
            serde_json::Value::Number(n) => match n.as_i64() {
                Some(1) => Ok(Self::Legacy),
                Some(2) => Ok(Self::ProportionalRadius),
                Some(3) => Ok(Self::AdaptiveRadius),
                _ => Err(format!("invalid roundness type: {n}")),
            },
            serde_json::Value::String(s) => match s.as_str() {
                "legacy" => Ok(Self::Legacy),
                "proportionalRadius" | "proportional" => Ok(Self::ProportionalRadius),
                "adaptiveRadius" | "adaptive" => Ok(Self::AdaptiveRadius),
                _ => Err(format!("invalid roundness type: {s}")),
            },
            _ => Err("invalid roundness type".into()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Roundness {
    #[serde(rename = "type")]
    pub kind: RoundnessType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum FillStyle {
    #[default]
    Hachure,
    Backslash,
    CrossHatch,
    Horizontal,
    Vertical,
    Solid,
    Zigzag,
}

impl FillStyle {
    pub fn as_rough_fill(self) -> drawcraft_rough::FillStyle {
        match self {
            Self::Hachure => drawcraft_rough::FillStyle::Hachure,
            Self::Backslash => drawcraft_rough::FillStyle::Backslash,
            Self::CrossHatch => drawcraft_rough::FillStyle::CrossHatch,
            Self::Horizontal => drawcraft_rough::FillStyle::Horizontal,
            Self::Vertical => drawcraft_rough::FillStyle::Vertical,
            Self::Solid => drawcraft_rough::FillStyle::Solid,
            Self::Zigzag => drawcraft_rough::FillStyle::Zigzag,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StrokeStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoundElement {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FixedPointBinding {
    pub element_id: String,
    #[serde(default)]
    pub fixed_point: [f64; 2],
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageCrop {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub natural_width: f64,
    pub natural_height: f64,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrokeOptions {
    pub variability: String,
    pub streamline: f64,
}

/// Core vector/raster canvas element model (`DrawCraft` / legacy `.excalidraw` schema).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Element {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub angle: f64,
    pub stroke_color: String,
    pub background_color: String,
    pub fill_style: FillStyle,
    pub stroke_width: f64,
    pub stroke_style: StrokeStyle,
    pub roughness: i64,
    pub opacity: i64,
    pub roundness: Option<Roundness>,
    pub seed: u32,
    pub version: i64,
    pub version_nonce: i64,
    pub index: Option<String>,
    pub is_deleted: bool,
    pub group_ids: Vec<String>,
    pub frame_id: Option<String>,
    pub bound_elements: Option<Vec<BoundElement>>,
    pub updated: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<i64>,
    pub link: Option<String>,
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_data: Option<serde_json::Value>,

    // linear / freedraw
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<Vec<[f64; 2]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressures: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simulate_pressure: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_options: Option<StrokeOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_committed_point: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polygon: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elbowed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_binding: Option<FixedPointBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_binding: Option<FixedPointBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_arrowhead: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_arrowhead: Option<String>,

    // text
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_font_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_align: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertical_align: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_resize: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_position: Option<f64>,

    // image
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<ImageCrop>,

    // frame
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,

    // stickynote
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_height: Option<f64>,

    /// Preserves forward-compatible unknown properties during `.drawcraft` / legacy `.excalidraw` round-trips.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Default for Element {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: "rectangle".to_string(),
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            angle: 0.0,
            stroke_color: COLOR_CHARCOAL_BLACK.to_string(),
            background_color: "transparent".to_string(),
            fill_style: FillStyle::Solid,
            stroke_width: 2.0,
            stroke_style: StrokeStyle::Solid,
            roughness: 1,
            opacity: 100,
            roundness: None,
            seed: 1,
            version: 1,
            version_nonce: 0,
            index: None,
            is_deleted: false,
            group_ids: Vec::new(),
            frame_id: None,
            bound_elements: None,
            updated: 0,
            created: None,
            link: None,
            locked: false,
            custom_data: None,
            points: None,
            pressures: None,
            simulate_pressure: None,
            stroke_options: None,
            last_committed_point: None,
            polygon: None,
            elbowed: None,
            start_binding: None,
            end_binding: None,
            start_arrowhead: None,
            end_arrowhead: None,
            text: None,
            font_size: None,
            font_family: None,
            base_font_size: None,
            text_align: None,
            vertical_align: None,
            container_id: None,
            original_text: None,
            auto_resize: None,
            line_height: None,
            label_position: None,
            file_id: None,
            status: None,
            scale: None,
            crop: None,
            name: None,
            base_height: None,
            extra: BTreeMap::new(),
        }
    }
}

impl Element {
    pub fn is_linear(&self) -> bool {
        self.kind == "line" || self.kind == "arrow"
    }

    pub fn is_arrow(&self) -> bool {
        self.kind == "arrow"
    }

    pub fn is_elbow_arrow(&self) -> bool {
        self.kind == "arrow" && self.elbowed == Some(true)
    }

    pub fn is_freedraw(&self) -> bool {
        self.kind == "freedraw"
    }

    pub fn is_text(&self) -> bool {
        self.kind == "text"
    }

    pub fn is_image(&self) -> bool {
        self.kind == "image"
    }

    pub fn is_frame_like(&self) -> bool {
        self.kind == "frame" || self.kind == "magicframe"
    }

    pub fn is_sticky_note(&self) -> bool {
        self.kind == "stickynote"
    }

    pub fn is_rectanguloid(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "rectangle" | "stickynote" | "image" | "iframe" | "embeddable" | "frame" | "magicframe"
        ) || (self.kind == "text" && self.container_id.is_none())
    }

    pub fn has_background(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "rectangle"
                | "iframe"
                | "embeddable"
                | "triangle"
                | "diamond"
                | "ellipse"
                | "line"
                | "freedraw"
                | "stickynote"
        )
    }

    pub fn can_change_roundness(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "rectangle"
                | "iframe"
                | "embeddable"
                | "triangle"
                | "diamond"
                | "line"
                | "arrow"
                | "image"
        )
    }

    /// Port of `getCornerRadius(dim, element)` from `packages/element/src/utils.ts`.
    pub fn corner_radius(&self, dim: f64) -> f64 {
        match self.roundness {
            Some(Roundness {
                kind: RoundnessType::ProportionalRadius | RoundnessType::Legacy,
                ..
            }) => dim * DEFAULT_PROPORTIONAL_RADIUS,
            Some(Roundness {
                kind: RoundnessType::AdaptiveRadius,
                value,
            }) => {
                let fixed = value.unwrap_or(DEFAULT_ADAPTIVE_RADIUS);
                let cutoff = fixed / DEFAULT_PROPORTIONAL_RADIUS;
                if dim <= cutoff {
                    dim * DEFAULT_PROPORTIONAL_RADIUS
                } else {
                    fixed
                }
            }
            None => 0.0,
        }
    }

    pub fn bump_version(&mut self, next_nonce: i64, updated_ms: i64) {
        self.version += 1;
        self.version_nonce = next_nonce;
        self.updated = updated_ms;
    }
}

pub fn is_transparent(color: &str) -> bool {
    let c = color.trim();
    c.is_empty() || c.eq_ignore_ascii_case("transparent") || c.eq_ignore_ascii_case("none")
}
