//! JSON parameter extraction helpers for engine commands.

use drawcraft_core::{FillStyle, Roundness, RoundnessType, Scene, StrokeStyle};
use serde_json::Value;

pub fn str_opt<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(Value::as_str)
}

pub fn str_req<'a>(p: &'a Value, cmd: &str, k: &str) -> Result<&'a str, String> {
    str_opt(p, k).ok_or_else(|| format!("{cmd}: `{k}` (string) is required"))
}

pub fn f64_of(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| n.is_finite())
}

pub fn num(p: &Value, k: &str) -> Option<f64> {
    p.get(k).and_then(f64_of)
}

pub fn int(p: &Value, k: &str) -> Option<i64> {
    p.get(k)
        .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)))
}

pub fn boolean(p: &Value, k: &str) -> Option<bool> {
    p.get(k).and_then(Value::as_bool)
}

pub fn id_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => {
            let s = s.strip_prefix("drawcraft://element/").unwrap_or(s);
            (!s.is_empty()).then(|| s.to_string())
        }
        _ => None,
    }
}

pub fn ids_opt(p: &Value) -> Option<Vec<String>> {
    if let Some(arr) = p.get("ids").and_then(Value::as_array) {
        let list: Vec<String> = arr.iter().filter_map(id_of).collect();
        return Some(list);
    }
    if let Some(one) = p.get("id").and_then(id_of) {
        return Some(vec![one]);
    }
    None
}

/// Target element IDs: explicit `ids`/`id` when provided, otherwise the scene's current selection.
pub fn targets(scene: &Scene, p: &Value, cmd: &str) -> Result<Vec<String>, String> {
    if let Some(ids) = ids_opt(p) {
        if ids.is_empty() {
            return Err(format!("{cmd}: `ids` is empty"));
        }
        for id in &ids {
            if !scene.elements.iter().any(|e| !e.is_deleted && e.id == *id) {
                return Err(format!("{cmd}: no such element `{id}`"));
            }
        }
        return Ok(ids);
    }
    let mut sel: Vec<String> = scene
        .elements
        .iter()
        .filter(|e| !e.is_deleted && scene.selected_element_ids.contains(&e.id))
        .map(|e| e.id.clone())
        .collect();
    if sel.is_empty() {
        return Err(format!("{cmd}: no selection and no `ids` given"));
    }
    sel.sort();
    Ok(sel)
}

pub fn parse_fill_style(s: &str) -> Result<FillStyle, String> {
    match s.to_ascii_lowercase().as_str() {
        "hachure" => Ok(FillStyle::Hachure),
        "backslash" => Ok(FillStyle::Backslash),
        "cross-hatch" | "crosshatch" | "cross_hatch" => Ok(FillStyle::CrossHatch),
        "horizontal" => Ok(FillStyle::Horizontal),
        "vertical" => Ok(FillStyle::Vertical),
        "solid" => Ok(FillStyle::Solid),
        "zigzag" => Ok(FillStyle::Zigzag),
        _ => Err(format!(
            "unknown fillStyle `{s}` (hachure|backslash|cross-hatch|horizontal|vertical|solid|zigzag)"
        )),
    }
}

pub fn parse_stroke_style(s: &str) -> Result<StrokeStyle, String> {
    match s.to_ascii_lowercase().as_str() {
        "solid" => Ok(StrokeStyle::Solid),
        "dashed" => Ok(StrokeStyle::Dashed),
        "dotted" => Ok(StrokeStyle::Dotted),
        _ => Err(format!("unknown strokeStyle `{s}` (solid|dashed|dotted)")),
    }
}

pub fn parse_roundness(v: &Value) -> Result<Option<Roundness>, String> {
    match v {
        Value::Null | Value::Bool(false) => Ok(None),
        Value::Bool(true) => Ok(Some(Roundness {
            kind: RoundnessType::AdaptiveRadius,
            value: None,
        })),
        Value::String(s) => match s.to_ascii_lowercase().as_str() {
            "none" | "sharp" => Ok(None),
            "round" | "adaptive" | "adaptiveradius" => Ok(Some(Roundness {
                kind: RoundnessType::AdaptiveRadius,
                value: None,
            })),
            "proportional" | "proportionalradius" => Ok(Some(Roundness {
                kind: RoundnessType::ProportionalRadius,
                value: None,
            })),
            "legacy" => Ok(Some(Roundness {
                kind: RoundnessType::Legacy,
                value: None,
            })),
            _ => Err(format!(
                "unknown roundness `{s}` (sharp|round|adaptive|proportional|legacy)"
            )),
        },
        Value::Number(n) => {
            let val = n.as_f64().ok_or("roundness number must be finite")?;
            if val <= 0.0 {
                Ok(None)
            } else {
                Ok(Some(Roundness {
                    kind: RoundnessType::AdaptiveRadius,
                    value: Some(val),
                }))
            }
        }
        Value::Object(_) => serde_json::from_value::<Roundness>(v.clone())
            .map(Some)
            .map_err(|e| format!("invalid roundness: {e}")),
        _ => Err("roundness must be bool, string, number, null, or {type, value?}".into()),
    }
}

pub fn normalize_color(s: &str) -> String {
    let t = s.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("transparent") {
        "transparent".to_string()
    } else {
        t.to_string()
    }
}

pub fn parse_points(v: &Value) -> Result<Vec<[f64; 2]>, String> {
    let arr = v.as_array().ok_or("`points` must be an array of [x, y]")?;
    let mut out = Vec::with_capacity(arr.len());
    for (i, pt) in arr.iter().enumerate() {
        let pair = pt
            .as_array()
            .filter(|a| a.len() == 2)
            .ok_or_else(|| format!("points[{i}] must be [x, y]"))?;
        let x = f64_of(&pair[0]).ok_or_else(|| format!("points[{i}][0] must be a number"))?;
        let y = f64_of(&pair[1]).ok_or_else(|| format!("points[{i}][1] must be a number"))?;
        out.push([x, y]);
    }
    Ok(out)
}
