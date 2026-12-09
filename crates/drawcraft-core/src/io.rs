use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::constants::{COLOR_CHARCOAL_BLACK, COLOR_WHITE, DEFAULT_GRID_SIZE, DEFAULT_GRID_STEP};
use crate::element::{Element, FillStyle, StrokeStyle};
use crate::scene::Scene;
use crate::text::{
    get_line_height, DEFAULT_FONT_FAMILY, DEFAULT_FONT_SIZE, DEFAULT_TEXT_ALIGN,
    DEFAULT_VERTICAL_ALIGN,
};

pub const FILE_TYPE: &str = "excalidraw";
pub const DRAWCRAFT_FILE_TYPE: &str = "drawcraft";
pub const FORMAT_VERSION: i64 = 2;
pub const MIN_FORMAT_VERSION: i64 = 1;
pub const EXPORT_SOURCE: &str = "drawcraft";

/// Hostile-input safety limits for untrusted `.drawcraft` / `.excalidraw` payloads.
pub const MAX_SCENE_JSON_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_SCENE_ELEMENTS: usize = 100_000;
pub const MAX_POINTS_PER_ELEMENT: usize = 250_000;
pub const MAX_ELEMENT_COORD: f64 = 1_000_000_000.0;
pub const MAX_ELEMENT_EXTENT: f64 = 1_000_000.0;

#[derive(Error, Debug)]
pub enum IoError {
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsupported file type: {0}")]
    UnsupportedType(String),
    #[error("unsupported scene version: {0}")]
    UnsupportedVersion(i64),
    #[error("input exceeds safety limit: {0}")]
    InputTooLarge(String),
    #[error("missing or invalid elements array")]
    InvalidElements,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BinaryFileData {
    pub mime_type: String,
    pub id: String,
    #[serde(rename = "dataURL")]
    pub data_url: String,
    #[serde(default)]
    pub created: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_retrieved: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedAppState {
    pub view_background_color: String,
    pub grid_size: i64,
    pub grid_step: i64,
    pub grid_mode_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedScene<'a> {
    #[serde(rename = "type")]
    pub kind: &'a str,
    pub version: i64,
    pub source: &'a str,
    pub elements: Vec<&'a Element>,
    pub app_state: ExportedAppState,
    pub files: &'a HashMap<String, BinaryFileData>,
}

#[derive(Clone, Debug)]
pub struct LoadedScene {
    pub elements: Vec<Element>,
    pub view_background_color: String,
    pub dark_mode: bool,
    pub grid_mode_enabled: bool,
    pub grid_size: i64,
    pub grid_step: i64,
    pub files: HashMap<String, BinaryFileData>,
}

fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

/// Apply `restore_element` normalization defaults and sanitize non-finite numbers.
pub fn restore_element(mut el: Element) -> Element {
    el.x = finite_or(el.x, 0.0).clamp(-MAX_ELEMENT_COORD, MAX_ELEMENT_COORD);
    el.y = finite_or(el.y, 0.0).clamp(-MAX_ELEMENT_COORD, MAX_ELEMENT_COORD);
    el.width = finite_or(el.width, 0.0).clamp(0.0, MAX_ELEMENT_EXTENT);
    el.height = finite_or(el.height, 0.0).clamp(0.0, MAX_ELEMENT_EXTENT);
    el.angle = finite_or(el.angle, 0.0);
    el.opacity = el.opacity.min(100);
    el.stroke_width = finite_or(el.stroke_width, 2.0);
    if el.version == 0 {
        el.version = 1;
    }
    if el.seed == 0 {
        el.seed = 1;
    }
    if el.stroke_color.is_empty() {
        el.stroke_color = COLOR_CHARCOAL_BLACK.to_string();
    }
    if el.background_color.is_empty() {
        el.background_color = "transparent".to_string();
    }
    if el.opacity == 0 {
        el.opacity = 100;
    }
    if el.stroke_width <= 0.0 {
        el.stroke_width = 2.0;
    } else {
        el.stroke_width = el.stroke_width.clamp(0.1, 500.0);
    }
    if let Some(ref mut r) = el.roundness {
        if let Some(v) = r.value {
            r.value = if v.is_finite() && v >= 0.0 {
                Some(v.min(10_000.0))
            } else {
                None
            };
        }
    }
    if let Some(lp) = el.label_position {
        el.label_position = if lp.is_finite() {
            Some(lp.clamp(0.0, 1.0))
        } else {
            None
        };
    }
    if let Some([sx, sy]) = el.scale {
        el.scale = Some([
            if sx.is_finite() && sx.abs() > 1e-6 {
                sx.clamp(-100.0, 100.0)
            } else {
                1.0
            },
            if sy.is_finite() && sy.abs() > 1e-6 {
                sy.clamp(-100.0, 100.0)
            } else {
                1.0
            },
        ]);
    }
    if let Some(ref mut c) = el.crop {
        c.x = finite_or(c.x, 0.0).max(0.0);
        c.y = finite_or(c.y, 0.0).max(0.0);
        c.width = finite_or(c.width, 0.0).max(0.0);
        c.height = finite_or(c.height, 0.0).max(0.0);
        c.natural_width = finite_or(c.natural_width, 0.0).max(0.0);
        c.natural_height = finite_or(c.natural_height, 0.0).max(0.0);
    }
    if let Some(ref mut pressures) = el.pressures {
        pressures.truncate(MAX_POINTS_PER_ELEMENT);
        for p in pressures.iter_mut() {
            *p = finite_or(*p, 0.5).clamp(0.0, 1.0);
        }
    }
    if el.kind == "draw" {
        el.kind = "freedraw".to_string();
    }
    if el.is_linear() || el.is_freedraw() {
        if let Some(points) = &el.points {
            let clean_points: Vec<[f64; 2]> = points
                .iter()
                .take(MAX_POINTS_PER_ELEMENT)
                .map(|p| [finite_or(p[0], 0.0), finite_or(p[1], 0.0)])
                .collect();
            if !clean_points.is_empty() {
                let mut min_x = f64::INFINITY;
                let mut min_y = f64::INFINITY;
                for p in &clean_points {
                    min_x = min_x.min(p[0]);
                    min_y = min_y.min(p[1]);
                }
                let normalized: Vec<[f64; 2]> = clean_points
                    .iter()
                    .map(|p| [p[0] - min_x, p[1] - min_y])
                    .collect();
                let mut max_x = 0.0f64;
                let mut max_y = 0.0f64;
                for p in &normalized {
                    max_x = max_x.max(p[0]);
                    max_y = max_y.max(p[1]);
                }
                el.points = Some(normalized);
                el.x += min_x;
                el.y += min_y;
                el.width = el.width.max(max_x);
                el.height = el.height.max(max_y);
            }
        }
    }
    if el.is_text() {
        let ff = el.font_family.unwrap_or(DEFAULT_FONT_FAMILY);
        el.font_family = Some(ff);
        let fs = el
            .font_size
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v.clamp(1.0, 2000.0))
            .unwrap_or(DEFAULT_FONT_SIZE);
        el.font_size = Some(fs);
        let lh = el
            .line_height
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v.clamp(0.5, 10.0))
            .unwrap_or_else(|| get_line_height(ff));
        el.line_height = Some(lh);
        if el.text_align.is_none() {
            el.text_align = Some(DEFAULT_TEXT_ALIGN.to_string());
        }
        if el.vertical_align.is_none() {
            el.vertical_align = Some(DEFAULT_VERTICAL_ALIGN.to_string());
        }
    }
    // Defensive default check if JSON had explicit defaults
    let _ = (FillStyle::Hachure, StrokeStyle::Solid);
    el
}

/// Parse `.drawcraft` or legacy `.excalidraw` JSON v1/v2 (or a bare elements JSON array)
/// with bounded allocation and version checks for hostile inputs.
pub fn parse_scene(json: &str) -> Result<LoadedScene, IoError> {
    if json.len() > MAX_SCENE_JSON_BYTES {
        return Err(IoError::InputTooLarge(format!(
            "scene payload exceeds {} bytes",
            MAX_SCENE_JSON_BYTES
        )));
    }
    let value: serde_json::Value = serde_json::from_str(json)?;
    let (elements_val, app_state_val, files_val) = if value.is_array() {
        (value, None, None)
    } else {
        if let Some(kind) = value.get("type").and_then(|v| v.as_str()) {
            if !kind.is_empty() && kind != FILE_TYPE && kind != DRAWCRAFT_FILE_TYPE {
                return Err(IoError::UnsupportedType(kind.to_string()));
            }
        }
        if let Some(ver) = value.get("version").and_then(|v| v.as_i64()) {
            if !(MIN_FORMAT_VERSION..=FORMAT_VERSION).contains(&ver) {
                return Err(IoError::UnsupportedVersion(ver));
            }
        }
        (
            value
                .get("elements")
                .cloned()
                .ok_or(IoError::InvalidElements)?,
            value.get("appState").cloned(),
            value.get("files").cloned(),
        )
    };

    if !elements_val.is_array() {
        return Err(IoError::InvalidElements);
    }
    let raw_items = elements_val.as_array().ok_or(IoError::InvalidElements)?;
    if raw_items.len() > MAX_SCENE_ELEMENTS {
        return Err(IoError::InputTooLarge(format!(
            "scene exceeds {} elements",
            MAX_SCENE_ELEMENTS
        )));
    }
    let mut elements = Vec::with_capacity(raw_items.len());
    for raw_val in raw_items {
        let missing_end_arrowhead = raw_val
            .as_object()
            .is_some_and(|obj| !obj.contains_key("endArrowhead"));
        let mut el: Element = serde_json::from_value(raw_val.clone())?;
        if el.kind == "arrow" && missing_end_arrowhead {
            el.end_arrowhead = Some("arrow".to_string());
        }
        el = restore_element(el);
        if !el.is_deleted {
            elements.push(el);
        }
    }

    let view_background_color = app_state_val
        .as_ref()
        .and_then(|s| s.get("viewBackgroundColor"))
        .and_then(|v| v.as_str())
        .unwrap_or(COLOR_WHITE)
        .to_string();
    let dark_mode = app_state_val
        .as_ref()
        .and_then(|s| s.get("theme"))
        .and_then(|v| v.as_str())
        == Some("dark");
    let grid_mode_enabled = app_state_val
        .as_ref()
        .and_then(|s| s.get("gridModeEnabled"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let grid_size = app_state_val
        .as_ref()
        .and_then(|s| s.get("gridSize"))
        .and_then(|v| v.as_i64())
        .unwrap_or(DEFAULT_GRID_SIZE);
    let grid_step = app_state_val
        .as_ref()
        .and_then(|s| s.get("gridStep"))
        .and_then(|v| v.as_i64())
        .unwrap_or(DEFAULT_GRID_STEP);

    let files: HashMap<String, BinaryFileData> = match files_val {
        None | Some(serde_json::Value::Null) => HashMap::new(),
        Some(v) => serde_json::from_value(v)?,
    };

    Ok(LoadedScene {
        elements,
        view_background_color,
        dark_mode,
        grid_mode_enabled,
        grid_size,
        grid_step,
        files,
    })
}

pub fn try_serialize_scene(scene: &Scene) -> Result<String, IoError> {
    let elements: Vec<&Element> = scene.elements.iter().filter(|e| !e.is_deleted).collect();
    let exported = ExportedScene {
        kind: FILE_TYPE,
        version: FORMAT_VERSION,
        source: EXPORT_SOURCE,
        elements,
        app_state: ExportedAppState {
            view_background_color: scene.view_background_color.clone(),
            grid_size: scene.grid_size,
            grid_step: scene.grid_step,
            grid_mode_enabled: scene.grid_mode_enabled,
            theme: Some(if scene.dark_mode { "dark" } else { "light" }.to_string()),
        },
        files: &scene.files,
    };
    Ok(serde_json::to_string_pretty(&exported)?)
}

pub fn serialize_scene(scene: &Scene) -> String {
    try_serialize_scene(scene).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_drawcraft_and_legacy_excalidraw_scenes() {
        let mut scene = Scene::new();
        scene.dark_mode = true;
        let out = serialize_scene(&scene);
        assert!(out.contains("\"source\": \"drawcraft\""));
        assert!(parse_scene(&out).is_ok());

        let drawcraft_native = r#"{"type":"drawcraft","version":2,"elements":[]}"#;
        assert!(parse_scene(drawcraft_native).is_ok());

        let legacy_excalidraw = r#"{"type":"excalidraw","version":2,"elements":[]}"#;
        assert!(parse_scene(legacy_excalidraw).is_ok());
    }

    #[test]
    fn migrates_v1_scene_rejects_future_version_and_bounds_inputs() {
        let v1 = r##"{"type":"excalidraw","version":1,"elements":[{"id":"e1","type":"draw","x":10,"y":20,"width":0,"height":0,"strokeWidth":0,"points":[[5,5],[15,25]]}]}"##;
        let loaded = parse_scene(v1).expect("v1 scene migrates cleanly");
        assert_eq!(loaded.elements.len(), 1);
        assert_eq!(loaded.elements[0].kind, "freedraw");
        assert_eq!(loaded.elements[0].stroke_width, 2.0);
        assert_eq!(loaded.elements[0].x, 15.0);
        assert_eq!(loaded.elements[0].y, 25.0);

        let future = r#"{"type":"drawcraft","version":999,"elements":[]}"#;
        assert!(matches!(
            parse_scene(future),
            Err(IoError::UnsupportedVersion(999))
        ));

        let wrong_type = r#"{"type":"unknown_app","version":2,"elements":[]}"#;
        assert!(matches!(
            parse_scene(wrong_type),
            Err(IoError::UnsupportedType(_))
        ));

        let huge = Element {
            x: 1e200,
            y: -1e200,
            width: 1e200,
            height: 1e200,
            ..Default::default()
        };
        let restored = restore_element(huge);
        assert!(restored.width <= MAX_ELEMENT_EXTENT);
        assert!(restored.height <= MAX_ELEMENT_EXTENT);
        assert!(restored.x.abs() <= MAX_ELEMENT_COORD);
        assert!(restored.y.abs() <= MAX_ELEMENT_COORD);

        let bad_files =
            r#"{"type":"drawcraft","version":2,"elements":[],"files":{"f1":"corrupt"}}"#;
        assert!(
            parse_scene(bad_files).is_err(),
            "malformed files object must fail instead of silently discarding images"
        );
    }

    #[test]
    fn parse_scene_enforces_size_limits_defaults_arrow_and_restores_invariants() {
        // Payload byte bound
        let mut oversized_json = " ".repeat(MAX_SCENE_JSON_BYTES);
        oversized_json.push_str(r#"{"type":"drawcraft","version":2,"elements":[]}"#);
        assert!(matches!(
            parse_scene(&oversized_json),
            Err(IoError::InputTooLarge(_))
        ));

        // Element count bound
        let too_many =
            std::iter::repeat_n(r#"{"id":"x","type":"rectangle"}"#, MAX_SCENE_ELEMENTS + 1)
                .collect::<Vec<_>>()
                .join(",");
        let many_json = format!(r#"{{"type":"drawcraft","version":2,"elements":[{too_many}]}}"#);
        assert!(matches!(
            parse_scene(&many_json),
            Err(IoError::InputTooLarge(_))
        ));

        // Legacy arrow default endArrowhead + dark theme
        let legacy_dark = r#"{
            "type": "excalidraw",
            "version": 2,
            "appState": {"theme": "dark"},
            "elements": [{"id": "a1", "type": "arrow", "points": [[0, 0], [10, 0]]}]
        }"#;
        let loaded = parse_scene(legacy_dark).expect("legacy dark arrow parses");
        assert!(loaded.dark_mode);
        assert_eq!(loaded.elements[0].end_arrowhead.as_deref(), Some("arrow"));

        // restore_element clamping & idempotence property check across variants
        use crate::element::{Roundness, RoundnessType};
        let samples = vec![
            Element {
                id: "t1".into(),
                kind: "text".into(),
                version: 0,
                seed: 0,
                opacity: 0,
                font_size: Some(9000.0),
                line_height: Some(0.1),
                scale: Some([0.0, 200.0]),
                label_position: Some(5.0),
                roundness: Some(Roundness {
                    kind: RoundnessType::ProportionalRadius,
                    value: Some(-5.0),
                }),
                ..Default::default()
            },
            Element {
                id: "r1".into(),
                kind: "rectangle".into(),
                opacity: 150,
                stroke_width: 900.0,
                roundness: Some(Roundness {
                    kind: RoundnessType::AdaptiveRadius,
                    value: Some(50_000.0),
                }),
                scale: Some([-200.0, f64::NAN]),
                ..Default::default()
            },
        ];

        for el in samples {
            let r1 = restore_element(el);
            let r2 = restore_element(r1.clone());
            assert_eq!(r1, r2, "restore_element must be idempotent");
            assert!(r1.version >= 1 && r1.seed >= 1);
            assert!((1..=100).contains(&r1.opacity));
            if let Some(lp) = r1.label_position {
                assert!((0.0..=1.0).contains(&lp));
            }
            if let Some([sx, sy]) = r1.scale {
                assert!((-100.0..=100.0).contains(&sx) && sx.abs() > 1e-6);
                assert!((-100.0..=100.0).contains(&sy) && sy.abs() > 1e-6);
            }
            if let Some(ref round) = r1.roundness {
                if let Some(v) = round.value {
                    assert!((0.0..=10_000.0).contains(&v));
                }
            }
        }
    }

    #[test]
    fn scene_serialization_roundtrip_preserves_state() {
        for dark in [false, true] {
            let mut scene = Scene::new();
            scene.dark_mode = dark;
            scene.grid_mode_enabled = dark;
            scene.grid_size = 24;
            scene.grid_step = 4;
            scene.elements.push(restore_element(Element {
                id: "rect-rt".into(),
                kind: "rectangle".into(),
                x: 12.5,
                y: -30.0,
                width: 120.0,
                height: 80.0,
                ..Default::default()
            }));
            let json = try_serialize_scene(&scene).expect("serialize succeeds");
            let parsed = parse_scene(&json).expect("roundtrip parse succeeds");
            assert_eq!(parsed.dark_mode, scene.dark_mode);
            assert_eq!(parsed.grid_mode_enabled, scene.grid_mode_enabled);
            assert_eq!(parsed.grid_size, scene.grid_size);
            assert_eq!(parsed.grid_step, scene.grid_step);
            assert_eq!(parsed.elements.len(), 1);
            assert_eq!(parsed.elements[0].x, 12.5);
            assert_eq!(parsed.elements[0].width, 120.0);
        }
    }
}
