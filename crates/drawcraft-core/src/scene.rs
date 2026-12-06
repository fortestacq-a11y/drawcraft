use std::collections::{HashMap, HashSet};

use drawcraft_math::{is_point_within_bounds, Point};

use crate::binding::fix_bindings_after_deletion;
use crate::bounds::{get_common_bounds, get_element_bounds, Bounds};
use crate::collision::hit_element_itself;
use crate::constants::{
    COLOR_WHITE, DEFAULT_COLLISION_THRESHOLD, DEFAULT_GRID_SIZE, DEFAULT_GRID_STEP, MAX_ZOOM,
    MIN_ZOOM,
};
use crate::element::Element;
use crate::frame::get_frame_name_bounds;
use crate::groups::{
    add_elements_to_new_group, select_groups_from_elements, ungroup_selected_elements,
};
use crate::io::BinaryFileData;
use crate::text::{
    get_bound_text_element, get_bound_text_position_on_arrow, is_valid_text_container,
};
use crate::zindex::{apply_zindex_action, ZOrderAction};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub scroll_x: f64,
    pub scroll_y: f64,
    pub zoom: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            scroll_x: 0.0,
            scroll_y: 0.0,
            zoom: 1.0,
        }
    }
}

impl Camera {
    #[inline]
    pub fn scene_to_screen(&self, x: f64, y: f64) -> (f32, f32) {
        (
            ((x + self.scroll_x) * self.zoom) as f32,
            ((y + self.scroll_y) * self.zoom) as f32,
        )
    }

    #[inline]
    pub fn screen_to_scene(&self, x: f32, y: f32) -> Point {
        [
            x as f64 / self.zoom - self.scroll_x,
            y as f64 / self.zoom - self.scroll_y,
        ]
    }

    pub fn set_zoom_at(&mut self, next_zoom: f64, screen: (f32, f32)) {
        let next = next_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let scene = self.screen_to_scene(screen.0, screen.1);
        self.zoom = next;
        self.scroll_x = screen.0 as f64 / next - scene[0];
        self.scroll_y = screen.1 as f64 / next - scene[1];
    }

    pub fn zoom_at(&mut self, factor: f64, screen: (f32, f32)) {
        self.set_zoom_at(self.zoom * factor, screen);
    }

    pub fn zoom_to_rect(&mut self, rect: Bounds, viewport_w: f32, viewport_h: f32) {
        let pad = 50.0;
        let w = (rect[2] - rect[0] + pad * 2.0).max(1.0);
        let h = (rect[3] - rect[1] + pad * 2.0).max(1.0);
        let zoom = (viewport_w as f64 / w)
            .min(viewport_h as f64 / h)
            .clamp(MIN_ZOOM, MAX_ZOOM);
        self.zoom = zoom;
        self.scroll_x = viewport_w as f64 / (2.0 * zoom) - (rect[0] + rect[2]) / 2.0;
        self.scroll_y = viewport_h as f64 / (2.0 * zoom) - (rect[1] + rect[3]) / 2.0;
    }

    pub fn visible_bounds(&self, viewport_w: f32, viewport_h: f32) -> Bounds {
        let tl = self.screen_to_scene(0.0, 0.0);
        let br = self.screen_to_scene(viewport_w, viewport_h);
        [tl[0], tl[1], br[0], br[1]]
    }
}

/// Core whiteboard state (elements, selection, groups, camera, view config).
/// Completely OS-independent.
#[derive(Clone, Debug)]
pub struct Scene {
    pub elements: Vec<Element>,
    pub camera: Camera,
    pub selected_element_ids: HashSet<String>,
    pub selected_group_ids: HashSet<String>,
    pub editing_group_id: Option<String>,
    pub view_background_color: String,
    pub dark_mode: bool,
    pub grid_mode_enabled: bool,
    pub objects_snap_mode_enabled: bool,
    pub grid_size: i64,
    pub grid_step: i64,
    pub files: HashMap<String, BinaryFileData>,
    /// Monotonically incremented whenever static-scene state changes.
    pub static_revision: u64,
    nonce_counter: i64,
    seed_counter: u32,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

impl Scene {
    pub fn new() -> Self {
        Self {
            elements: Vec::new(),
            camera: Camera::default(),
            selected_element_ids: HashSet::new(),
            selected_group_ids: HashSet::new(),
            editing_group_id: None,
            view_background_color: COLOR_WHITE.to_string(),
            dark_mode: false,
            grid_mode_enabled: false,
            objects_snap_mode_enabled: false,
            grid_size: DEFAULT_GRID_SIZE,
            grid_step: DEFAULT_GRID_STEP,
            files: HashMap::new(),
            static_revision: 1,
            nonce_counter: 1,
            seed_counter: 1,
        }
    }

    pub fn bump_static_revision(&mut self) {
        self.static_revision = self.static_revision.wrapping_add(1);
    }

    pub fn toggle_grid_mode(&mut self) {
        self.grid_mode_enabled = !self.grid_mode_enabled;
        if self.grid_mode_enabled {
            self.objects_snap_mode_enabled = false;
            if self.grid_size <= 0 {
                self.grid_size = DEFAULT_GRID_SIZE;
            }
        }
        self.bump_static_revision();
    }

    pub fn toggle_objects_snap_mode(&mut self) {
        self.objects_snap_mode_enabled = !self.objects_snap_mode_enabled;
        if self.objects_snap_mode_enabled {
            self.grid_mode_enabled = false;
        }
    }

    pub fn next_nonce(&mut self) -> i64 {
        self.nonce_counter = self.nonce_counter.wrapping_mul(48271).max(1);
        self.nonce_counter & 0x7FFF_FFFF
    }

    pub fn next_seed(&mut self) -> u32 {
        self.seed_counter = self.seed_counter.wrapping_mul(48271).max(1);
        self.seed_counter & 0x7FFF_FFFF
    }

    pub fn non_deleted_elements(&self) -> impl Iterator<Item = &Element> {
        self.elements.iter().filter(|e| !e.is_deleted)
    }

    pub fn selected_elements(&self) -> Vec<&Element> {
        self.elements
            .iter()
            .filter(|e| !e.is_deleted && self.selected_element_ids.contains(&e.id))
            .collect()
    }

    pub fn selection_bounds(&self) -> Option<Bounds> {
        get_common_bounds(
            self.elements
                .iter()
                .filter(|e| !e.is_deleted && self.selected_element_ids.contains(&e.id)),
        )
    }

    pub fn content_bounds(&self) -> Option<Bounds> {
        get_common_bounds(self.non_deleted_elements())
    }

    pub fn hit_test_topmost(&self, point: Point) -> Option<usize> {
        for (idx, el) in self.elements.iter().enumerate().rev() {
            if el.is_deleted {
                continue;
            }
            // Bound text belongs to its container for selection
            if el.is_text() && el.container_id.is_some() {
                continue;
            }
            let threshold = (el.stroke_width / 2.0 + 0.1)
                .max(0.85 * DEFAULT_COLLISION_THRESHOLD / self.camera.zoom);
            if el.is_frame_like() {
                let nb = get_frame_name_bounds(el, self.camera.zoom);
                if is_point_within_bounds(
                    [nb[0] - threshold, nb[1] - threshold],
                    point,
                    [nb[2] + threshold, nb[3] + threshold],
                ) {
                    return Some(idx);
                }
            }
            if hit_element_itself(point, el, threshold, false) {
                return Some(idx);
            }
            if el.is_arrow() {
                if let Some(label) = get_bound_text_element(el, &self.elements) {
                    let [lx, ly] = get_bound_text_position_on_arrow(el, label);
                    let mut acc = label.clone();
                    acc.x = lx;
                    acc.y = ly;
                    acc.angle = 0.0;
                    if hit_element_itself(point, &acc, threshold, true) {
                        return Some(idx);
                    }
                }
            }
        }
        None
    }

    /// Hit-test helper for double-click actions: falls back to checking the interior of
    /// empty/transparent text containers (`rectangle`, `diamond`, `ellipse`) so double-clicking
    /// the center of an unfilled box still creates/edits its bound label.
    pub fn hit_test_for_double_click(&self, point: Point) -> Option<usize> {
        if let Some(idx) = self.hit_test_topmost(point) {
            return Some(idx);
        }
        for (idx, el) in self.elements.iter().enumerate().rev() {
            if el.is_deleted || !is_valid_text_container(el) || el.is_arrow() {
                continue;
            }
            let threshold = (el.stroke_width / 2.0 + 0.1)
                .max(0.85 * DEFAULT_COLLISION_THRESHOLD / self.camera.zoom);
            if hit_element_itself(point, el, threshold, true) {
                return Some(idx);
            }
        }
        None
    }

    pub fn normalize_group_selection(&mut self) {
        self.selected_group_ids = select_groups_from_elements(
            &self.elements,
            &mut self.selected_element_ids,
            self.editing_group_id.as_deref(),
        );
    }

    pub fn select_all(&mut self) {
        self.selected_element_ids.clear();
        for el in &self.elements {
            if !el.is_deleted && !(el.is_text() && el.container_id.is_some()) {
                self.selected_element_ids.insert(el.id.clone());
            }
        }
        self.normalize_group_selection();
    }

    pub fn clear_selection(&mut self) {
        self.selected_element_ids.clear();
        self.selected_group_ids.clear();
        self.editing_group_id = None;
    }

    pub fn update_marquee_selection(&mut self, rect: Bounds) {
        self.selected_element_ids.clear();
        for el in &self.elements {
            if el.is_deleted || (el.is_text() && el.container_id.is_some()) {
                continue;
            }
            let b = get_element_bounds(el, false);
            if b[0] >= rect[0] && b[1] >= rect[1] && b[2] <= rect[2] && b[3] <= rect[3] {
                self.selected_element_ids.insert(el.id.clone());
            }
        }
        self.normalize_group_selection();
    }

    pub fn group_selected(&mut self, new_group_id: String, updated_ms: i64) -> bool {
        let mut nonce = self.nonce_counter;
        let mut gen = || {
            nonce = nonce.wrapping_mul(48271).max(1);
            nonce & 0x7FFF_FFFF
        };
        let ok = add_elements_to_new_group(
            &mut self.elements,
            &self.selected_element_ids,
            new_group_id,
            self.editing_group_id.as_deref(),
            &mut gen,
            updated_ms,
        );
        self.nonce_counter = nonce;
        if ok {
            self.normalize_group_selection();
            self.bump_static_revision();
        }
        ok
    }

    pub fn ungroup_selected(&mut self, updated_ms: i64) -> bool {
        let mut nonce = self.nonce_counter;
        let mut gen = || {
            nonce = nonce.wrapping_mul(48271).max(1);
            nonce & 0x7FFF_FFFF
        };
        let ok = ungroup_selected_elements(
            &mut self.elements,
            &self.selected_element_ids,
            &self.selected_group_ids,
            &mut gen,
            updated_ms,
        );
        self.nonce_counter = nonce;
        if ok {
            self.normalize_group_selection();
            self.bump_static_revision();
        }
        ok
    }

    pub fn zindex_action(&mut self, action: ZOrderAction) -> bool {
        let changed = apply_zindex_action(&mut self.elements, &self.selected_element_ids, action);
        if changed {
            self.bump_static_revision();
        }
        changed
    }

    pub fn delete_selected(&mut self, updated_ms: i64) -> bool {
        if self.selected_element_ids.is_empty() {
            return false;
        }
        let mut to_delete = self.selected_element_ids.clone();
        let deleted_frames: HashSet<String> = self
            .elements
            .iter()
            .filter(|el| !el.is_deleted && el.is_frame_like() && to_delete.contains(&el.id))
            .map(|el| el.id.clone())
            .collect();
        // Also delete bound text owned by deleted containers/arrows.
        for el in &self.elements {
            if !el.is_deleted
                && el.is_text()
                && el
                    .container_id
                    .as_ref()
                    .is_some_and(|cid| self.selected_element_ids.contains(cid))
            {
                to_delete.insert(el.id.clone());
            }
        }
        let mut deleted_ids = Vec::new();
        let mut released_children = HashSet::new();
        let mut nonce = self.nonce_counter;
        for el in &mut self.elements {
            if el.is_deleted {
                continue;
            }
            if to_delete.contains(&el.id) {
                el.is_deleted = true;
                nonce = nonce.wrapping_mul(48271).max(1);
                el.bump_version(nonce & 0x7FFF_FFFF, updated_ms);
                deleted_ids.push(el.id.clone());
            } else if el
                .frame_id
                .as_ref()
                .is_some_and(|fid| deleted_frames.contains(fid))
            {
                // Deleting a frame via Delete releases its children onto canvas and selects them.
                el.frame_id = None;
                nonce = nonce.wrapping_mul(48271).max(1);
                el.bump_version(nonce & 0x7FFF_FFFF, updated_ms);
                if !(el.is_text() && el.container_id.is_some()) {
                    released_children.insert(el.id.clone());
                }
            }
        }
        if !deleted_ids.is_empty() {
            let mut gen = || {
                nonce = nonce.wrapping_mul(48271).max(1);
                nonce & 0x7FFF_FFFF
            };
            fix_bindings_after_deletion(&mut self.elements, &deleted_ids, &mut gen, updated_ms);
            self.nonce_counter = nonce;
            self.clear_selection();
            if !released_children.is_empty() {
                self.selected_element_ids = released_children;
                self.normalize_group_selection();
            }
            self.bump_static_revision();
            true
        } else {
            self.nonce_counter = nonce;
            false
        }
    }

    /// Erases elements by ID along with their frame children and container-bound text,
    /// matching DrawCraft scene erasure rules.
    pub fn erase_element_ids(&mut self, ids: &HashSet<String>, updated_ms: i64) -> bool {
        if ids.is_empty() {
            return false;
        }
        let mut to_delete = ids.clone();
        for el in &self.elements {
            if el.is_deleted {
                continue;
            }
            if el.frame_id.as_ref().is_some_and(|fid| ids.contains(fid))
                || (el.is_text()
                    && el
                        .container_id
                        .as_ref()
                        .is_some_and(|cid| ids.contains(cid)))
            {
                to_delete.insert(el.id.clone());
            }
        }
        let mut deleted_ids = Vec::new();
        let mut nonce = self.nonce_counter;
        for el in &mut self.elements {
            if !el.is_deleted && to_delete.contains(&el.id) {
                el.is_deleted = true;
                nonce = nonce.wrapping_mul(48271).max(1);
                el.bump_version(nonce & 0x7FFF_FFFF, updated_ms);
                deleted_ids.push(el.id.clone());
                self.selected_element_ids.remove(&el.id);
            }
        }
        if deleted_ids.is_empty() {
            self.nonce_counter = nonce;
            return false;
        }
        let mut gen = || {
            nonce = nonce.wrapping_mul(48271).max(1);
            nonce & 0x7FFF_FFFF
        };
        fix_bindings_after_deletion(&mut self.elements, &deleted_ids, &mut gen, updated_ms);
        self.nonce_counter = nonce;
        self.normalize_group_selection();
        self.bump_static_revision();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_at_and_set_zoom_at_keep_pivot_stationary() {
        let mut cam = Camera {
            scroll_x: -120.0,
            scroll_y: -80.0,
            zoom: 1.92,
        };
        let pivot = (640.0_f32, 382.0_f32);
        let before_scene = cam.screen_to_scene(pivot.0, pivot.1);

        // Zoom from 192% to ~211%
        cam.zoom_at(1.1, pivot);
        let after_screen = cam.scene_to_screen(before_scene[0], before_scene[1]);
        assert!(
            (after_screen.0 - pivot.0).abs() < 1e-3 && (after_screen.1 - pivot.1).abs() < 1e-3,
            "pivot drifted from {pivot:?} to {after_screen:?}"
        );

        // Cursor zoom at an off-center point
        let cursor = (910.0_f32, 220.0_f32);
        let cursor_scene = cam.screen_to_scene(cursor.0, cursor.1);
        cam.zoom_at(0.75, cursor);
        let cursor_after = cam.scene_to_screen(cursor_scene[0], cursor_scene[1]);
        assert!(
            (cursor_after.0 - cursor.0).abs() < 1e-3 && (cursor_after.1 - cursor.1).abs() < 1e-3,
            "cursor pivot drifted from {cursor:?} to {cursor_after:?}"
        );

        // Reset zoom to 100% around center keeps center stationary
        let center_scene = cam.screen_to_scene(pivot.0, pivot.1);
        cam.set_zoom_at(1.0, pivot);
        assert!((cam.zoom - 1.0).abs() < 1e-9);
        let center_after = cam.scene_to_screen(center_scene[0], center_scene[1]);
        assert!(
            (center_after.0 - pivot.0).abs() < 1e-3 && (center_after.1 - pivot.1).abs() < 1e-3,
            "reset zoom drifted center from {pivot:?} to {center_after:?}"
        );

        // Clamps to MIN_ZOOM..=MAX_ZOOM
        cam.zoom_at(0.0001, pivot);
        assert!((cam.zoom - MIN_ZOOM).abs() < 1e-9);
        cam.zoom_at(10000.0, pivot);
        assert!((cam.zoom - MAX_ZOOM).abs() < 1e-9);
    }

    #[test]
    fn zoom_to_rect_centers_content_in_viewport() {
        let mut cam = Camera::default();
        cam.zoom_to_rect([500.0, 300.0, 700.0, 400.0], 1280.0, 764.0);
        let screen_center = cam.scene_to_screen(600.0, 350.0);
        assert!((screen_center.0 - 640.0).abs() < 1e-3);
        assert!((screen_center.1 - 382.0).abs() < 1e-3);
    }
}
