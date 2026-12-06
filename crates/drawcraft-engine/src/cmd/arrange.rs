//! Grouping, Z-order, Frame membership, Alignment, and Distribution commands.

use std::collections::HashSet;

use drawcraft_core::binding::update_bound_elements;
use drawcraft_core::bounds::get_element_bounds;
use drawcraft_core::frame::{add_elements_to_frame, remove_elements_from_frame};
use drawcraft_core::zindex::ZOrderAction;
use serde_json::{json, Value};

use crate::cmd::CommandSpec;
use crate::interaction::{now_ms, random_id};
use crate::params::{id_of, targets};
use crate::session::Session;
use crate::spec;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "group.create",
            "Group elements",
            "{ids?}",
            true,
            group_create
        ),
        spec!(
            "group.ungroup",
            "Ungroup elements",
            "{ids?}",
            true,
            group_ungroup
        ),
        spec!(
            "zorder.front",
            "Bring to front",
            "{ids?}",
            true,
            zorder_front
        ),
        spec!(
            "zorder.forward",
            "Bring forward",
            "{ids?}",
            true,
            zorder_forward
        ),
        spec!(
            "zorder.backward",
            "Send backward",
            "{ids?}",
            true,
            zorder_backward
        ),
        spec!("zorder.back", "Send to back", "{ids?}", true, zorder_back),
        spec!(
            "frame.add",
            "Add elements to frame",
            "{ids?, frame (frame id)}",
            true,
            frame_add
        ),
        spec!(
            "frame.remove",
            "Remove elements from frame",
            "{ids?}",
            true,
            frame_remove
        ),
        spec!("align.left", "Align left", "{ids?}", true, |s, p| align(
            s,
            p,
            Align::Left
        )),
        spec!(
            "align.center",
            "Align horizontal center",
            "{ids?}",
            true,
            |s, p| align(s, p, Align::Center)
        ),
        spec!("align.right", "Align right", "{ids?}", true, |s, p| align(
            s,
            p,
            Align::Right
        )),
        spec!("align.top", "Align top", "{ids?}", true, |s, p| align(
            s,
            p,
            Align::Top
        )),
        spec!(
            "align.middle",
            "Align vertical middle",
            "{ids?}",
            true,
            |s, p| align(s, p, Align::Middle)
        ),
        spec!(
            "align.bottom",
            "Align bottom",
            "{ids?}",
            true,
            |s, p| align(s, p, Align::Bottom)
        ),
        spec!(
            "distribute.horizontal",
            "Distribute horizontally",
            "{ids?}",
            true,
            |s, p| distribute(s, p, true)
        ),
        spec!(
            "distribute.vertical",
            "Distribute vertically",
            "{ids?}",
            true,
            |s, p| distribute(s, p, false)
        ),
    ]
}

fn with_targets_selected(
    session: &mut Session,
    p: &Value,
    cmd: &str,
    f: impl FnOnce(&mut Session) -> bool,
) -> Result<Value, String> {
    let ids = targets(&session.ctrl.scene, p, cmd)?;
    let prev_sel = session.ctrl.scene.selected_element_ids.clone();
    session.ctrl.scene.selected_element_ids = ids.iter().cloned().collect();
    session.ctrl.scene.normalize_group_selection();
    let changed = f(session);
    if p.get("ids").is_some() || p.get("id").is_some() {
        session.ctrl.scene.selected_element_ids = prev_sel;
        session.ctrl.scene.normalize_group_selection();
    }
    Ok(json!({ "ok": changed, "ids": ids }))
}

fn group_create(session: &mut Session, p: &Value) -> Result<Value, String> {
    let gid = random_id();
    let res = with_targets_selected(session, p, "group.create", |s| {
        s.ctrl.scene.group_selected(gid.clone(), now_ms())
    })?;
    Ok(json!({ "ok": res["ok"], "groupId": gid, "ids": res["ids"] }))
}

fn group_ungroup(session: &mut Session, p: &Value) -> Result<Value, String> {
    with_targets_selected(session, p, "group.ungroup", |s| {
        s.ctrl.scene.ungroup_selected(now_ms())
    })
}

fn zorder(
    session: &mut Session,
    p: &Value,
    cmd: &str,
    action: ZOrderAction,
) -> Result<Value, String> {
    with_targets_selected(session, p, cmd, |s| s.ctrl.scene.zindex_action(action))
}

fn zorder_front(session: &mut Session, p: &Value) -> Result<Value, String> {
    zorder(session, p, "zorder.front", ZOrderAction::BringToFront)
}
fn zorder_forward(session: &mut Session, p: &Value) -> Result<Value, String> {
    zorder(session, p, "zorder.forward", ZOrderAction::BringForward)
}
fn zorder_backward(session: &mut Session, p: &Value) -> Result<Value, String> {
    zorder(session, p, "zorder.backward", ZOrderAction::SendBackward)
}
fn zorder_back(session: &mut Session, p: &Value) -> Result<Value, String> {
    zorder(session, p, "zorder.back", ZOrderAction::SendToBack)
}

fn frame_add(session: &mut Session, p: &Value) -> Result<Value, String> {
    let frame_id = p
        .get("frame")
        .and_then(id_of)
        .ok_or_else(|| "frame.add: `frame` (frame id) is required".to_string())?;
    if !session
        .ctrl
        .scene
        .elements
        .iter()
        .any(|e| !e.is_deleted && e.id == frame_id && e.is_frame_like())
    {
        return Err(format!("frame.add: no such frame `{frame_id}`"));
    }
    let ids = targets(&session.ctrl.scene, p, "frame.add")?;
    let now = now_ms();
    let mut nonce = session.ctrl.scene.next_nonce();
    let mut gen = || {
        nonce = nonce.wrapping_mul(48271).max(1);
        nonce & 0x7FFF_FFFF
    };
    add_elements_to_frame(
        &mut session.ctrl.scene.elements,
        &ids,
        &frame_id,
        &mut gen,
        now,
    );
    session.ctrl.scene.bump_static_revision();
    Ok(json!({ "ok": true, "frame": frame_id, "ids": ids }))
}

fn frame_remove(session: &mut Session, p: &Value) -> Result<Value, String> {
    let ids = targets(&session.ctrl.scene, p, "frame.remove")?;
    let set: HashSet<String> = ids.iter().cloned().collect();
    let now = now_ms();
    let mut nonce = session.ctrl.scene.next_nonce();
    let mut gen = || {
        nonce = nonce.wrapping_mul(48271).max(1);
        nonce & 0x7FFF_FFFF
    };
    remove_elements_from_frame(&mut session.ctrl.scene.elements, &set, &mut gen, now);
    session.ctrl.scene.bump_static_revision();
    Ok(json!({ "ok": true, "ids": ids }))
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

fn align(session: &mut Session, p: &Value, mode: Align) -> Result<Value, String> {
    let ids = targets(&session.ctrl.scene, p, "align")?;
    if ids.len() < 2 {
        return Err("align requires at least 2 elements".into());
    }
    let mut bounds_list: Vec<(String, [f64; 4])> = Vec::with_capacity(ids.len());
    for id in &ids {
        if let Some(el) =
            session.ctrl.scene.elements.iter().find(|e| {
                !e.is_deleted && &e.id == id && !(e.is_text() && e.container_id.is_some())
            })
        {
            bounds_list.push((id.clone(), get_element_bounds(el, true)));
        }
    }
    if bounds_list.len() < 2 {
        return Err("align requires at least 2 top-level elements".into());
    }
    let min_x = bounds_list
        .iter()
        .map(|(_, b)| b[0])
        .fold(f64::INFINITY, f64::min);
    let min_y = bounds_list
        .iter()
        .map(|(_, b)| b[1])
        .fold(f64::INFINITY, f64::min);
    let max_x = bounds_list
        .iter()
        .map(|(_, b)| b[2])
        .fold(f64::NEG_INFINITY, f64::max);
    let max_y = bounds_list
        .iter()
        .map(|(_, b)| b[3])
        .fold(f64::NEG_INFINITY, f64::max);

    let now = now_ms();
    for (id, b) in &bounds_list {
        let (dx, dy) = match mode {
            Align::Left => (min_x - b[0], 0.0),
            Align::Center => ((min_x + max_x) / 2.0 - (b[0] + b[2]) / 2.0, 0.0),
            Align::Right => (max_x - b[2], 0.0),
            Align::Top => (0.0, min_y - b[1]),
            Align::Middle => (0.0, (min_y + max_y) / 2.0 - (b[1] + b[3]) / 2.0),
            Align::Bottom => (0.0, max_y - b[3]),
        };
        let nonce = session.ctrl.scene.next_nonce();
        if let Some(el) = session
            .ctrl
            .scene
            .elements
            .iter_mut()
            .find(|e| !e.is_deleted && &e.id == id)
        {
            el.x += dx;
            el.y += dy;
            el.bump_version(nonce, now);
        }
    }
    let mut nonce = session.ctrl.scene.next_nonce();
    let mut gen = || {
        nonce = nonce.wrapping_mul(48271).max(1);
        nonce & 0x7FFF_FFFF
    };
    update_bound_elements(&mut session.ctrl.scene.elements, &ids, &mut gen, now);
    session.ctrl.scene.bump_static_revision();
    Ok(json!({ "ok": true, "ids": ids }))
}

fn distribute(session: &mut Session, p: &Value, horizontal: bool) -> Result<Value, String> {
    let ids = targets(&session.ctrl.scene, p, "distribute")?;
    if ids.len() < 3 {
        return Err("distribute requires at least 3 elements".into());
    }
    let mut items: Vec<(String, [f64; 4])> = Vec::with_capacity(ids.len());
    for id in &ids {
        if let Some(el) =
            session.ctrl.scene.elements.iter().find(|e| {
                !e.is_deleted && &e.id == id && !(e.is_text() && e.container_id.is_some())
            })
        {
            items.push((id.clone(), get_element_bounds(el, true)));
        }
    }
    if items.len() < 3 {
        return Err("distribute requires at least 3 top-level elements".into());
    }
    if horizontal {
        items.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
        let (Some(first), Some(last)) = (items.first(), items.last()) else {
            return Err("distribute requires at least 3 top-level elements".into());
        };
        let total_span = last.1[2] - first.1[0];
        let sum_widths: f64 = items.iter().map(|(_, b)| b[2] - b[0]).sum();
        let gap = (total_span - sum_widths) / (items.len() - 1) as f64;
        let mut cursor = first.1[2] + gap;
        let now = now_ms();
        for (id, b) in items.iter().skip(1).take(items.len() - 2) {
            let dx = cursor - b[0];
            let nonce = session.ctrl.scene.next_nonce();
            if let Some(el) = session
                .ctrl
                .scene
                .elements
                .iter_mut()
                .find(|e| !e.is_deleted && &e.id == id)
            {
                el.x += dx;
                el.bump_version(nonce, now);
            }
            cursor += (b[2] - b[0]) + gap;
        }
    } else {
        items.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
        let (Some(first), Some(last)) = (items.first(), items.last()) else {
            return Err("distribute requires at least 3 top-level elements".into());
        };
        let total_span = last.1[3] - first.1[1];
        let sum_heights: f64 = items.iter().map(|(_, b)| b[3] - b[1]).sum();
        let gap = (total_span - sum_heights) / (items.len() - 1) as f64;
        let mut cursor = first.1[3] + gap;
        let now = now_ms();
        for (id, b) in items.iter().skip(1).take(items.len() - 2) {
            let dy = cursor - b[1];
            let nonce = session.ctrl.scene.next_nonce();
            if let Some(el) = session
                .ctrl
                .scene
                .elements
                .iter_mut()
                .find(|e| !e.is_deleted && &e.id == id)
            {
                el.y += dy;
                el.bump_version(nonce, now);
            }
            cursor += (b[3] - b[1]) + gap;
        }
    }
    let now = now_ms();
    let mut nonce = session.ctrl.scene.next_nonce();
    let mut gen = || {
        nonce = nonce.wrapping_mul(48271).max(1);
        nonce & 0x7FFF_FFFF
    };
    update_bound_elements(&mut session.ctrl.scene.elements, &ids, &mut gen, now);
    session.ctrl.scene.bump_static_revision();
    Ok(json!({ "ok": true, "ids": ids }))
}
