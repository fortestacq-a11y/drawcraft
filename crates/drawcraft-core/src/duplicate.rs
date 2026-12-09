use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::binding::update_bound_elements;
use crate::bounds::get_common_bounds;
use crate::elbow::update_elbow_arrow_route;
use crate::element::{BoundElement, Element};
use crate::groups::get_selected_group_for_element;
use crate::io::{restore_element, BinaryFileData, MAX_SCENE_ELEMENTS, MAX_SCENE_JSON_BYTES};
use crate::snapping::get_grid_point;
use crate::text::{get_bound_text_element, get_container_element};

/// Port of `getNewGroupIdsForDuplication` from `packages/element/src/groups.ts`.
pub fn get_new_group_ids_for_duplication(
    group_ids: &[String],
    editing_group_id: Option<&str>,
    mapper: &mut dyn FnMut(&str) -> String,
) -> Vec<String> {
    let mut copy = group_ids.to_vec();
    let end_index = editing_group_id
        .and_then(|eg| copy.iter().position(|g| g == eg))
        .unwrap_or(copy.len());
    for g in copy.iter_mut().take(end_index) {
        *g = mapper(g);
    }
    copy
}

/// Port of `duplicateElement` from `packages/element/src/duplicate.ts`.
pub fn duplicate_single_element(
    element: &Element,
    editing_group_id: Option<&str>,
    group_id_map: &mut HashMap<String, String>,
    randomize_seed: bool,
    id_gen: &mut dyn FnMut() -> String,
    seed_gen: &mut dyn FnMut() -> u32,
    nonce_gen: &mut dyn FnMut() -> i64,
    now_ms: i64,
) -> Element {
    let mut copy = element.clone();
    copy.id = id_gen();
    copy.updated = now_ms;
    copy.created = Some(now_ms);
    if randomize_seed {
        copy.seed = seed_gen();
    }
    copy.bump_version(nonce_gen(), now_ms);
    copy.group_ids =
        get_new_group_ids_for_duplication(&copy.group_ids, editing_group_id, &mut |gid| {
            if let Some(mapped) = group_id_map.get(gid) {
                mapped.clone()
            } else {
                let next = id_gen();
                group_id_map.insert(gid.to_string(), next.clone());
                next
            }
        });
    copy
}

/// Port of `fixDuplicatedBindingsAfterDuplication` from `packages/element/src/binding.ts`.
pub fn fix_duplicated_bindings_after_duplication(
    duplicated_elements: &mut [Element],
    orig_id_to_dup_id: &HashMap<String, String>,
) {
    for dup in duplicated_elements.iter_mut() {
        if let Some(bound) = dup.bound_elements.take() {
            let remapped: Vec<BoundElement> = bound
                .into_iter()
                .filter_map(|mut b| {
                    orig_id_to_dup_id.get(&b.id).map(|nid| {
                        b.id = nid.clone();
                        b
                    })
                })
                .collect();
            dup.bound_elements = if remapped.is_empty() {
                None
            } else {
                Some(remapped)
            };
        }

        if let Some(cid) = dup.container_id.take() {
            dup.container_id = orig_id_to_dup_id.get(&cid).cloned();
        }

        if let Some(mut sb) = dup.start_binding.take() {
            if let Some(nid) = orig_id_to_dup_id.get(&sb.element_id) {
                sb.element_id = nid.clone();
                dup.start_binding = Some(sb);
            }
        }
        if let Some(mut eb) = dup.end_binding.take() {
            if let Some(nid) = orig_id_to_dup_id.get(&eb.element_id) {
                eb.element_id = nid.clone();
                dup.end_binding = Some(eb);
            }
        }
    }

    let snapshot = duplicated_elements.to_vec();
    for dup in duplicated_elements.iter_mut() {
        if dup.is_elbow_arrow() {
            update_elbow_arrow_route(dup, &snapshot, false, 1.0);
        }
    }
}

#[derive(Clone, Debug)]
pub struct DuplicateResult {
    pub duplicated_elements: Vec<Element>,
    pub elements_with_duplicates: Vec<Element>,
    pub orig_id_to_dup_id: HashMap<String, String>,
}

/// Port of `duplicateElements` (`in-place` when `target_ids` is `Some`, or `everything` when `None`).
pub fn duplicate_elements(
    elements: &[Element],
    target_ids: Option<&HashSet<String>>,
    editing_group_id: Option<&str>,
    selected_group_ids: &HashSet<String>,
    randomize_seed: bool,
    id_gen: &mut dyn FnMut() -> String,
    seed_gen: &mut dyn FnMut() -> u32,
    nonce_gen: &mut dyn FnMut() -> i64,
    now_ms: i64,
) -> DuplicateResult {
    let mut ids_to_dup: HashSet<String> = match target_ids {
        Some(ids) => ids.clone(),
        None => elements
            .iter()
            .filter(|e| !e.is_deleted)
            .map(|e| e.id.clone())
            .collect(),
    };
    if target_ids.is_some() && !selected_group_ids.is_empty() {
        for el in elements {
            if !el.is_deleted && el.group_ids.iter().any(|g| selected_group_ids.contains(g)) {
                ids_to_dup.insert(el.id.clone());
            }
        }
    }

    let mut processed: HashSet<String> = HashSet::new();
    let mut group_id_map: HashMap<String, String> = HashMap::new();
    let mut duplicated_elements: Vec<Element> = Vec::new();
    let mut orig_id_to_dup_id: HashMap<String, String> = HashMap::new();
    let mut elements_with_duplicates: Vec<Element> = elements.to_vec();

    let mut copy_batch = |batch: &[&Element],
                          processed: &mut HashSet<String>,
                          group_id_map: &mut HashMap<String, String>,
                          duplicated_elements: &mut Vec<Element>,
                          orig_id_to_dup_id: &mut HashMap<String, String>|
     -> Vec<Element> {
        let mut out = Vec::new();
        for &el in batch {
            if el.is_deleted || processed.contains(&el.id) {
                continue;
            }
            processed.insert(el.id.clone());
            let dup = duplicate_single_element(
                el,
                editing_group_id,
                group_id_map,
                randomize_seed,
                id_gen,
                seed_gen,
                nonce_gen,
                now_ms,
            );
            processed.insert(dup.id.clone());
            orig_id_to_dup_id.insert(el.id.clone(), dup.id.clone());
            duplicated_elements.push(dup.clone());
            out.push(dup);
        }
        out
    };

    let insert_after = |list: &mut Vec<Element>, idx: Option<usize>, items: Vec<Element>| {
        if items.is_empty() {
            return;
        }
        match idx {
            Some(i) if i + 1 < list.len() => {
                let pos = i + 1;
                for (offset, item) in items.into_iter().enumerate() {
                    list.insert(pos + offset, item);
                }
            }
            _ => list.extend(items),
        }
    };

    for el in elements {
        if el.is_deleted || processed.contains(&el.id) || !ids_to_dup.contains(&el.id) {
            continue;
        }

        if let Some(gid) = get_selected_group_for_element(el, selected_group_ids, editing_group_id)
        {
            let group_members: Vec<&Element> = elements
                .iter()
                .filter(|e| !e.is_deleted && e.group_ids.iter().any(|g| g == gid))
                .collect();
            let last_idx = elements_with_duplicates
                .iter()
                .rposition(|e| e.group_ids.iter().any(|g| g == gid));
            let copied = copy_batch(
                &group_members,
                &mut processed,
                &mut group_id_map,
                &mut duplicated_elements,
                &mut orig_id_to_dup_id,
            );
            insert_after(&mut elements_with_duplicates, last_idx, copied);
            continue;
        }

        if el.is_frame_like() {
            let mut batch: Vec<&Element> = elements
                .iter()
                .filter(|e| !e.is_deleted && e.frame_id.as_deref() == Some(el.id.as_str()))
                .collect();
            batch.push(el);
            let last_idx = elements_with_duplicates
                .iter()
                .rposition(|e| e.id == el.id || e.frame_id.as_deref() == Some(el.id.as_str()));
            let copied = copy_batch(
                &batch,
                &mut processed,
                &mut group_id_map,
                &mut duplicated_elements,
                &mut orig_id_to_dup_id,
            );
            insert_after(&mut elements_with_duplicates, last_idx, copied);
            continue;
        }

        if let Some(bt) = get_bound_text_element(el, elements) {
            let last_idx = elements_with_duplicates
                .iter()
                .rposition(|e| e.id == el.id || e.container_id.as_deref() == Some(el.id.as_str()));
            let copied = copy_batch(
                &[el, bt],
                &mut processed,
                &mut group_id_map,
                &mut duplicated_elements,
                &mut orig_id_to_dup_id,
            );
            insert_after(&mut elements_with_duplicates, last_idx, copied);
            continue;
        }

        if el.is_text() && el.container_id.is_some() {
            if let Some(container) = get_container_element(el, elements) {
                let last_idx = elements_with_duplicates
                    .iter()
                    .rposition(|e| e.id == el.id || e.id == container.id);
                let copied = copy_batch(
                    &[container, el],
                    &mut processed,
                    &mut group_id_map,
                    &mut duplicated_elements,
                    &mut orig_id_to_dup_id,
                );
                insert_after(&mut elements_with_duplicates, last_idx, copied);
                continue;
            }
        }

        let last_idx = elements_with_duplicates.iter().rposition(|e| e.id == el.id);
        let copied = copy_batch(
            &[el],
            &mut processed,
            &mut group_id_map,
            &mut duplicated_elements,
            &mut orig_id_to_dup_id,
        );
        insert_after(&mut elements_with_duplicates, last_idx, copied);
    }

    fix_duplicated_bindings_after_duplication(&mut duplicated_elements, &orig_id_to_dup_id);
    for el in &mut duplicated_elements {
        if let Some(old_fid) = &el.frame_id {
            el.frame_id = orig_id_to_dup_id.get(old_fid).cloned();
        }
    }

    // Sync fixed bindings back into elements_with_duplicates by ID
    let dup_by_id: HashMap<String, Element> = duplicated_elements
        .iter()
        .cloned()
        .map(|d| (d.id.clone(), d))
        .collect();
    for slot in &mut elements_with_duplicates {
        if let Some(updated) = dup_by_id.get(&slot.id) {
            *slot = updated.clone();
        }
    }

    DuplicateResult {
        duplicated_elements,
        elements_with_duplicates,
        orig_id_to_dup_id,
    }
}

pub const CLIPBOARD_TYPE: &str = "drawcraft/clipboard";
pub const LEGACY_CLIPBOARD_TYPE: &str = "excalidraw/clipboard";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardData {
    #[serde(rename = "type")]
    pub kind: String,
    pub elements: Vec<Element>,
    #[serde(default)]
    pub files: HashMap<String, BinaryFileData>,
}

/// Serializes the selected elements (including owned bound text & referenced image files)
/// in the `drawcraft/clipboard` JSON format.
pub fn build_clipboard_json(
    elements: &[Element],
    files: &HashMap<String, BinaryFileData>,
    selected_ids: &HashSet<String>,
) -> Option<String> {
    if selected_ids.is_empty() {
        return None;
    }
    let mut include_ids = selected_ids.clone();
    for el in elements {
        if !el.is_deleted
            && el.is_text()
            && el
                .container_id
                .as_ref()
                .is_some_and(|cid| selected_ids.contains(cid))
        {
            include_ids.insert(el.id.clone());
        }
    }
    let copied: Vec<Element> = elements
        .iter()
        .filter(|e| !e.is_deleted && include_ids.contains(&e.id))
        .cloned()
        .collect();
    if copied.is_empty() {
        return None;
    }
    let mut copied_files = HashMap::new();
    for el in &copied {
        if let Some(fid) = &el.file_id {
            if let Some(fdata) = files.get(fid) {
                copied_files.insert(fid.clone(), fdata.clone());
            }
        }
    }
    let payload = ClipboardData {
        kind: CLIPBOARD_TYPE.to_string(),
        elements: copied,
        files: copied_files,
    };
    serde_json::to_string(&payload).ok()
}

pub fn parse_clipboard_json(raw: &str) -> Option<ClipboardData> {
    if raw.len() > MAX_SCENE_JSON_BYTES {
        return None;
    }
    let mut data: ClipboardData = serde_json::from_str(raw.trim()).ok()?;
    if data.elements.len() > MAX_SCENE_ELEMENTS {
        return None;
    }
    if data.kind != CLIPBOARD_TYPE
        && data.kind != LEGACY_CLIPBOARD_TYPE
        && !data.elements.is_empty()
        && data.kind != "drawcraft"
        && data.kind != "excalidraw"
    {
        return None;
    }
    data.elements = data
        .elements
        .into_iter()
        .map(restore_element)
        .filter(|e| !e.is_deleted)
        .collect();
    if data.elements.is_empty() {
        return None;
    }
    Some(data)
}

/// Offsets duplicated or pasted elements, aligning to `grid_size` if enabled, and updates bound arrows.
pub fn translate_elements(
    elements: &mut [Element],
    target_ids: &[String],
    dx: f64,
    dy: f64,
    grid_size: Option<i64>,
    nonce_gen: &mut dyn FnMut() -> i64,
    now_ms: i64,
) {
    let target_set: HashSet<&str> = target_ids.iter().map(String::as_str).collect();
    let targets: Vec<&Element> = elements
        .iter()
        .filter(|e| !e.is_deleted && target_set.contains(e.id.as_str()))
        .collect();
    let (adj_dx, adj_dy) = match (grid_size, get_common_bounds(targets)) {
        (Some(gs), Some([min_x, min_y, _, _])) if gs > 0 => {
            let snapped = get_grid_point(min_x + dx, min_y + dy, Some(gs));
            (snapped[0] - min_x, snapped[1] - min_y)
        }
        _ => (dx, dy),
    };
    for el in elements.iter_mut() {
        if !el.is_deleted && target_set.contains(el.id.as_str()) {
            el.x += adj_dx;
            el.y += adj_dy;
            el.bump_version(nonce_gen(), now_ms);
        }
    }
    update_bound_elements(elements, target_ids, nonce_gen, now_ms);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_clipboard_json_rejects_oversized_bytes_and_element_counts() {
        let mut oversized_bytes = " ".repeat(MAX_SCENE_JSON_BYTES);
        oversized_bytes.push_str(r#"{"type":"excalidraw/clipboard","elements":[{"id":"a"}]}"#);
        assert!(parse_clipboard_json(&oversized_bytes).is_none());

        let too_many = std::iter::repeat_n(r#"{"id":"x"}"#, MAX_SCENE_ELEMENTS + 1)
            .collect::<Vec<_>>()
            .join(",");
        let json = format!(r#"{{"type":"excalidraw/clipboard","elements":[{too_many}]}}"#);
        assert!(parse_clipboard_json(&json).is_none());
    }
}
