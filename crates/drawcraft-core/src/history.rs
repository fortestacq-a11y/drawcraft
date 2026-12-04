use std::collections::HashSet;

use crate::element::Element;
use crate::scene::Scene;

pub const DEFAULT_HISTORY_LIMIT: usize = 100;

/// Serializable/comparable snapshot of the scene's undoable content and selection state.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryEntry {
    pub elements: Vec<Element>,
    pub selected_element_ids: HashSet<String>,
    pub selected_group_ids: HashSet<String>,
    pub editing_group_id: Option<String>,
}

impl HistoryEntry {
    pub fn capture(scene: &Scene) -> Self {
        Self {
            elements: scene.elements.clone(),
            selected_element_ids: scene.selected_element_ids.clone(),
            selected_group_ids: scene.selected_group_ids.clone(),
            editing_group_id: scene.editing_group_id.clone(),
        }
    }

    pub fn elements_differ(&self, other: &Self) -> bool {
        if self.elements.len() != other.elements.len() {
            return true;
        }
        self.elements
            .iter()
            .zip(other.elements.iter())
            .any(|(a, b)| a.version != b.version || a.version_nonce != b.version_nonce || a != b)
    }

    pub fn restore_into(&self, scene: &mut Scene) {
        scene.elements = self.elements.clone();
        scene.selected_element_ids = self.selected_element_ids.clone();
        scene.selected_group_ids = self.selected_group_ids.clone();
        scene.editing_group_id = self.editing_group_id.clone();
        scene.bump_static_revision();
    }
}

/// Undo/redo stack preserving DrawCraft canvas semantics:
/// - New element-mutating actions push the prior state to `undo_stack` and clear `redo_stack`.
/// - Selection-only changes do not push spurious undo steps or destroy `redo_stack`.
#[derive(Clone, Debug)]
pub struct History {
    undo_stack: Vec<HistoryEntry>,
    redo_stack: Vec<HistoryEntry>,
    max_entries: usize,
}

impl Default for History {
    fn default() -> Self {
        Self::new(DEFAULT_HISTORY_LIMIT)
    }
}

impl History {
    pub fn new(max_entries: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_entries: max_entries.max(1),
        }
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    /// Records a durable element change (`before` -> `after`). No-ops if elements did not change.
    pub fn record_if_changed(&mut self, before: HistoryEntry, after: &HistoryEntry) -> bool {
        if !before.elements_differ(after) {
            return false;
        }
        if self.undo_stack.len() >= self.max_entries {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(before);
        self.redo_stack.clear();
        true
    }

    pub fn undo(&mut self, scene: &mut Scene) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        let current = HistoryEntry::capture(scene);
        self.redo_stack.push(current);
        prev.restore_into(scene);
        true
    }

    pub fn redo(&mut self, scene: &mut Scene) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let current = HistoryEntry::capture(scene);
        self.undo_stack.push(current);
        next.restore_into(scene);
        true
    }
}
