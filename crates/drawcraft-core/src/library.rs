//! `.drawcraftlib` / legacy `.excalidrawlib` v1 and v2 JSON serialization, merging,
//! and element instantiation.

use std::collections::HashSet;

use drawcraft_math::Point;
use serde::{Deserialize, Serialize};

use crate::bounds::get_common_bounds;
use crate::duplicate::{duplicate_elements, translate_elements};
use crate::element::Element;
use crate::io::{restore_element, IoError, MAX_SCENE_ELEMENTS, MAX_SCENE_JSON_BYTES};

pub const DRAWCRAFT_LIBRARY_TYPE: &str = "drawcraftlib";
pub const LEGACY_LIBRARY_TYPE: &str = "excalidrawlib";
pub const DRAWCRAFT_LIBRARY_VERSION: i64 = 2;
pub const MAX_LIBRARY_ITEMS: usize = 10_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryItem {
    pub id: String,
    #[serde(default = "default_status")]
    pub status: String,
    pub elements: Vec<Element>,
    #[serde(default)]
    pub created: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

fn default_status() -> String {
    "unpublished".to_string()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLibraryDoc {
    #[serde(rename = "type")]
    kind: String,
    version: i64,
    #[serde(default)]
    library: Option<Vec<Vec<Element>>>,
    #[serde(default)]
    library_items: Option<Vec<RawLibraryItemEntry>>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawLibraryItemEntry {
    V2(LibraryItem),
    V1Elements(Vec<Element>),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SerializedLibraryDoc<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    version: i64,
    source: &'static str,
    library_items: &'a [LibraryItem],
}

pub fn parse_library(json: &str) -> Result<Vec<LibraryItem>, IoError> {
    if json.len() > MAX_SCENE_JSON_BYTES {
        return Err(IoError::InputTooLarge(format!(
            "library payload exceeds {} bytes",
            MAX_SCENE_JSON_BYTES
        )));
    }
    let doc: RawLibraryDoc = serde_json::from_str(json)?;
    if doc.kind != DRAWCRAFT_LIBRARY_TYPE && doc.kind != LEGACY_LIBRARY_TYPE {
        return Err(IoError::UnsupportedType(doc.kind));
    }
    let mut items = Vec::new();
    let mut total_elements = 0usize;
    match doc.version {
        1 => {
            let groups = doc.library.ok_or(IoError::InvalidElements)?;
            if groups.len() > MAX_LIBRARY_ITEMS {
                return Err(IoError::InputTooLarge(format!(
                    "library exceeds {} items",
                    MAX_LIBRARY_ITEMS
                )));
            }
            for (idx, group) in groups.into_iter().enumerate() {
                total_elements = total_elements.saturating_add(group.len());
                if total_elements > MAX_SCENE_ELEMENTS {
                    return Err(IoError::InputTooLarge(format!(
                        "library exceeds {} total elements",
                        MAX_SCENE_ELEMENTS
                    )));
                }
                let elements: Vec<Element> = group
                    .into_iter()
                    .filter(|e| !e.is_deleted)
                    .map(restore_element)
                    .collect();
                if !elements.is_empty() {
                    items.push(LibraryItem {
                        id: format!("lib-v1-{idx}-{}", elements[0].id),
                        status: "unpublished".to_string(),
                        elements,
                        created: 0,
                        name: None,
                    });
                }
            }
        }
        2 => {
            let raw_entries = doc.library_items.ok_or(IoError::InvalidElements)?;
            if raw_entries.len() > MAX_LIBRARY_ITEMS {
                return Err(IoError::InputTooLarge(format!(
                    "library exceeds {} items",
                    MAX_LIBRARY_ITEMS
                )));
            }
            for (idx, entry) in raw_entries.into_iter().enumerate() {
                match entry {
                    RawLibraryItemEntry::V2(mut item) => {
                        total_elements = total_elements.saturating_add(item.elements.len());
                        if total_elements > MAX_SCENE_ELEMENTS {
                            return Err(IoError::InputTooLarge(format!(
                                "library exceeds {} total elements",
                                MAX_SCENE_ELEMENTS
                            )));
                        }
                        item.elements = item
                            .elements
                            .into_iter()
                            .filter(|e| !e.is_deleted)
                            .map(restore_element)
                            .collect();
                        if !item.elements.is_empty() {
                            if item.id.trim().is_empty() {
                                item.id = format!("lib-v2-{idx}-{}", item.elements[0].id);
                            }
                            items.push(item);
                        }
                    }
                    RawLibraryItemEntry::V1Elements(els) => {
                        total_elements = total_elements.saturating_add(els.len());
                        if total_elements > MAX_SCENE_ELEMENTS {
                            return Err(IoError::InputTooLarge(format!(
                                "library exceeds {} total elements",
                                MAX_SCENE_ELEMENTS
                            )));
                        }
                        let elements: Vec<Element> = els
                            .into_iter()
                            .filter(|e| !e.is_deleted)
                            .map(restore_element)
                            .collect();
                        if !elements.is_empty() {
                            items.push(LibraryItem {
                                id: format!("lib-v2-{idx}-{}", elements[0].id),
                                status: "unpublished".to_string(),
                                elements,
                                created: 0,
                                name: None,
                            });
                        }
                    }
                }
            }
        }
        v => return Err(IoError::UnsupportedVersion(v)),
    }
    Ok(items)
}

pub fn try_serialize_library(items: &[LibraryItem]) -> Result<String, IoError> {
    let doc = SerializedLibraryDoc {
        kind: LEGACY_LIBRARY_TYPE,
        version: DRAWCRAFT_LIBRARY_VERSION,
        source: "https://drawcraft.app",
        library_items: items,
    };
    Ok(serde_json::to_string_pretty(&doc)?)
}

pub fn serialize_library(items: &[LibraryItem]) -> String {
    try_serialize_library(items).unwrap_or_else(|_| "{}".to_string())
}

fn is_unique_library_item(existing: &[LibraryItem], candidate: &LibraryItem) -> bool {
    !existing.iter().any(|item| {
        item.elements.len() == candidate.elements.len()
            && item
                .elements
                .iter()
                .zip(candidate.elements.iter())
                .all(|(a, b)| a.id == b.id && a.version_nonce == b.version_nonce)
    })
}

pub fn merge_library_items(local: &[LibraryItem], incoming: &[LibraryItem]) -> Vec<LibraryItem> {
    let mut new_items = Vec::new();
    for item in incoming {
        if is_unique_library_item(local, item) {
            new_items.push(item.clone());
        }
    }
    new_items.extend(local.iter().cloned());
    new_items
}

/// Duplicates the library item's elements with fresh unique IDs, groups, bindings, and translates
/// their common bounding-box center to `target_center`.
pub fn instantiate_library_item(
    item: &LibraryItem,
    target_center: Point,
    gen_id: &mut dyn FnMut() -> String,
    gen_seed: &mut dyn FnMut() -> u32,
    gen_nonce: &mut dyn FnMut() -> i64,
    updated_ms: i64,
) -> Vec<Element> {
    if item.elements.is_empty() {
        return Vec::new();
    }
    let empty_groups = HashSet::new();
    let mut dup = duplicate_elements(
        &item.elements,
        None,
        None,
        &empty_groups,
        true,
        gen_id,
        gen_seed,
        gen_nonce,
        updated_ms,
    );
    if let Some([min_x, min_y, max_x, max_y]) = get_common_bounds(dup.duplicated_elements.iter()) {
        let cx = (min_x + max_x) / 2.0;
        let cy = (min_y + max_y) / 2.0;
        let all_ids: Vec<String> = dup
            .duplicated_elements
            .iter()
            .map(|el| el.id.clone())
            .collect();
        translate_elements(
            &mut dup.duplicated_elements,
            &all_ids,
            target_center[0] - cx,
            target_center[1] - cy,
            None,
            gen_nonce,
            updated_ms,
        );
    }
    dup.duplicated_elements
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_library_rejects_corrupt_or_wrong_schema_and_sanitizes_ids() {
        assert!(matches!(
            parse_library(r#"{"type":"excalidrawlib","version":2}"#),
            Err(IoError::InvalidElements)
        ));
        assert!(matches!(
            parse_library(r#"{"type":"excalidrawlib","version":1}"#),
            Err(IoError::InvalidElements)
        ));
        assert!(matches!(
            parse_library(r#"{"type":"excalidraw","version":2,"elements":[]}"#),
            Err(IoError::UnsupportedType(_))
        ));
        assert!(matches!(
            parse_library(r#"{"type":"drawcraftlib","version":99,"libraryItems":[]}"#),
            Err(IoError::UnsupportedVersion(99))
        ));
        assert!(parse_library("{not-json").is_err());

        let blank_id_doc = r#"{
            "type": "drawcraftlib",
            "version": 2,
            "libraryItems": [
                {
                    "id": "   ",
                    "status": "unpublished",
                    "elements": [{"id":"r1","type":"rectangle","width":40,"height":30,"strokeWidth":-5}]
                }
            ]
        }"#;
        let parsed = parse_library(blank_id_doc).expect("blank id is repaired");
        assert_eq!(parsed.len(), 1);
        assert!(!parsed[0].id.trim().is_empty());
        assert_eq!(parsed[0].elements[0].stroke_width, 2.0);
    }
}
