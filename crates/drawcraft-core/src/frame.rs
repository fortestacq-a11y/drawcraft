//! Frame geometry, membership, clipping, and hierarchy operations
//! ported from `packages/element/src/frame.ts`.

use std::collections::{HashMap, HashSet};

use drawcraft_math::{is_point_within_bounds, segments_intersect_at, Point, PRECISION};

use crate::bounds::{
    bounds_contain_bounds, get_common_bounds, get_element_absolute_coords, get_element_bounds,
    get_element_line_segments, Bounds,
};
use crate::element::Element;
use crate::groups::get_elements_in_group;
use crate::text::{
    get_bound_text_element_id, get_container_element, get_line_height_in_px, get_line_width,
};

pub const FRAME_STROKE_COLOR: &str = "#bbb";
pub const FRAME_STROKE_WIDTH: f64 = 2.0;
pub const FRAME_RADIUS: f64 = 8.0;
pub const FRAME_NAME_OFFSET_Y: f64 = 3.0;
pub const FRAME_NAME_COLOR_LIGHT: &str = "#999999";
pub const FRAME_NAME_COLOR_DARK: &str = "#7a7a7a";
pub const FRAME_NAME_FONT_SIZE: f64 = 14.0;
pub const FRAME_NAME_LINE_HEIGHT: f64 = 1.25;
pub const FRAME_PADDING: f64 = 16.0;
pub const DEFAULT_FRAME_NAME: &str = "Frame";
pub const DEFAULT_AI_FRAME_NAME: &str = "AI Frame";

pub fn get_default_frame_name(element: &Element) -> &'static str {
    if element.kind == "frame" {
        DEFAULT_FRAME_NAME
    } else {
        DEFAULT_AI_FRAME_NAME
    }
}

pub fn get_frame_like_title(element: &Element) -> &str {
    element
        .name
        .as_deref()
        .unwrap_or_else(|| get_default_frame_name(element))
}

/// Truncates `text` with `"..."` so its rendered width fits inside `max_width`
/// using the frame title font (`Helvetica`, `14px`).
pub fn truncate_frame_title(title: &str, max_width: f64) -> String {
    let ff = crate::text::FONT_FAMILY_HELVETICA;
    if max_width <= 0.0 {
        return String::new();
    }
    if get_line_width(title, ff, FRAME_NAME_FONT_SIZE) <= max_width {
        return title.to_string();
    }
    let chars: Vec<char> = title.chars().collect();
    for len in (0..=chars.len()).rev() {
        let mut candidate: String = chars[..len].iter().collect();
        candidate.push_str("...");
        if get_line_width(&candidate, ff, FRAME_NAME_FONT_SIZE) <= max_width {
            return candidate;
        }
    }
    "...".to_string()
}

/// Scene-space bounding box of a frame's displayed title label at `zoom`.
pub fn get_frame_name_bounds(frame: &Element, zoom: f64) -> Bounds {
    let z = zoom.max(0.01);
    let title = get_frame_like_title(frame);
    let label_h = get_line_height_in_px(FRAME_NAME_FONT_SIZE, FRAME_NAME_LINE_HEIGHT) / z;
    let raw_w = get_line_width(
        title,
        crate::text::FONT_FAMILY_HELVETICA,
        FRAME_NAME_FONT_SIZE,
    ) / z;
    let w = raw_w.min(frame.width.max(24.0 / z));
    let bottom = frame.y - FRAME_NAME_OFFSET_Y / z;
    [frame.x, bottom - label_h, frame.x + w, bottom]
}

pub fn get_frame_children<'a>(elements: &'a [Element], frame_id: &str) -> Vec<&'a Element> {
    elements
        .iter()
        .filter(|el| !el.is_deleted && el.frame_id.as_deref() == Some(frame_id))
        .collect()
}

pub fn get_frame_child_ids(elements: &[Element], frame_id: &str) -> Vec<String> {
    get_frame_children(elements, frame_id)
        .into_iter()
        .map(|el| el.id.clone())
        .collect()
}

/// Bounds padded by `PRECISION`, matching TS `getFrameInnerBounds`.
pub fn get_frame_inner_bounds(frame: &Element) -> Bounds {
    let [x1, y1, x2, y2] = get_element_bounds(frame, false);
    [
        x1 - PRECISION,
        y1 - PRECISION,
        x2 + PRECISION,
        y2 + PRECISION,
    ]
}

pub fn is_element_intersecting_frame(
    element: &Element,
    frame: &Element,
    all_elements: &[Element],
) -> bool {
    let frame_segs = get_element_line_segments(frame, all_elements);
    let elem_segs = get_element_line_segments(element, all_elements);
    frame_segs.iter().any(|fs| {
        elem_segs
            .iter()
            .any(|es| segments_intersect_at(*fs, *es).is_some())
    })
}

pub fn is_element_containing_frame(element: &Element, frame: &Element) -> bool {
    bounds_contain_bounds(
        get_element_bounds(element, false),
        get_element_bounds(frame, false),
    )
}

pub fn elements_are_in_frame_bounds(elements: &[&Element], frame: &Element) -> bool {
    let Some([ex1, ey1, ex2, ey2]) = get_common_bounds(elements.iter().copied()) else {
        return false;
    };
    let [fx1, fy1, fx2, fy2] = get_frame_inner_bounds(frame);
    fx1 <= ex1 && fy1 <= ey1 && fx2 >= ex2 && fy2 >= ey2
}

pub fn element_overlaps_with_frame(
    element: &Element,
    frame: &Element,
    all_elements: &[Element],
) -> bool {
    elements_are_in_frame_bounds(&[element], frame)
        || is_element_intersecting_frame(element, frame, all_elements)
        || is_element_containing_frame(element, frame)
}

pub fn is_cursor_in_frame(cursor: Point, frame: &Element) -> bool {
    let [fx1, fy1, fx2, fy2, _, _] = get_element_absolute_coords(frame);
    is_point_within_bounds([fx1, fy1], cursor, [fx2, fy2])
}

/// Whether frames clip the element to their bounds (arrows & arrow labels aren't clipped).
pub fn is_frame_clippable(element: &Element, all_elements: &[Element]) -> bool {
    if element.is_arrow() {
        return false;
    }
    if element.is_text() && element.container_id.is_some() {
        if let Some(container) = get_container_element(element, all_elements) {
            return !container.is_arrow();
        }
    }
    true
}

/// Returns elements completely inside `frame`'s inner bounds, excluding frames/other-frame children
/// and groups that contain any frame-like element or extend outside the frame.
pub fn get_elements_in_new_frame_ids(all_elements: &[Element], frame: &Element) -> Vec<String> {
    let [fx1, fy1, fx2, fy2] = get_frame_inner_bounds(frame);
    let inner = [fx1, fy1, fx2, fy2];

    let mut frame_group_ids = HashSet::new();
    for el in all_elements {
        if !el.is_deleted && el.is_frame_like() {
            if let Some(top) = el.group_ids.last() {
                frame_group_ids.insert(top.clone());
            }
        }
    }

    let contained: Vec<&Element> = all_elements
        .iter()
        .filter(|el| {
            !el.is_deleted
                && !el.is_frame_like()
                && !(el.is_text() && el.container_id.is_some())
                && (el.frame_id.is_none() || el.frame_id.as_deref() == Some(frame.id.as_str()))
                && el
                    .group_ids
                    .last()
                    .is_none_or(|gid| !frame_group_ids.contains(gid))
                && bounds_contain_bounds(inner, get_element_bounds(el, false))
        })
        .collect();

    // Omit partial groups whose full membership isn't inside `frame`.
    let mut checked_groups: HashMap<String, bool> = HashMap::new();
    let mut out = Vec::new();
    for el in contained {
        let mut omit = false;
        if !el.group_ids.is_empty() {
            if el
                .group_ids
                .iter()
                .any(|gid| checked_groups.get(gid) == Some(&true))
            {
                omit = true;
            } else {
                let mut seen = HashSet::new();
                let mut group_els = Vec::new();
                for gid in &el.group_ids {
                    for ge in get_elements_in_group(all_elements, gid) {
                        if seen.insert(ge.id.clone()) {
                            group_els.push(ge);
                        }
                    }
                }
                omit = !elements_are_in_frame_bounds(&group_els, frame);
            }
            for gid in &el.group_ids {
                checked_groups.insert(gid.clone(), omit);
            }
        }
        if !omit {
            out.push(el.id.clone());
        }
    }
    out
}

pub fn get_frame_children_insertion_index(elements: &[Element], frame_id: &str) -> Option<usize> {
    for (idx, el) in elements.iter().enumerate().rev() {
        if el.id == frame_id {
            return Some(idx);
        } else if el.frame_id.as_deref() == Some(frame_id) && !el.is_deleted {
            return Some(idx + 1);
        }
    }
    None
}

/// Assigns `frame_id` to `ids_to_add` (and their bound text) and reorders them right below the
/// frame (or above its highest active child).
pub fn add_elements_to_frame(
    elements: &mut Vec<Element>,
    ids_to_add: &[String],
    frame_id: &str,
    gen_nonce: &mut dyn FnMut() -> i64,
    updated_ms: i64,
) {
    let mut target_ids: HashSet<String> = ids_to_add.iter().cloned().collect();
    let other_frames: HashSet<String> = elements
        .iter()
        .filter(|e| !e.is_deleted && e.is_frame_like() && e.id != frame_id)
        .map(|e| e.id.clone())
        .collect();

    // Filter out frames and elements owned by another frame; expand to bound text labels.
    let mut final_ids = HashSet::new();
    for el in elements.iter() {
        if el.is_deleted || !target_ids.contains(&el.id) {
            continue;
        }
        if el.is_frame_like()
            || el
                .frame_id
                .as_ref()
                .is_some_and(|fid| other_frames.contains(fid))
        {
            continue;
        }
        final_ids.insert(el.id.clone());
        if let Some(bt_id) = get_bound_text_element_id(el) {
            final_ids.insert(bt_id.to_string());
        }
    }
    if final_ids.is_empty() {
        return;
    }
    target_ids = final_ids;

    let all_already_in_frame = elements
        .iter()
        .filter(|e| target_ids.contains(&e.id))
        .all(|e| e.frame_id.as_deref() == Some(frame_id));

    for el in elements.iter_mut() {
        if target_ids.contains(&el.id) && el.frame_id.as_deref() != Some(frame_id) {
            el.frame_id = Some(frame_id.to_string());
            let nonce = gen_nonce();
            el.bump_version(nonce, updated_ms);
        }
    }

    if all_already_in_frame {
        return;
    }

    let mut moved = Vec::new();
    let mut rest = Vec::with_capacity(elements.len());
    for el in elements.drain(..) {
        if target_ids.contains(&el.id) {
            moved.push(el);
        } else {
            rest.push(el);
        }
    }
    if let Some(ins_idx) = get_frame_children_insertion_index(&rest, frame_id) {
        let mut reordered = Vec::with_capacity(rest.len() + moved.len());
        reordered.extend(rest.drain(..ins_idx));
        reordered.extend(moved);
        reordered.extend(rest);
        *elements = reordered;
    } else {
        rest.extend(moved);
        *elements = rest;
    }
}

pub fn remove_elements_from_frame(
    elements: &mut [Element],
    ids_to_remove: &HashSet<String>,
    gen_nonce: &mut dyn FnMut() -> i64,
    updated_ms: i64,
) {
    let mut full_remove = HashSet::new();
    for el in elements.iter() {
        if ids_to_remove.contains(&el.id) && el.frame_id.is_some() {
            full_remove.insert(el.id.clone());
            if let Some(bt_id) = get_bound_text_element_id(el) {
                full_remove.insert(bt_id.to_string());
            }
        }
    }
    for el in elements.iter_mut() {
        if full_remove.contains(&el.id) {
            el.frame_id = None;
            let nonce = gen_nonce();
            el.bump_version(nonce, updated_ms);
        }
    }
}

pub fn remove_all_elements_from_frame(
    elements: &mut [Element],
    frame_id: &str,
    gen_nonce: &mut dyn FnMut() -> i64,
    updated_ms: i64,
) {
    let child_ids: HashSet<String> = get_frame_child_ids(elements, frame_id)
        .into_iter()
        .collect();
    if !child_ids.is_empty() {
        remove_elements_from_frame(elements, &child_ids, gen_nonce, updated_ms);
    }
}

pub fn replace_all_elements_in_frame(
    elements: &mut Vec<Element>,
    next_child_ids: &[String],
    frame_id: &str,
    gen_nonce: &mut dyn FnMut() -> i64,
    updated_ms: i64,
) {
    remove_all_elements_from_frame(elements, frame_id, gen_nonce, updated_ms);
    add_elements_to_frame(elements, next_child_ids, frame_id, gen_nonce, updated_ms);
}

/// Topmost non-deleted frame containing `cursor`, skipping frames in `excluded_ids`.
pub fn find_frame_at_point<'a>(
    elements: &'a [Element],
    cursor: Point,
    excluded_ids: &HashSet<String>,
) -> Option<&'a Element> {
    elements.iter().rev().find(|el| {
        !el.is_deleted
            && el.is_frame_like()
            && !excluded_ids.contains(&el.id)
            && is_cursor_in_frame(cursor, el)
    })
}

/// Determines whether `element` should be clipped to `frame` during static or export rendering.
pub fn should_apply_frame_clip(
    element: &Element,
    frame: &Element,
    all_elements: &[Element],
    frame_clip_enabled: bool,
) -> bool {
    if !frame_clip_enabled || !is_frame_clippable(element, all_elements) {
        return false;
    }
    if element.frame_id.as_deref() == Some(frame.id.as_str()) {
        return true;
    }
    false
}

/// Updates `frame_id` references on newly duplicated elements when their frame was duplicated together.
pub fn bind_elements_to_frames_after_duplication(
    elements: &mut [Element],
    orig_id_to_dup_id: &HashMap<String, String>,
    gen_nonce: &mut dyn FnMut() -> i64,
    updated_ms: i64,
) {
    let dup_ids: HashSet<String> = orig_id_to_dup_id.values().cloned().collect();
    for el in elements.iter_mut() {
        if dup_ids.contains(&el.id) {
            if let Some(old_fid) = &el.frame_id {
                let next_fid = orig_id_to_dup_id.get(old_fid).cloned();
                if next_fid != el.frame_id {
                    el.frame_id = next_fid;
                    let nonce = gen_nonce();
                    el.bump_version(nonce, updated_ms);
                }
            }
        }
    }
}
