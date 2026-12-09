//! Element creation commands: `element.create`, `frame.create`, `text.create`, `arrow.connect`, `image.place`.

use std::collections::HashSet;

use base64::Engine as _;
use drawcraft_core::binding::{bind_arrow_endpoint, update_bound_elements};
use drawcraft_core::bounds::element_center_point;
use drawcraft_core::elbow::update_elbow_arrow_route;
use drawcraft_core::frame::add_elements_to_frame;
use drawcraft_core::text::{
    get_line_height, is_valid_text_container, measure_text, normalize_text,
    update_bound_text_for_container, DEFAULT_BOUND_TEXT_LABEL_POSITION,
};
use drawcraft_core::{BoundElement, Element, Roundness, RoundnessType, DEFAULT_ADAPTIVE_RADIUS};
use drawcraft_render::{decode_raster_bytes, encode_data_url};
use serde_json::{json, Value};

use crate::cmd::props::apply_props;
use crate::cmd::CommandSpec;
use crate::file_access;
use crate::interaction::{now_ms, random_id, random_seed};
use crate::params::{
    boolean, id_of, int, normalize_color, num, parse_fill_style, parse_points, parse_roundness,
    parse_stroke_style, str_opt, str_req,
};
use crate::session::Session;
use crate::spec;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "element.create",
            "Create element",
            "{type (rectangle|diamond|ellipse|arrow|line|freedraw|text|frame|stickynote), x?, y?, width?, height?, text?, points?, strokeColor?, backgroundColor?, fillStyle?, strokeWidth?, strokeStyle?, roughness?, opacity?, roundness?, fontSize?, fontFamily?, textAlign?, frameId?, containerId?, name?, startArrowhead?, endArrowhead?, elbowed?, select?, props?}",
            true,
            create_element
        ),
        spec!(
            "frame.create",
            "Create frame",
            "{x?, y?, width?, height?, name?, children? ([ids]), select?}",
            true,
            create_frame
        ),
        spec!(
            "text.create",
            "Create text or container label",
            "{text, x?, y?, containerId?, fontSize?, fontFamily?, textAlign?, strokeColor?, select?}",
            true,
            create_text
        ),
        spec!(
            "arrow.connect",
            "Connect two elements with a bound arrow",
            "{from (element id), to (element id), label?, elbowed?, startArrowhead?, endArrowhead?, strokeColor?, strokeWidth?, strokeStyle?, select?}",
            true,
            connect_arrow
        ),
        spec!(
            "image.place",
            "Place an image element from disk or base64",
            "{path | data (base64), mimeType?, x?, y?, width?, height?, select?}",
            true,
            place_image
        ),
    ]
}

fn new_base_element(session: &mut Session, kind: &str) -> Element {
    let mut el = Element {
        id: random_id(),
        kind: kind.to_string(),
        stroke_color: session.ctrl.current_stroke_color.clone(),
        background_color: session.ctrl.current_background_color.clone(),
        fill_style: session.ctrl.current_fill_style,
        stroke_width: session.ctrl.current_stroke_width,
        stroke_style: session.ctrl.current_stroke_style,
        roughness: session.ctrl.current_roughness,
        opacity: session.ctrl.current_opacity,
        seed: random_seed(),
        version: 1,
        version_nonce: session.ctrl.scene.next_nonce(),
        updated: now_ms(),
        created: Some(now_ms()),
        ..Default::default()
    };
    if matches!(
        kind,
        "rectangle" | "triangle" | "diamond" | "line" | "arrow"
    ) && !session.ctrl.current_roundness_sharp
    {
        el.roundness = Some(Roundness {
            kind: RoundnessType::AdaptiveRadius,
            value: Some(DEFAULT_ADAPTIVE_RADIUS),
        });
    } else if kind == "ellipse" {
        el.roundness = Some(Roundness {
            kind: RoundnessType::ProportionalRadius,
            value: None,
        });
    }
    el
}

fn create_element(session: &mut Session, p: &Value) -> Result<Value, String> {
    let raw_kind = str_req(p, "element.create", "type")?;
    let kind = match raw_kind.to_ascii_lowercase().as_str() {
        "rect" | "rectangle" => "rectangle",
        "triangle" => "triangle",
        "diamond" => "diamond",
        "ellipse" | "circle" => "ellipse",
        "arrow" => "arrow",
        "line" => "line",
        "freedraw" | "draw" => "freedraw",
        "text" => "text",
        "frame" => "frame",
        "stickynote" => "stickynote",
        other => {
            return Err(format!(
                "element.create: unsupported type `{other}` (rectangle|diamond|ellipse|arrow|line|freedraw|text|frame|stickynote)"
            ))
        }
    };

    let mut el = new_base_element(session, kind);
    el.x = num(p, "x").unwrap_or(0.0);
    el.y = num(p, "y").unwrap_or(0.0);

    match kind {
        "text" => {
            let text = str_opt(p, "text").unwrap_or("Text");
            let norm = normalize_text(text);
            let ff = int(p, "fontFamily").unwrap_or(session.ctrl.current_font_family);
            let fs = num(p, "fontSize").unwrap_or(session.ctrl.current_font_size);
            let lh = get_line_height(ff);
            let (mw, mh) = measure_text(&norm, ff, fs, lh);
            el.text = Some(norm.clone());
            el.original_text = Some(norm);
            el.font_family = Some(ff);
            el.font_size = Some(fs);
            el.line_height = Some(lh);
            el.text_align = Some(
                str_opt(p, "textAlign")
                    .unwrap_or(session.ctrl.current_text_align.as_str())
                    .to_string(),
            );
            el.vertical_align = Some("top".to_string());
            el.auto_resize = Some(true);
            el.background_color = "transparent".to_string();
            el.width = num(p, "width").unwrap_or(mw.max(8.0));
            el.height = num(p, "height").unwrap_or(mh.max(fs * lh));
            if let Some(cid) = p.get("containerId").and_then(id_of) {
                el.container_id = Some(cid);
                el.text_align = Some("center".to_string());
                el.vertical_align = Some("middle".to_string());
            }
        }
        "line" | "arrow" | "freedraw" => {
            let pts = if let Some(pv) = p.get("points") {
                parse_points(pv)?
            } else {
                let w = num(p, "width").unwrap_or(120.0);
                let h = num(p, "height").unwrap_or(0.0);
                vec![[0.0, 0.0], [w, h]]
            };
            if pts.is_empty() || (pts.len() < 2 && kind != "freedraw") {
                return Err("element.create: linear/freedraw element requires points".into());
            }
            let (mut max_x, mut max_y) = (0.0_f64, 0.0_f64);
            let (mut min_x, mut min_y) = (f64::INFINITY, f64::INFINITY);
            for pt in &pts {
                min_x = min_x.min(pt[0]);
                min_y = min_y.min(pt[1]);
                max_x = max_x.max(pt[0]);
                max_y = max_y.max(pt[1]);
            }
            let norm_pts: Vec<[f64; 2]> = pts
                .iter()
                .map(|pt| [pt[0] - min_x, pt[1] - min_y])
                .collect();
            el.x += min_x;
            el.y += min_y;
            el.width = (max_x - min_x).abs();
            el.height = (max_y - min_y).abs();
            el.points = Some(norm_pts);
            if kind == "arrow" {
                el.end_arrowhead = Some(str_opt(p, "endArrowhead").unwrap_or("arrow").to_string());
                el.start_arrowhead = str_opt(p, "startArrowhead").map(str::to_string);
                el.elbowed = boolean(p, "elbowed");
            }
        }
        "frame" => {
            el.width = num(p, "width").unwrap_or(400.0).max(1.0);
            el.height = num(p, "height").unwrap_or(300.0).max(1.0);
            el.name = str_opt(p, "name").map(str::to_string);
            el.background_color = "transparent".to_string();
            el.roundness = None;
        }
        _ => {
            el.width = num(p, "width").unwrap_or(160.0).max(1.0);
            el.height = num(p, "height").unwrap_or(100.0).max(1.0);
        }
    }

    if let Some(c) = str_opt(p, "strokeColor") {
        el.stroke_color = normalize_color(c);
    }
    if let Some(c) = str_opt(p, "backgroundColor") {
        el.background_color = normalize_color(c);
    }
    if let Some(fs) = str_opt(p, "fillStyle") {
        el.fill_style = parse_fill_style(fs)?;
    }
    if let Some(sw) = num(p, "strokeWidth") {
        el.stroke_width = sw.max(0.25);
    }
    if let Some(ss) = str_opt(p, "strokeStyle") {
        el.stroke_style = parse_stroke_style(ss)?;
    }
    if let Some(r) = int(p, "roughness") {
        el.roughness = r.clamp(0, 4);
    }
    if let Some(op) = int(p, "opacity") {
        el.opacity = op.clamp(0, 100);
    }
    if let Some(rn) = p.get("roundness") {
        el.roundness = parse_roundness(rn)?;
    }
    if let Some(name) = str_opt(p, "name") {
        el.name = Some(name.to_string());
    }

    let id = el.id.clone();
    let container_id = el.container_id.clone();
    let frame_id = p.get("frameId").and_then(id_of);
    let select = boolean(p, "select").unwrap_or(true);

    if let Some(ref cid) = container_id {
        let container = session
            .ctrl
            .scene
            .elements
            .iter()
            .find(|e| !e.is_deleted && e.id == *cid)
            .ok_or_else(|| format!("element.create: no such container `{cid}`"))?;
        if !is_valid_text_container(container) {
            return Err(format!(
                "element.create: `{cid}` ({}) cannot contain bound text",
                container.kind
            ));
        }
    }
    if let Some(ref fid) = frame_id {
        if !session
            .ctrl
            .scene
            .elements
            .iter()
            .any(|e| !e.is_deleted && e.id == *fid && e.is_frame_like())
        {
            return Err(format!("element.create: no such frame `{fid}`"));
        }
    }

    session.ctrl.scene.elements.push(el);

    if let Some(props) = p.get("props") {
        if !props.is_null() {
            apply_props(session, std::slice::from_ref(&id), props)?;
        }
    }

    if let Some(cid) = container_id {
        let now = now_ms();
        let nonce = session.ctrl.scene.next_nonce();
        if let Some(container) = session
            .ctrl
            .scene
            .elements
            .iter_mut()
            .find(|e| !e.is_deleted && e.id == cid)
        {
            let list = container.bound_elements.get_or_insert_with(Vec::new);
            if !list.iter().any(|b| b.id == id) {
                list.push(BoundElement {
                    id: id.clone(),
                    kind: "text".to_string(),
                });
            }
            container.bump_version(nonce, now);
        }
        let mut s_nonce = session.ctrl.scene.next_nonce();
        let mut gen = || {
            s_nonce = s_nonce.wrapping_mul(48271).max(1);
            s_nonce & 0x7FFF_FFFF
        };
        update_bound_text_for_container(&mut session.ctrl.scene.elements, &cid, &mut gen, now);
    }

    if let Some(fid) = frame_id {
        let now = now_ms();
        let mut nonce = session.ctrl.scene.next_nonce();
        let mut gen = || {
            nonce = nonce.wrapping_mul(48271).max(1);
            nonce & 0x7FFF_FFFF
        };
        add_elements_to_frame(
            &mut session.ctrl.scene.elements,
            std::slice::from_ref(&id),
            &fid,
            &mut gen,
            now,
        );
    }

    if select {
        session.ctrl.scene.selected_element_ids = HashSet::from([id.clone()]);
        session.ctrl.scene.normalize_group_selection();
    }
    session.ctrl.scene.bump_static_revision();
    Ok(json!({ "id": id }))
}

fn create_frame(session: &mut Session, p: &Value) -> Result<Value, String> {
    let mut el = new_base_element(session, "frame");
    el.x = num(p, "x").unwrap_or(0.0);
    el.y = num(p, "y").unwrap_or(0.0);
    el.width = num(p, "width").unwrap_or(640.0).max(1.0);
    el.height = num(p, "height").unwrap_or(480.0).max(1.0);
    el.name = str_opt(p, "name").map(str::to_string);
    el.background_color = "transparent".to_string();
    el.roundness = None;

    let id = el.id.clone();
    session.ctrl.scene.elements.push(el);

    if let Some(children) = p.get("children").and_then(Value::as_array) {
        let child_ids: Vec<String> = children.iter().filter_map(id_of).collect();
        if !child_ids.is_empty() {
            let now = now_ms();
            let mut nonce = session.ctrl.scene.next_nonce();
            let mut gen = || {
                nonce = nonce.wrapping_mul(48271).max(1);
                nonce & 0x7FFF_FFFF
            };
            add_elements_to_frame(
                &mut session.ctrl.scene.elements,
                &child_ids,
                &id,
                &mut gen,
                now,
            );
        }
    }

    if boolean(p, "select").unwrap_or(true) {
        session.ctrl.scene.selected_element_ids = HashSet::from([id.clone()]);
        session.ctrl.scene.normalize_group_selection();
    }
    session.ctrl.scene.bump_static_revision();
    Ok(json!({ "id": id }))
}

fn create_text(session: &mut Session, p: &Value) -> Result<Value, String> {
    let text = str_req(p, "text.create", "text")?;
    let mut obj = serde_json::Map::new();
    obj.insert("type".into(), json!("text"));
    obj.insert("text".into(), json!(text));
    for k in [
        "x",
        "y",
        "containerId",
        "fontSize",
        "fontFamily",
        "textAlign",
        "strokeColor",
        "select",
    ] {
        if let Some(v) = p.get(k) {
            obj.insert(k.into(), v.clone());
        }
    }
    create_element(session, &Value::Object(obj))
}

fn connect_arrow(session: &mut Session, p: &Value) -> Result<Value, String> {
    let from_id = p
        .get("from")
        .and_then(id_of)
        .ok_or_else(|| "arrow.connect: `from` (element id) is required".to_string())?;
    let to_id = p
        .get("to")
        .and_then(id_of)
        .ok_or_else(|| "arrow.connect: `to` (element id) is required".to_string())?;

    let from_el = session
        .ctrl
        .scene
        .elements
        .iter()
        .find(|e| !e.is_deleted && e.id == from_id)
        .cloned()
        .ok_or_else(|| format!("arrow.connect: no such element `{from_id}`"))?;
    let to_el = session
        .ctrl
        .scene
        .elements
        .iter()
        .find(|e| !e.is_deleted && e.id == to_id)
        .cloned()
        .ok_or_else(|| format!("arrow.connect: no such element `{to_id}`"))?;

    let c1 = element_center_point(&from_el);
    let c2 = element_center_point(&to_el);
    let mut arrow = new_base_element(session, "arrow");
    arrow.x = c1[0];
    arrow.y = c1[1];
    arrow.width = (c2[0] - c1[0]).abs();
    arrow.height = (c2[1] - c1[1]).abs();
    arrow.points = Some(vec![[0.0, 0.0], [c2[0] - c1[0], c2[1] - c1[1]]]);
    arrow.end_arrowhead = Some(str_opt(p, "endArrowhead").unwrap_or("arrow").to_string());
    arrow.start_arrowhead = str_opt(p, "startArrowhead").map(str::to_string);
    if let Some(elb) = boolean(p, "elbowed") {
        arrow.elbowed = Some(elb);
        if elb {
            arrow.roundness = None;
        }
    }
    if let Some(c) = str_opt(p, "strokeColor") {
        arrow.stroke_color = normalize_color(c);
    }
    if let Some(sw) = num(p, "strokeWidth") {
        arrow.stroke_width = sw.max(0.25);
    }
    if let Some(ss) = str_opt(p, "strokeStyle") {
        arrow.stroke_style = parse_stroke_style(ss)?;
    }

    let arrow_id = arrow.id.clone();
    let arrow_idx = session.ctrl.scene.elements.len();
    session.ctrl.scene.elements.push(arrow);

    let now = now_ms();
    let zoom = session.ctrl.scene.camera.zoom;
    let mut nonce = session.ctrl.scene.next_nonce();
    let mut gen = || {
        nonce = nonce.wrapping_mul(48271).max(1);
        nonce & 0x7FFF_FFFF
    };
    bind_arrow_endpoint(
        &mut session.ctrl.scene.elements,
        arrow_idx,
        true,
        &from_id,
        "orbit",
        Some(c1),
        zoom,
        &mut gen,
        now,
    );
    bind_arrow_endpoint(
        &mut session.ctrl.scene.elements,
        arrow_idx,
        false,
        &to_id,
        "orbit",
        Some(c2),
        zoom,
        &mut gen,
        now,
    );
    update_bound_elements(
        &mut session.ctrl.scene.elements,
        &[from_id, to_id],
        &mut gen,
        now,
    );
    if session.ctrl.scene.elements[arrow_idx].is_elbow_arrow() {
        let copy = session.ctrl.scene.elements.clone();
        update_elbow_arrow_route(
            &mut session.ctrl.scene.elements[arrow_idx],
            &copy,
            false,
            zoom,
        );
    }

    let mut label_id: Option<String> = None;
    if let Some(label_text) = str_opt(p, "label").filter(|s| !s.is_empty()) {
        let mut lbl = new_base_element(session, "text");
        let norm = normalize_text(label_text);
        let ff = session.ctrl.current_font_family;
        let fs = session.ctrl.current_font_size;
        let lh = get_line_height(ff);
        let (mw, mh) = measure_text(&norm, ff, fs, lh);
        lbl.text = Some(norm.clone());
        lbl.original_text = Some(norm);
        lbl.font_family = Some(ff);
        lbl.font_size = Some(fs);
        lbl.line_height = Some(lh);
        lbl.text_align = Some("center".to_string());
        lbl.vertical_align = Some("middle".to_string());
        lbl.auto_resize = Some(true);
        lbl.background_color = "transparent".to_string();
        lbl.width = mw.max(8.0);
        lbl.height = mh.max(fs * lh);
        lbl.container_id = Some(arrow_id.clone());
        lbl.label_position = Some(DEFAULT_BOUND_TEXT_LABEL_POSITION);
        let lid = lbl.id.clone();
        session.ctrl.scene.elements.push(lbl);
        if let Some(a) = session.ctrl.scene.elements.get_mut(arrow_idx) {
            a.bound_elements
                .get_or_insert_with(Vec::new)
                .push(BoundElement {
                    id: lid.clone(),
                    kind: "text".to_string(),
                });
        }
        update_bound_text_for_container(&mut session.ctrl.scene.elements, &arrow_id, &mut gen, now);
        label_id = Some(lid);
    }

    if boolean(p, "select").unwrap_or(true) {
        session.ctrl.scene.selected_element_ids = HashSet::from([arrow_id.clone()]);
        session.ctrl.scene.normalize_group_selection();
    }
    session.ctrl.scene.bump_static_revision();
    Ok(json!({ "id": arrow_id, "labelId": label_id }))
}

fn normalize_image_mime(raw: &str) -> Result<String, String> {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "image/png" | "image/jpeg" | "image/jpg" | "image/webp" | "image/gif" | "image/bmp" => {
            Ok(lower)
        }
        _ => Err(format!(
            "image.place: unsupported mimeType `{raw}` (allowed: png, jpeg, webp, gif, bmp)"
        )),
    }
}

fn place_image(session: &mut Session, p: &Value) -> Result<Value, String> {
    let (bytes, mime) = if let Some(path) = str_opt(p, "path") {
        let bytes = file_access::read(path)?;
        let ext = std::path::Path::new(path)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("png")
            .to_ascii_lowercase();
        let raw_mime = str_opt(p, "mimeType")
            .map(str::to_string)
            .unwrap_or_else(|| match ext.as_str() {
                "jpg" | "jpeg" => "image/jpeg".to_string(),
                "webp" => "image/webp".to_string(),
                "gif" => "image/gif".to_string(),
                "bmp" => "image/bmp".to_string(),
                _ => "image/png".to_string(),
            });
        (bytes, normalize_image_mime(&raw_mime)?)
    } else if let Some(b64) = str_opt(p, "data") {
        let raw = b64.split_once(',').map(|(_, b)| b).unwrap_or(b64);
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(raw.trim())
            .map_err(|e| format!("image.place: bad base64: {e}"))?;
        let raw_mime = str_opt(p, "mimeType").unwrap_or("image/png");
        (bytes, normalize_image_mime(raw_mime)?)
    } else {
        return Err("image.place: pass `path` or `data` (base64)".into());
    };

    let (nat_w, nat_h) = decode_raster_bytes(&bytes)
        .map(|pm| (pm.width() as f64, pm.height() as f64))
        .ok_or_else(|| "image.place: could not decode image bytes".to_string())?;

    let w = num(p, "width").unwrap_or(nat_w).max(1.0);
    let h = num(p, "height")
        .unwrap_or_else(|| nat_h * (w / nat_w.max(1.0)))
        .max(1.0);
    let x = num(p, "x").unwrap_or(0.0);
    let y = num(p, "y").unwrap_or(0.0);
    let file_id = random_id();
    let data_url = encode_data_url(&mime, &bytes);

    session.ctrl.scene.files.insert(
        file_id.clone(),
        drawcraft_core::BinaryFileData {
            mime_type: mime,
            id: file_id.clone(),
            data_url,
            created: now_ms(),
            last_retrieved: None,
        },
    );

    let mut el = new_base_element(session, "image");
    el.x = x;
    el.y = y;
    el.width = w;
    el.height = h;
    el.file_id = Some(file_id.clone());
    el.status = Some("saved".to_string());
    el.scale = Some([1.0, 1.0]);
    el.background_color = "transparent".to_string();

    let id = el.id.clone();
    session.ctrl.scene.elements.push(el);
    if boolean(p, "select").unwrap_or(true) {
        session.ctrl.scene.selected_element_ids = HashSet::from([id.clone()]);
        session.ctrl.scene.normalize_group_selection();
    }
    session.ctrl.scene.bump_static_revision();
    Ok(json!({ "id": id, "fileId": file_id, "width": w, "height": h }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_image_rejects_disallowed_mime_type() {
        // Minimal valid 1x1 PNG encoded as base64.
        let one_by_one_png_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
        let mut s = Session::new();
        let err = s
            .execute(
                "image.place",
                &json!({
                    "data": one_by_one_png_b64,
                    "mimeType": "image/svg+xml"
                }),
            )
            .unwrap_err();
        assert!(err.contains("mimeType"), "{err}");
    }

    #[test]
    fn freedraw_empty_points_is_rejected_and_does_not_create_infinity_coords() {
        let mut s = Session::new();
        let err = s
            .execute("element.create", &json!({"type": "freedraw", "points": []}))
            .unwrap_err();
        assert!(err.contains("points"), "{err}");
        assert_eq!(s.ctrl.scene.elements.len(), 0);
    }
}
