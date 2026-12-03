use std::collections::HashSet;

use crate::element::Element;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ZOrderAction {
    SendToBack,
    SendBackward,
    BringForward,
    BringToFront,
}

/// Reorder `elements` according to `action` for `selected_ids`.
/// Preserves relative order of selected items and keeps contiguous selected blocks intact.
pub fn apply_zindex_action(
    elements: &mut Vec<Element>,
    selected_ids: &HashSet<String>,
    action: ZOrderAction,
) -> bool {
    if selected_ids.is_empty() || elements.len() < 2 {
        return false;
    }

    let original_ids: Vec<String> = elements.iter().map(|e| e.id.clone()).collect();
    let is_sel = |el: &Element| selected_ids.contains(&el.id);

    match action {
        ZOrderAction::SendToBack => {
            let mut selected = Vec::new();
            let mut rest = Vec::new();
            for el in elements.drain(..) {
                if is_sel(&el) {
                    selected.push(el);
                } else {
                    rest.push(el);
                }
            }
            selected.extend(rest);
            *elements = selected;
        }
        ZOrderAction::BringToFront => {
            let mut rest = Vec::new();
            let mut selected = Vec::new();
            for el in elements.drain(..) {
                if is_sel(&el) {
                    selected.push(el);
                } else {
                    rest.push(el);
                }
            }
            rest.extend(selected);
            *elements = rest;
        }
        ZOrderAction::SendBackward => {
            let idxs: Vec<usize> = (0..elements.len())
                .filter(|&i| is_sel(&elements[i]))
                .collect();
            for i in idxs {
                // Skip over deleted elements when finding the previous visible neighbor.
                if let Some(prev) = (0..i).rev().find(|&j| !elements[j].is_deleted) {
                    if !is_sel(&elements[prev]) {
                        elements.swap(i, prev);
                    }
                }
            }
        }
        ZOrderAction::BringForward => {
            let n = elements.len();
            let idxs: Vec<usize> = (0..n).filter(|&i| is_sel(&elements[i])).collect();
            for i in idxs.into_iter().rev() {
                if let Some(next) = ((i + 1)..n).find(|&j| !elements[j].is_deleted) {
                    if !is_sel(&elements[next]) {
                        elements.swap(i, next);
                    }
                }
            }
        }
    }

    elements
        .iter()
        .map(|e| &e.id)
        .ne(original_ids.iter())
}
