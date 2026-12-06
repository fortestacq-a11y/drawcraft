//! Property reading and mutation: `element.set`, `element.get`.

use drawcraft_core::binding::update_bound_elements;
use drawcraft_core::text::{
    get_line_height, measure_text, normalize_text, update_bound_text_for_container,
    DEFAULT_FONT_FAMILY, DEFAULT_FONT_SIZE,
};
use serde_json::{json, Value};

use crate::cmd::CommandSpec;
use crate::inspect::{element_by_id_json, InspectOptions};
use crate::interaction::now_ms;
use crate::params::{
    f64_of, id_of, normalize_color, parse_fill_style, parse_points, parse_roundness,
    parse_stroke_style, str_req, targets,
};
use crate::session::Session;
use crate::spec;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "element.set",
            "Set element properties",
            "{ids?, props ({x?, y?, width?, height?, angle?, strokeColor?, backgroundColor?, fillStyle?, strokeWidth?, strokeStyle?, roughness?, opacity?, roundness?, locked?, text?, fontSize?, fontFamily?, textAlign?, verticalAlign?, name?, frameId?, startArrowhead?, endArrowhead?, elbowed?, points?, link?, customData?})}",
            true,
            set_elements
        ),
        spec!(
            "element.get",
            "Get element JSON",
            "{id, fields?, outline?}",
            false,
            get_element
        ),
    ]
}

const VALID_PROPS: &[&str] = &[
    "x",
    "y",
    "width",
    "height",
    "angle",
    "strokeColor",
    "backgroundColor",
    "fillStyle",
    "strokeWidth",
    "strokeStyle",
    "roughness",
    "opacity",
    "roundness",
    "locked",
    "text",
    "fontSize",
    "fontFamily",
    "textAlign",
    "verticalAlign",
    "lineHeight",
    "name",
    "frameId",
    "startArrowhead",
    "endArrowhead",
    "elbowed",
    "points",
    "link",
    "customData",
];

fn set_elements(session: &mut Session, p: &Value) -> Result<Value, String> {
    let props = p
        .get("props")
        .filter(|v| v.is_object())
        .ok_or_else(|| "element.set: `props` (object) is required".to_string())?;
    let ids = targets(&session.ctrl.scene, p, "element.set")?;
    apply_props(session, &ids, props)?;
    Ok(json!({ "ok": true, "ids": ids }))
}

pub fn apply_props(session: &mut Session, ids: &[String], props: &Value) -> Result<(), String> {
    let map = props
        .as_object()
        .ok_or_else(|| "`props` must be an object".to_string())?;
    if map.is_empty() {
        return Err("`props` must not be empty".into());
    }
    for k in map.keys() {
        if !VALID_PROPS.contains(&k.as_str()) {
            return Err(format!(
                "element.set: unknown property `{k}` (valid: {})",
                VALID_PROPS.join(", ")
            ));
        }
    }
    if let Some(Value::String(fid)) = map.get("frameId") {
        if !fid.is_empty()
            && !session
                .ctrl
                .scene
                .elements
                .iter()
                .any(|e| !e.is_deleted && e.id == *fid && e.is_frame_like())
        {
            return Err(format!("element.set: no such frame `{fid}`"));
        }
    }

    let now = now_ms();
    let mut touched_containers = Vec::new();
    for id in ids {
        let nonce = session.ctrl.scene.next_nonce();
        let el = session
            .ctrl
            .scene
            .elements
            .iter_mut()
            .find(|e| !e.is_deleted && &e.id == id)
            .ok_or_else(|| format!("no such element `{id}`"))?;

        let mut text_dirty = false;
        for (k, v) in map {
            match k.as_str() {
                "x" => {
                    el.x = f64_of(v).ok_or("`x` must be a finite number")?;
                }
                "y" => {
                    el.y = f64_of(v).ok_or("`y` must be a finite number")?;
                }
                "width" => {
                    el.width = f64_of(v).ok_or("`width` must be a finite number")?.max(0.0);
                }
                "height" => {
                    el.height = f64_of(v)
                        .ok_or("`height` must be a finite number")?
                        .max(0.0);
                }
                "angle" => {
                    el.angle = f64_of(v).ok_or("`angle` must be a finite number")?;
                }
                "strokeColor" => {
                    let s = v.as_str().ok_or("`strokeColor` must be a string")?;
                    el.stroke_color = normalize_color(s);
                }
                "backgroundColor" => {
                    let s = v.as_str().ok_or("`backgroundColor` must be a string")?;
                    el.background_color = normalize_color(s);
                }
                "fillStyle" => {
                    let s = v.as_str().ok_or("`fillStyle` must be a string")?;
                    el.fill_style = parse_fill_style(s)?;
                }
                "strokeWidth" => {
                    el.stroke_width = f64_of(v)
                        .ok_or("`strokeWidth` must be a finite number")?
                        .max(0.25);
                }
                "strokeStyle" => {
                    let s = v.as_str().ok_or("`strokeStyle` must be a string")?;
                    el.stroke_style = parse_stroke_style(s)?;
                }
                "roughness" => {
                    el.roughness = v
                        .as_i64()
                        .ok_or("`roughness` must be an integer (0..4)")?
                        .clamp(0, 4);
                }
                "opacity" => {
                    el.opacity = v
                        .as_i64()
                        .ok_or("`opacity` must be an integer (0..100)")?
                        .clamp(0, 100);
                }
                "roundness" => {
                    el.roundness = parse_roundness(v)?;
                }
                "locked" => {
                    el.locked = v.as_bool().ok_or("`locked` must be a boolean")?;
                }
                "text" => {
                    let raw = v.as_str().ok_or("`text` must be a string")?;
                    let norm = normalize_text(raw);
                    el.text = Some(norm.clone());
                    el.original_text = Some(norm);
                    text_dirty = true;
                }
                "fontSize" => {
                    let fs = f64_of(v)
                        .ok_or("`fontSize` must be a finite number")?
                        .max(4.0);
                    el.font_size = Some(fs);
                    text_dirty = true;
                }
                "fontFamily" => {
                    let ff = v.as_i64().ok_or("`fontFamily` must be an integer id")?;
                    el.font_family = Some(ff);
                    text_dirty = true;
                }
                "textAlign" => {
                    let s = v.as_str().ok_or("`textAlign` must be a string")?;
                    el.text_align = Some(s.to_string());
                }
                "verticalAlign" => {
                    let s = v.as_str().ok_or("`verticalAlign` must be a string")?;
                    el.vertical_align = Some(s.to_string());
                }
                "lineHeight" => {
                    let lh = f64_of(v)
                        .ok_or("`lineHeight` must be a finite number")?
                        .max(0.5);
                    el.line_height = Some(lh);
                    text_dirty = true;
                }
                "name" => {
                    el.name = match v {
                        Value::Null => None,
                        Value::String(s) => Some(s.clone()),
                        _ => return Err("`name` must be a string or null".into()),
                    };
                }
                "frameId" => {
                    el.frame_id = match v {
                        Value::Null => None,
                        Value::String(s) if !s.is_empty() => Some(s.clone()),
                        _ => return Err("`frameId` must be a frame id or null".into()),
                    };
                }
                "startArrowhead" => {
                    el.start_arrowhead = match v {
                        Value::Null => None,
                        Value::String(s) if s.eq_ignore_ascii_case("none") => None,
                        Value::String(s) => Some(s.clone()),
                        _ => return Err("`startArrowhead` must be a string or null".into()),
                    };
                }
                "endArrowhead" => {
                    el.end_arrowhead = match v {
                        Value::Null => None,
                        Value::String(s) if s.eq_ignore_ascii_case("none") => None,
                        Value::String(s) => Some(s.clone()),
                        _ => return Err("`endArrowhead` must be a string or null".into()),
                    };
                }
                "elbowed" => {
                    let b = v.as_bool().ok_or("`elbowed` must be a boolean")?;
                    el.elbowed = Some(b);
                }
                "points" => {
                    let pts = parse_points(v)?;
                    let (mut max_x, mut max_y) = (0.0_f64, 0.0_f64);
                    for pt in &pts {
                        max_x = max_x.max(pt[0].abs());
                        max_y = max_y.max(pt[1].abs());
                    }
                    el.points = Some(pts);
                    el.width = max_x;
                    el.height = max_y;
                }
                "link" => {
                    el.link = match v {
                        Value::Null => None,
                        Value::String(s) => Some(s.clone()),
                        _ => return Err("`link` must be a string or null".into()),
                    };
                }
                "customData" => {
                    el.custom_data = if v.is_null() { None } else { Some(v.clone()) };
                }
                _ => {}
            }
        }

        if text_dirty && el.is_text() && el.container_id.is_none() {
            let ff = el.font_family.unwrap_or(DEFAULT_FONT_FAMILY);
            let fs = el.font_size.unwrap_or(DEFAULT_FONT_SIZE);
            let lh = el.line_height.unwrap_or_else(|| get_line_height(ff));
            let t = el.text.as_deref().unwrap_or("");
            let (mw, mh) = measure_text(t, ff, fs, lh);
            el.width = mw.max(8.0);
            el.height = mh.max(fs * lh);
        }
        if let Some(cid) = &el.container_id {
            touched_containers.push(cid.clone());
        }
        el.bump_version(nonce, now);
    }

    let mut nonce = session.ctrl.scene.next_nonce();
    let mut gen = || {
        nonce = nonce.wrapping_mul(48271).max(1);
        nonce & 0x7FFF_FFFF
    };
    update_bound_elements(&mut session.ctrl.scene.elements, ids, &mut gen, now);
    for cid in touched_containers {
        update_bound_text_for_container(&mut session.ctrl.scene.elements, &cid, &mut gen, now);
    }
    session.ctrl.scene.bump_static_revision();
    Ok(())
}

fn get_element(session: &mut Session, p: &Value) -> Result<Value, String> {
    let raw = str_req(p, "element.get", "id")?;
    let id = id_of(&Value::String(raw.to_string())).ok_or("element.get: invalid `id`")?;
    let opts = InspectOptions::parse(p)?;
    element_by_id_json(&session.ctrl.scene, &id, &opts)
}
