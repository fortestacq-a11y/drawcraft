use std::collections::HashSet;

use crate::element::Element;

pub fn get_elements_in_group<'a>(elements: &'a [Element], group_id: &str) -> Vec<&'a Element> {
    elements
        .iter()
        .filter(|e| !e.is_deleted && e.group_ids.iter().any(|g| g == group_id))
        .collect()
}

/// Expand `selected_ids` to include all members of selected groups (respecting
/// `editing_group_id` for deep editing), returning the set of selected group IDs.
pub fn select_groups_from_elements(
    elements: &[Element],
    selected_ids: &mut HashSet<String>,
    editing_group_id: Option<&str>,
) -> HashSet<String> {
    let mut selected_group_ids = HashSet::new();

    // Snapshot currently selected elements
    let initial: Vec<&Element> = elements
        .iter()
        .filter(|e| !e.is_deleted && selected_ids.contains(&e.id))
        .collect();

    for el in initial {
        let mut group_ids: &[String] = &el.group_ids;
        if let Some(egid) = editing_group_id {
            if let Some(pos) = group_ids.iter().position(|g| g == egid) {
                group_ids = &group_ids[..pos];
            }
        }
        if let Some(outermost) = group_ids.last() {
            if selected_group_ids.contains(outermost) {
                continue;
            }
            let members: Vec<&Element> = elements
                .iter()
                .filter(|e| !e.is_deleted && e.group_ids.contains(outermost))
                .collect();
            if members.len() >= 2 {
                selected_group_ids.insert(outermost.clone());
                for m in members {
                    selected_ids.insert(m.id.clone());
                }
            }
        }
    }

    selected_group_ids
}

/// Group the currently selected elements under a new `group_id`.
/// Inserts before `editing_group_id` (if diving into a group) or appends at the end.
pub fn add_elements_to_new_group(
    elements: &mut [Element],
    selected_ids: &HashSet<String>,
    new_group_id: String,
    editing_group_id: Option<&str>,
    next_nonce: &mut dyn FnMut() -> i64,
    updated_ms: i64,
) -> bool {
    let selected_count = elements
        .iter()
        .filter(|e| !e.is_deleted && selected_ids.contains(&e.id))
        .count();
    if selected_count < 2 {
        return false;
    }
    for el in elements.iter_mut() {
        if !el.is_deleted && selected_ids.contains(&el.id) {
            let pos = editing_group_id
                .and_then(|eg| el.group_ids.iter().position(|g| g == eg))
                .unwrap_or(el.group_ids.len());
            el.group_ids.insert(pos, new_group_id.clone());
            el.bump_version(next_nonce(), updated_ms);
        }
    }
    true
}

/// Remove the currently selected outermost group(s) from the selected elements.
pub fn ungroup_selected_elements(
    elements: &mut [Element],
    selected_ids: &HashSet<String>,
    selected_group_ids: &HashSet<String>,
    next_nonce: &mut dyn FnMut() -> i64,
    updated_ms: i64,
) -> bool {
    let mut changed = false;
    for el in elements.iter_mut() {
        if !el.is_deleted && selected_ids.contains(&el.id) && !el.group_ids.is_empty() {
            let before = el.group_ids.len();
            if selected_group_ids.is_empty() {
                el.group_ids.pop();
            } else {
                el.group_ids.retain(|g| !selected_group_ids.contains(g));
            }
            if el.group_ids.len() != before {
                el.bump_version(next_nonce(), updated_ms);
                changed = true;
            }
        }
    }
    changed
}

/// Returns the outermost group id for `element` that is currently selected (outside `editing_group_id`).
pub fn get_selected_group_for_element<'a>(
    element: &'a Element,
    selected_group_ids: &HashSet<String>,
    editing_group_id: Option<&str>,
) -> Option<&'a str> {
    element
        .group_ids
        .iter()
        .filter(|g| editing_group_id.is_none_or(|eg| g.as_str() != eg))
        .find(|g| selected_group_ids.contains(g.as_str()))
        .map(String::as_str)
}
