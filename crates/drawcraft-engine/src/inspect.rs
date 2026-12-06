//! JSON inspection of DrawCraft scenes and elements (with `fields` and `outline` filtering).

use std::collections::BTreeSet;

use drawcraft_core::{get_element_bounds, Element, Scene};
use serde_json::{json, Map, Value};

use crate::session::Session;

pub const ELEMENT_KEYS: &[&str] = &[
    "id",
    "type",
    "x",
    "y",
    "width",
    "height",
    "angle",
    "bounds",
    "strokeColor",
    "backgroundColor",
    "fillStyle",
    "strokeWidth",
    "strokeStyle",
    "roughness",
    "opacity",
    "roundness",
    "locked",
    "groupIds",
    "frameId",
    "containerId",
    "boundElements",
    "points",
    "elbowed",
    "startBinding",
    "endBinding",
    "startArrowhead",
    "endArrowhead",
    "text",
    "fontSize",
    "fontFamily",
    "textAlign",
    "verticalAlign",
    "lineHeight",
    "labelPosition",
    "fileId",
    "name",
    "link",
    "customData",
];

#[derive(Clone, Debug, Default)]
pub struct InspectOptions {
    pub fields: Option<BTreeSet<String>>,
    pub outline: bool,
}

impl InspectOptions {
    pub fn parse(p: &Value) -> Result<Self, String> {
        let outline = match p.get("outline") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err("`outline` must be a boolean".into()),
        };
        let fields = match p.get("fields") {
            None | Some(Value::Null) => None,
            Some(Value::Array(arr)) => {
                if outline {
                    return Err("cannot combine `outline: true` with `fields`".into());
                }
                let mut set = BTreeSet::new();
                for item in arr {
                    let k = item
                        .as_str()
                        .ok_or_else(|| "`fields` must be an array of strings".to_string())?;
                    if !ELEMENT_KEYS.contains(&k) {
                        return Err(format!(
                            "unknown field `{k}` (valid fields: {})",
                            ELEMENT_KEYS.join(", ")
                        ));
                    }
                    set.insert(k.to_string());
                }
                Some(set)
            }
            Some(_) => return Err("`fields` must be an array of strings".into()),
        };
        Ok(Self { fields, outline })
    }
}

fn truncate_text(s: &str, max_chars: usize) -> String {
    let mut iter = s.chars();
    let prefix: String = iter.by_ref().take(max_chars).collect();
    if iter.next().is_some() {
        format!("{prefix}...")
    } else {
        prefix
    }
}

pub fn element_json(_scene: &Scene, el: &Element, options: &InspectOptions) -> Value {
    if options.outline {
        let mut obj = Map::new();
        obj.insert("id".into(), json!(el.id));
        obj.insert("type".into(), json!(el.kind));
        obj.insert("x".into(), json!(el.x));
        obj.insert("y".into(), json!(el.y));
        obj.insert("width".into(), json!(el.width));
        obj.insert("height".into(), json!(el.height));
        if let Some(name) = &el.name {
            obj.insert("name".into(), json!(name));
        }
        if let Some(text) = &el.text {
            obj.insert("text".into(), json!(truncate_text(text, 120)));
        }
        if let Some(fid) = &el.frame_id {
            obj.insert("frameId".into(), json!(fid));
        }
        if let Some(cid) = &el.container_id {
            obj.insert("containerId".into(), json!(cid));
        }
        if !el.group_ids.is_empty() {
            obj.insert("groupIds".into(), json!(el.group_ids));
        }
        return Value::Object(obj);
    }

    let mut full = serde_json::to_value(el)
        .ok()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let b = get_element_bounds(el, true);
    full.insert("bounds".into(), json!([b[0], b[1], b[2], b[3]]));

    // Strip noisy internal versioning keys unless fields explicitly omits nothing? Keep compact.
    for noisy in ["version", "versionNonce", "updated", "seed", "isDeleted"] {
        full.remove(noisy);
    }

    match &options.fields {
        Some(allowed) => {
            let mut filtered = Map::new();
            filtered.insert("id".into(), json!(el.id));
            for k in allowed {
                if k == "id" {
                    continue;
                }
                if let Some(v) = full.get(k) {
                    filtered.insert(k.clone(), v.clone());
                }
            }
            Value::Object(filtered)
        }
        None => Value::Object(full),
    }
}

pub fn element_by_id_json(
    scene: &Scene,
    id: &str,
    options: &InspectOptions,
) -> Result<Value, String> {
    let el = scene
        .elements
        .iter()
        .find(|e| !e.is_deleted && e.id == id)
        .ok_or_else(|| format!("no such element `{id}`"))?;
    Ok(element_json(scene, el, options))
}

pub fn scene_json(session: &Session, options: &InspectOptions) -> Value {
    let scene = &session.ctrl.scene;
    let elements: Vec<Value> = scene
        .non_deleted_elements()
        .map(|el| element_json(scene, el, options))
        .collect();
    let mut selection: Vec<&String> = scene.selected_element_ids.iter().collect();
    selection.sort();
    let content_bounds = scene
        .content_bounds()
        .map(|b| json!([b[0], b[1], b[2], b[3]]))
        .unwrap_or(Value::Null);
    let file_ids: Vec<&String> = {
        let mut keys: Vec<&String> = scene.files.keys().collect();
        keys.sort();
        keys
    };
    json!({
        "name": session.display_name(),
        "path": session.current_file_path.as_ref().map(|p| p.display().to_string()),
        "dirty": session.dirty(),
        "elementCount": elements.len(),
        "selection": selection,
        "selectedGroups": scene.selected_group_ids.iter().collect::<Vec<_>>(),
        "darkMode": scene.dark_mode,
        "viewBackgroundColor": scene.view_background_color,
        "gridModeEnabled": scene.grid_mode_enabled,
        "objectsSnapModeEnabled": scene.objects_snap_mode_enabled,
        "camera": {
            "scrollX": scene.camera.scroll_x,
            "scrollY": scene.camera.scroll_y,
            "zoom": scene.camera.zoom,
        },
        "contentBounds": content_bounds,
        "fileIds": file_ids,
        "undoCount": session.ctrl.history.undo_len(),
        "redoCount": session.ctrl.history.redo_len(),
        "elements": elements,
    })
}
