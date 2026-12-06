//! Library commands: `library.list`, `library.load`, `library.insert`, `library.addSelection`.

use serde_json::{json, Value};

use crate::cmd::CommandSpec;
use crate::file_access;
use crate::params::str_req;
use crate::session::Session;
use crate::spec;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "library.list",
            "List loaded library items",
            "{}",
            false,
            list
        ),
        spec!(
            "library.load",
            "Load .drawcraftlib or .excalidrawlib file",
            "{path}",
            false,
            load
        ),
        spec!(
            "library.insert",
            "Instantiate a library item into the scene",
            "{id}",
            true,
            insert
        ),
        spec!(
            "library.addSelection",
            "Save current selection as a library item",
            "{}",
            false,
            add_selection
        ),
    ]
}

fn list(session: &mut Session, _p: &Value) -> Result<Value, String> {
    let items: Vec<Value> = session
        .ctrl
        .library_items
        .iter()
        .map(|it| {
            json!({
                "id": it.id,
                "name": it.name,
                "elementCount": it.elements.len(),
            })
        })
        .collect();
    Ok(json!({ "items": items }))
}

fn load(session: &mut Session, p: &Value) -> Result<Value, String> {
    let path = str_req(p, "library.load", "path")?;
    let raw = file_access::read_to_string(path)?;
    let added = session.ctrl.load_library_str(&raw)?;
    Ok(json!({
        "added": added,
        "total": session.ctrl.library_items.len(),
    }))
}

fn insert(session: &mut Session, p: &Value) -> Result<Value, String> {
    let id = str_req(p, "library.insert", "id")?;
    let (vw, vh) = session.viewport_size;
    let ok = session.ctrl.insert_library_item(id, vw, vh);
    if !ok {
        return Err(format!("library.insert: no library item `{id}`"));
    }
    let mut sel: Vec<&String> = session.ctrl.scene.selected_element_ids.iter().collect();
    sel.sort();
    Ok(json!({ "ok": true, "ids": sel }))
}

fn add_selection(session: &mut Session, _p: &Value) -> Result<Value, String> {
    session.ctrl.add_selection_to_library()?;
    Ok(json!({ "total": session.ctrl.library_items.len() }))
}
