//! Selection, deletion, duplication, undo/redo, nudge, and batch commands.

use std::collections::HashSet;

use drawcraft_core::binding::update_bound_elements;
use drawcraft_core::duplicate::{duplicate_elements, translate_elements};
use serde_json::{json, Value};

use crate::batch::{refuse_unknown_step_keys, step_name, BatchStep};
use crate::cmd::CommandSpec;
use crate::interaction::{now_ms, random_id, random_seed};
use crate::params::{boolean, f64_of, id_of, num, str_opt, targets};
use crate::session::Session;
use crate::spec;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "element.delete",
            "Delete elements",
            "{ids?}",
            true,
            delete_elements
        ),
        spec!(
            "element.duplicate",
            "Duplicate elements",
            "{ids?, dx?, dy?}",
            true,
            duplicate
        ),
        spec!(
            "select.set",
            "Set selection",
            "{ids ([string])}",
            false,
            select_set
        ),
        spec!("select.all", "Select all", "{}", false, select_all),
        spec!("select.none", "Clear selection", "{}", false, select_none),
        spec!("edit.undo", "Undo", "{}", false, undo),
        spec!("edit.redo", "Redo", "{}", false, redo),
        spec!("edit.clear", "Clear canvas", "{}", true, clear_canvas),
        spec!(
            "edit.nudge",
            "Move elements by dx/dy",
            "{ids?, dx?, dy?, big?}",
            true,
            nudge
        ),
        spec!(
            "command.batch",
            "Run commands as one undo step",
            "{commands ([{command, params?, as?}]), label?, onError? (abort|continue)}",
            false,
            batch
        ),
    ]
}

fn delete_elements(session: &mut Session, p: &Value) -> Result<Value, String> {
    let ids = targets(&session.ctrl.scene, p, "element.delete")?;
    let set: HashSet<String> = ids.iter().cloned().collect();
    let changed = session.ctrl.scene.erase_element_ids(&set, now_ms());
    Ok(json!({ "ok": changed, "deleted": ids }))
}

fn duplicate(session: &mut Session, p: &Value) -> Result<Value, String> {
    let ids = targets(&session.ctrl.scene, p, "element.duplicate")?;
    let set: HashSet<String> = ids.iter().cloned().collect();
    let dx = num(p, "dx").unwrap_or(20.0);
    let dy = num(p, "dy").unwrap_or(20.0);
    let now = now_ms();
    let mut id_gen = random_id;
    let mut seed_gen = random_seed;
    let mut nonce = session.ctrl.scene.next_nonce();
    let mut nonce_gen = || {
        nonce = nonce.wrapping_mul(48271).max(1);
        nonce & 0x7FFF_FFFF
    };
    let mut res = duplicate_elements(
        &session.ctrl.scene.elements,
        Some(&set),
        session.ctrl.scene.editing_group_id.as_deref(),
        &session.ctrl.scene.selected_group_ids,
        true,
        &mut id_gen,
        &mut seed_gen,
        &mut nonce_gen,
        now,
    );
    if res.duplicated_elements.is_empty() {
        return Err("element.duplicate: nothing duplicated".into());
    }
    let dup_ids: Vec<String> = res
        .duplicated_elements
        .iter()
        .map(|e| e.id.clone())
        .collect();
    translate_elements(
        &mut res.duplicated_elements,
        &dup_ids,
        dx,
        dy,
        None,
        &mut nonce_gen,
        now,
    );
    let new_ids: Vec<String> = res
        .duplicated_elements
        .iter()
        .filter(|e| !(e.is_text() && e.container_id.is_some()))
        .map(|e| e.id.clone())
        .collect();
    session
        .ctrl
        .scene
        .elements
        .extend(res.duplicated_elements);
    session.ctrl.scene.selected_element_ids = new_ids.iter().cloned().collect();
    session.ctrl.scene.normalize_group_selection();
    session.ctrl.scene.bump_static_revision();
    Ok(json!({ "ids": new_ids, "map": res.orig_id_to_dup_id }))
}

fn select_set(session: &mut Session, p: &Value) -> Result<Value, String> {
    let arr = p
        .get("ids")
        .and_then(Value::as_array)
        .ok_or_else(|| "select.set: `ids` (array) is required".to_string())?;
    let mut set = HashSet::new();
    for v in arr {
        let id = id_of(v).ok_or("select.set: each id must be a non-empty string")?;
        if !session
            .ctrl
            .scene
            .elements
            .iter()
            .any(|e| !e.is_deleted && e.id == id)
        {
            return Err(format!("select.set: no such element `{id}`"));
        }
        set.insert(id);
    }
    session.ctrl.scene.selected_element_ids = set;
    session.ctrl.scene.normalize_group_selection();
    let mut sel: Vec<&String> = session.ctrl.scene.selected_element_ids.iter().collect();
    sel.sort();
    Ok(json!({ "selection": sel }))
}

fn select_all(session: &mut Session, _p: &Value) -> Result<Value, String> {
    session.ctrl.scene.select_all();
    let mut sel: Vec<&String> = session.ctrl.scene.selected_element_ids.iter().collect();
    sel.sort();
    Ok(json!({ "selection": sel }))
}

fn select_none(session: &mut Session, _p: &Value) -> Result<Value, String> {
    session.ctrl.scene.clear_selection();
    Ok(json!({ "selection": [] }))
}

fn undo(session: &mut Session, _p: &Value) -> Result<Value, String> {
    let ok = session.ctrl.undo();
    Ok(json!({
        "undone": ok,
        "undoCount": session.ctrl.history.undo_len(),
        "redoCount": session.ctrl.history.redo_len(),
    }))
}

fn redo(session: &mut Session, _p: &Value) -> Result<Value, String> {
    let ok = session.ctrl.redo();
    Ok(json!({
        "redone": ok,
        "undoCount": session.ctrl.history.undo_len(),
        "redoCount": session.ctrl.history.redo_len(),
    }))
}

fn clear_canvas(session: &mut Session, _p: &Value) -> Result<Value, String> {
    let now = now_ms();
    for el in &mut session.ctrl.scene.elements {
        if !el.is_deleted {
            el.is_deleted = true;
            el.updated = now;
        }
    }
    session.ctrl.scene.clear_selection();
    session.ctrl.scene.bump_static_revision();
    Ok(json!({ "ok": true }))
}

fn nudge(session: &mut Session, p: &Value) -> Result<Value, String> {
    let ids = targets(&session.ctrl.scene, p, "edit.nudge")?;
    let step = if boolean(p, "big").unwrap_or(false) {
        10.0
    } else {
        1.0
    };
    let dx = p.get("dx").and_then(f64_of).unwrap_or(0.0) * step;
    let dy = p.get("dy").and_then(f64_of).unwrap_or(0.0) * step;
    let now = now_ms();
    for id in &ids {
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

fn batch(session: &mut Session, p: &Value) -> Result<Value, String> {
    let arr = p
        .get("commands")
        .and_then(Value::as_array)
        .ok_or_else(|| "command.batch: `commands` (array) is required".to_string())?;
    if arr.is_empty() {
        return Err("command.batch: `commands` must not be empty".into());
    }
    let on_error_continue = match str_opt(p, "onError") {
        None | Some("abort") => false,
        Some("continue") => true,
        Some(other) => {
            return Err(format!(
                "command.batch: unknown onError `{other}` (abort|continue)"
            ))
        }
    };
    let mut steps = Vec::with_capacity(arr.len());
    for (i, item) in arr.iter().enumerate() {
        refuse_unknown_step_keys(i, item)?;
        let cmd = item
            .get("command")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("command.batch: step {i}: `command` (string) is required"))?
            .to_string();
        let params = match item.get("params") {
            None | Some(Value::Null) => json!({}),
            Some(v @ Value::Object(_)) => v.clone(),
            Some(_) => {
                return Err(format!(
                    "command.batch: step {i} ({cmd}): `params` must be an object"
                ))
            }
        };
        let name = step_name(i, item)?;
        steps.push(BatchStep {
            command: cmd,
            params,
            name,
        });
    }
    session.execute_batch(&steps, on_error_continue)
}
