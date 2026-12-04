use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

use excalidraw_core::binding::{
    bind_arrow_endpoint, find_bindable_target, fix_bindings_after_deletion, unbind_arrow_endpoint,
    update_bound_elements,
};
use excalidraw_core::bounds::{
    element_center_point, get_common_bounds, get_element_absolute_coords, get_transform_handles,
    get_transform_handles_from_coords, hit_test_transform_handles, Bounds,
    TransformHandleDirection, TransformHandleType,
};
use excalidraw_core::duplicate::{
    build_clipboard_json, duplicate_elements, parse_clipboard_json, translate_elements,
};
use excalidraw_core::elbow::update_elbow_arrow_route;
use excalidraw_core::groups::get_selected_group_for_element;
use excalidraw_core::history::{History, HistoryEntry};
use excalidraw_core::snapping::{
    get_grid_point, get_snap_lines_at_pointer, is_snapping_enabled, snap_dragged_elements,
    snap_new_element, snap_resizing_elements, SnapLine,
};
use excalidraw_core::text::{
    get_bound_text_element, is_valid_text_container, update_bound_text_for_container,
};
use excalidraw_core::transform::{
    get_perfect_element_size, resize_multiple_elements_from_pointer,
    resize_single_element_from_pointer, rotate_multiple_elements, rotate_single_element,
    OriginalElements,
};
use excalidraw_core::zindex::ZOrderAction;
use excalidraw_core::{
    get_line_height, measure_text, BinaryFileData, BoundElement, Element, Roundness,
    RoundnessType, Scene, DEFAULT_ADAPTIVE_RADIUS, DEFAULT_FONT_FAMILY, DEFAULT_FONT_SIZE,
    DEFAULT_TRANSFORM_HANDLE_SPACING,
};
use excalidraw_math::{point_rotate_rads, Point};
use excalidraw_render::{decode_raster_bytes, encode_data_url};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Selection,
    Hand,
    Rectangle,
    Diamond,
    Ellipse,
    Arrow,
    Line,
    Freedraw,
    Text,
}

#[derive(Clone, Debug)]
pub struct EditingTextState {
    pub element_id: String,
    pub buffer: String,
    pub before_snapshot: HistoryEntry,
}

#[derive(Clone, Debug)]
pub enum Interaction {
    None,
    Panning {
        origin_screen: (f32, f32),
        origin_scroll: (f64, f64),
    },
    Marquee {
        origin: Point,
        current: Point,
    },
    Moving {
        origin: Point,
        original: HashMap<String, (f64, f64)>,
    },
    Resizing {
        dir: TransformHandleDirection,
        original: OriginalElements,
        selected_ids: Vec<String>,
    },
    Rotating {
        center: Point,
        original: OriginalElements,
        selected_ids: Vec<String>,
    },
    Creating {
        index: usize,
        origin: Point,
    },
    CreatingLinear {
        index: usize,
        origin: Point,
        multi_point: bool,
        has_dragged: bool,
    },
    CreatingFreedraw {
        index: usize,
        origin: Point,
    },
    DraggingLinearPoint {
        index: usize,
        point_idx: usize,
    },
}

pub fn random_id() -> String {
    let mut bytes = [0u8; 16];
    let _ = getrandom::getrandom(&mut bytes);
    let mut out = String::with_capacity(21);
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-";
    for b in bytes {
        out.push(ALPHABET[(b & 63) as usize] as char);
    }
    out
}

pub fn random_seed() -> u32 {
    let mut bytes = [0u8; 4];
    let _ = getrandom::getrandom(&mut bytes);
    (u32::from_le_bytes(bytes) & 0x7FFF_FFFF).max(1)
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn snap_angle_point(prev: Point, target: Point) -> Point {
    let dx = target[0] - prev[0];
    let dy = target[1] - prev[1];
    let len = dx.hypot(dy);
    if len < 1e-6 {
        return target;
    }
    let step = PI / 12.0; // 15 deg SHIFT_LOCKING_ANGLE
    let angle = (dy.atan2(dx) / step).round() * step;
    [prev[0] + len * angle.cos(), prev[1] + len * angle.sin()]
}

fn update_linear_dimensions(el: &mut Element) {
    let Some(pts) = el.points.as_deref() else {
        return;
    };
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in pts {
        min_x = min_x.min(p[0]);
        min_y = min_y.min(p[1]);
        max_x = max_x.max(p[0]);
        max_y = max_y.max(p[1]);
    }
    if min_x.is_finite() {
        el.width = (max_x - min_x).abs();
        el.height = (max_y - min_y).abs();
    }
}

fn normalize_linear_anchor(el: &mut Element) {
    let Some(pts) = el.points.as_mut() else {
        return;
    };
    if pts.is_empty() {
        return;
    }
    let p0 = pts[0];
    if p0[0] != 0.0 || p0[1] != 0.0 {
        el.x += p0[0];
        el.y += p0[1];
        for p in pts.iter_mut() {
            p[0] -= p0[0];
            p[1] -= p0[1];
        }
    }
    update_linear_dimensions(el);
}

fn normalize_freedraw_element(el: &mut Element) {
    let Some(pts) = el.points.as_mut() else {
        return;
    };
    if pts.is_empty() {
        return;
    }
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in pts.iter() {
        min_x = min_x.min(p[0]);
        min_y = min_y.min(p[1]);
        max_x = max_x.max(p[0]);
        max_y = max_y.max(p[1]);
    }
    el.x += min_x;
    el.y += min_y;
    for p in pts.iter_mut() {
        p[0] -= min_x;
        p[1] -= min_y;
    }
    el.width = (max_x - min_x).max(1.0);
    el.height = (max_y - min_y).max(1.0);
    el.last_committed_point = pts.last().copied();
}

pub struct EditorController {
    pub scene: Scene,
    pub active_tool: Tool,
    pub tool_locked: bool,
    pub default_arrow_elbowed: bool,
    pub interaction: Interaction,
    pub editing_text: Option<EditingTextState>,
    pub editing_linear_id: Option<String>,
    pub suggested_binding_target_ids: Vec<String>,
    pub snap_lines: Vec<SnapLine>,
    pub history: History,
    pending_gesture_before: Option<HistoryEntry>,
    pub clipboard_text: Option<String>,
    pub status_message: Option<String>,
}

impl Default for EditorController {
    fn default() -> Self {
        Self::new()
    }
}

impl EditorController {
    pub fn new() -> Self {
        Self {
            scene: Scene::new(),
            active_tool: Tool::Selection,
            tool_locked: false,
            default_arrow_elbowed: false,
            interaction: Interaction::None,
            editing_text: None,
            editing_linear_id: None,
            suggested_binding_target_ids: Vec::new(),
            snap_lines: Vec::new(),
            history: History::default(),
            pending_gesture_before: None,
            clipboard_text: None,
            status_message: None,
        }
    }

    pub fn load_scene_str(&mut self, json: &str, viewport_w: f32, viewport_h: f32) -> Result<(), String> {
        let loaded = excalidraw_core::parse_scene(json).map_err(|e| e.to_string())?;
        self.scene.elements = loaded.elements;
        self.scene.view_background_color = loaded.view_background_color;
        self.scene.dark_mode = loaded.dark_mode;
        self.scene.grid_mode_enabled = loaded.grid_mode_enabled;
        self.scene.grid_size = loaded.grid_size;
        self.scene.grid_step = loaded.grid_step;
        self.scene.files = loaded.files;
        self.editing_text = None;
        self.editing_linear_id = None;
        self.suggested_binding_target_ids.clear();
        self.snap_lines.clear();
        self.history.clear();
        self.pending_gesture_before = None;
        self.interaction = Interaction::None;
        self.scene.clear_selection();
        if let Some(bounds) = self.scene.content_bounds() {
            self.scene.camera.zoom_to_rect(bounds, viewport_w, viewport_h);
        }
        self.scene.bump_static_revision();
        Ok(())
    }

    pub fn marquee_bounds(&self) -> Option<Bounds> {
        if let Interaction::Marquee { origin, current } = self.interaction {
            Some([
                origin[0].min(current[0]),
                origin[1].min(current[1]),
                origin[0].max(current[0]),
                origin[1].max(current[1]),
            ])
        } else {
            None
        }
    }

    pub fn hit_transform_handle(&self, scene_pt: Point) -> Option<TransformHandleType> {
        let selected = self.scene.selected_elements();
        if selected.is_empty() {
            return None;
        }
        if selected.len() == 1 {
            let el = selected[0];
            let handles = get_transform_handles(el, self.scene.camera.zoom);
            let coords = get_element_absolute_coords(el);
            hit_test_transform_handles(
                coords,
                el.angle,
                self.scene.camera.zoom,
                &handles,
                scene_pt[0],
                scene_pt[1],
                DEFAULT_TRANSFORM_HANDLE_SPACING,
                true,
            )
        } else {
            let cb = self.scene.selection_bounds()?;
            let coords = [
                cb[0],
                cb[1],
                cb[2],
                cb[3],
                (cb[0] + cb[2]) / 2.0,
                (cb[1] + cb[3]) / 2.0,
            ];
            let handles = get_transform_handles_from_coords(
                coords,
                0.0,
                self.scene.camera.zoom,
                false,
                true,
                DEFAULT_TRANSFORM_HANDLE_SPACING,
                DEFAULT_TRANSFORM_HANDLE_SPACING,
            );
            hit_test_transform_handles(
                coords,
                0.0,
                self.scene.camera.zoom,
                &handles,
                scene_pt[0],
                scene_pt[1],
                DEFAULT_TRANSFORM_HANDLE_SPACING,
                true,
            )
        }
    }

    fn hit_editing_linear_point(&self, scene_pt: Point) -> Option<(usize, usize)> {
        let id = self.editing_linear_id.as_deref()?;
        let (idx, el) = self
            .scene
            .elements
            .iter()
            .enumerate()
            .find(|(_, e)| e.id == id && !e.is_deleted)?;
        let pts = el.points.as_deref()?;
        let center = element_center_point(el);
        let thresh = 8.0 / self.scene.camera.zoom.max(0.1);
        for (pi, p) in pts.iter().enumerate() {
            let gp = point_rotate_rads([el.x + p[0], el.y + p[1]], center, el.angle);
            if (scene_pt[0] - gp[0]).hypot(scene_pt[1] - gp[1]) <= thresh {
                return Some((idx, pi));
            }
        }
        None
    }

    fn flush_pending_history(&mut self) {
        if let Some(before) = self.pending_gesture_before.take() {
            let after = HistoryEntry::capture(&self.scene);
            self.history.record_if_changed(before, &after);
        }
    }

    pub fn undo(&mut self) -> bool {
        if self.editing_text.is_some() {
            self.commit_text_edit();
        }
        if matches!(
            self.interaction,
            Interaction::CreatingLinear {
                multi_point: true,
                ..
            }
        ) {
            self.finish_linear_creation();
        }
        self.interaction = Interaction::None;
        self.editing_linear_id = None;
        self.suggested_binding_target_ids.clear();
        self.snap_lines.clear();
        self.pending_gesture_before = None;
        let ok = self.history.undo(&mut self.scene);
        if ok {
            self.status_message = Some("Undo".to_string());
        }
        ok
    }

    pub fn redo(&mut self) -> bool {
        if self.editing_text.is_some() {
            self.commit_text_edit();
        }
        self.interaction = Interaction::None;
        self.editing_linear_id = None;
        self.suggested_binding_target_ids.clear();
        self.snap_lines.clear();
        self.pending_gesture_before = None;
        let ok = self.history.redo(&mut self.scene);
        if ok {
            self.status_message = Some("Redo".to_string());
        }
        ok
    }

    pub fn delete_selected(&mut self) -> bool {
        let before = HistoryEntry::capture(&self.scene);
        let ok = self.scene.delete_selected(now_ms());
        if ok {
            self.history
                .record_if_changed(before, &HistoryEntry::capture(&self.scene));
        }
        ok
    }

    pub fn group_selected(&mut self) -> bool {
        let before = HistoryEntry::capture(&self.scene);
        let ok = self.scene.group_selected(random_id(), now_ms());
        if ok {
            self.history
                .record_if_changed(before, &HistoryEntry::capture(&self.scene));
        }
        ok
    }

    pub fn ungroup_selected(&mut self) -> bool {
        let before = HistoryEntry::capture(&self.scene);
        let ok = self.scene.ungroup_selected(now_ms());
        if ok {
            self.history
                .record_if_changed(before, &HistoryEntry::capture(&self.scene));
        }
        ok
    }

    pub fn zindex_action(&mut self, action: ZOrderAction) -> bool {
        let before = HistoryEntry::capture(&self.scene);
        let ok = self.scene.zindex_action(action);
        if ok {
            self.history
                .record_if_changed(before, &HistoryEntry::capture(&self.scene));
        }
        ok
    }

    pub fn duplicate_selected(&mut self, dx: f64, dy: f64) -> bool {
        if self.scene.selected_element_ids.is_empty() {
            return false;
        }
        let before = HistoryEntry::capture(&self.scene);
        let now = now_ms();
        let mut nonce = self.scene.next_nonce();
        let mut seed = self.scene.next_seed();
        let res = duplicate_elements(
            &self.scene.elements,
            Some(&self.scene.selected_element_ids),
            self.scene.editing_group_id.as_deref(),
            &self.scene.selected_group_ids,
            true,
            &mut random_id,
            &mut || {
                seed = seed.wrapping_mul(48271).max(1);
                seed & 0x7FFF_FFFF
            },
            &mut || {
                nonce = nonce.wrapping_mul(48271).max(1);
                nonce & 0x7FFF_FFFF
            },
            now,
        );
        if res.duplicated_elements.is_empty() {
            return false;
        }
        let dup_ids: Vec<String> = res.duplicated_elements.iter().map(|d| d.id.clone()).collect();
        self.scene.elements = res.elements_with_duplicates;
        let grid_sz = if self.scene.grid_mode_enabled && self.scene.grid_size > 0 {
            Some(self.scene.grid_size)
        } else {
            None
        };
        translate_elements(
            &mut self.scene.elements,
            &dup_ids,
            dx,
            dy,
            grid_sz,
            &mut || {
                nonce = nonce.wrapping_mul(48271).max(1);
                nonce & 0x7FFF_FFFF
            },
            now,
        );
        self.scene.selected_element_ids.clear();
        for id in dup_ids {
            let is_bound_text = self
                .scene
                .elements
                .iter()
                .find(|e| e.id == id)
                .is_some_and(|e| e.is_text() && e.container_id.is_some());
            if !is_bound_text {
                self.scene.selected_element_ids.insert(id);
            }
        }
        self.scene.normalize_group_selection();
        self.scene.bump_static_revision();
        self.history
            .record_if_changed(before, &HistoryEntry::capture(&self.scene));
        true
    }

    pub fn copy_selected(&mut self) -> Option<String> {
        let json = build_clipboard_json(
            &self.scene.elements,
            &self.scene.files,
            &self.scene.selected_element_ids,
        )?;
        self.clipboard_text = Some(json.clone());
        self.status_message = Some("Copied selection".to_string());
        Some(json)
    }

    pub fn cut_selected(&mut self) -> Option<String> {
        let json = self.copy_selected()?;
        self.delete_selected();
        self.status_message = Some("Cut selection".to_string());
        Some(json)
    }

    pub fn paste_text(&mut self, raw: &str, target_center: Option<Point>) -> bool {
        let before = HistoryEntry::capture(&self.scene);
        let now = now_ms();
        let mut nonce = self.scene.next_nonce();
        let mut seed = self.scene.next_seed();

        if let Some(clip) = parse_clipboard_json(raw) {
            for (fid, fdata) in clip.files {
                self.scene.files.entry(fid).or_insert(fdata);
            }
            let empty_groups = HashSet::new();
            let res = duplicate_elements(
                &clip.elements,
                None,
                None,
                &empty_groups,
                true,
                &mut random_id,
                &mut || {
                    seed = seed.wrapping_mul(48271).max(1);
                    seed & 0x7FFF_FFFF
                },
                &mut || {
                    nonce = nonce.wrapping_mul(48271).max(1);
                    nonce & 0x7FFF_FFFF
                },
                now,
            );
            if res.duplicated_elements.is_empty() {
                return false;
            }
            let mut pasted = res.duplicated_elements;
            let paste_ids: Vec<String> = pasted.iter().map(|e| e.id.clone()).collect();
            let refs: Vec<&Element> = pasted.iter().collect();
            let (dx, dy) = match (target_center, get_common_bounds(refs.into_iter())) {
                (Some([tx, ty]), Some([min_x, min_y, max_x, max_y])) => {
                    (tx - (min_x + max_x) / 2.0, ty - (min_y + max_y) / 2.0)
                }
                _ => (10.0, 10.0),
            };
            self.scene.elements.append(&mut pasted);
            let grid_sz = if self.scene.grid_mode_enabled && self.scene.grid_size > 0 {
                Some(self.scene.grid_size)
            } else {
                None
            };
            translate_elements(
                &mut self.scene.elements,
                &paste_ids,
                dx,
                dy,
                grid_sz,
                &mut || {
                    nonce = nonce.wrapping_mul(48271).max(1);
                    nonce & 0x7FFF_FFFF
                },
                now,
            );
            self.scene.clear_selection();
            for id in paste_ids {
                let is_bound_text = self
                    .scene
                    .elements
                    .iter()
                    .find(|e| e.id == id)
                    .is_some_and(|e| e.is_text() && e.container_id.is_some());
                if !is_bound_text {
                    self.scene.selected_element_ids.insert(id);
                }
            }
            self.scene.normalize_group_selection();
            self.scene.bump_static_revision();
            self.history
                .record_if_changed(before, &HistoryEntry::capture(&self.scene));
            self.clipboard_text = Some(raw.to_string());
            self.status_message = Some("Pasted elements".to_string());
            return true;
        }

        // Plain-text paste fallback
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return false;
        }
        let lh = get_line_height(DEFAULT_FONT_FAMILY);
        let (mw, mh) = measure_text(trimmed, DEFAULT_FONT_FAMILY, DEFAULT_FONT_SIZE, lh);
        let [cx, cy] = target_center.unwrap_or([100.0, 100.0]);
        let id = random_id();
        let el = Element {
            id: id.clone(),
            kind: "text".to_string(),
            x: cx - mw / 2.0,
            y: cy - mh / 2.0,
            width: mw,
            height: mh,
            seed: random_seed(),
            text: Some(trimmed.to_string()),
            original_text: Some(trimmed.to_string()),
            font_size: Some(DEFAULT_FONT_SIZE),
            font_family: Some(DEFAULT_FONT_FAMILY),
            line_height: Some(lh),
            text_align: Some("left".to_string()),
            vertical_align: Some("top".to_string()),
            auto_resize: Some(true),
            created: Some(now),
            updated: now,
            ..Default::default()
        };
        self.scene.elements.push(el);
        self.scene.clear_selection();
        self.scene.selected_element_ids.insert(id);
        self.scene.bump_static_revision();
        self.history
            .record_if_changed(before, &HistoryEntry::capture(&self.scene));
        true
    }

    pub fn nudge_selected(&mut self, dir_x: f64, dir_y: f64, shift: bool) -> bool {
        if self.scene.selected_element_ids.is_empty() {
            return false;
        }
        let before = HistoryEntry::capture(&self.scene);
        let step = if self.scene.grid_mode_enabled && self.scene.grid_size > 0 {
            self.scene.grid_size as f64
        } else if shift {
            10.0
        } else {
            1.0
        };
        let dx = dir_x * step;
        let dy = dir_y * step;
        let now = now_ms();
        let mut nonce = self.scene.next_nonce();
        let mut gen = || {
            nonce = nonce.wrapping_mul(48271).max(1);
            nonce & 0x7FFF_FFFF
        };
        let mut target_ids: Vec<String> = Vec::new();
        for el in &mut self.scene.elements {
            if !el.is_deleted
                && !el.locked
                && (self.scene.selected_element_ids.contains(&el.id)
                    || el
                        .container_id
                        .as_ref()
                        .is_some_and(|cid| self.scene.selected_element_ids.contains(cid)))
            {
                el.x += dx;
                el.y += dy;
                el.bump_version(gen(), now);
                target_ids.push(el.id.clone());
            }
        }
        if target_ids.is_empty() {
            return false;
        }
        update_bound_elements(&mut self.scene.elements, &target_ids, &mut gen, now);
        self.scene.bump_static_revision();
        self.history
            .record_if_changed(before, &HistoryEntry::capture(&self.scene));
        true
    }

    pub fn open_bound_text_editor_for_container(&mut self, container_id: &str) -> bool {
        let Some(container_idx) = self
            .scene
            .elements
            .iter()
            .position(|e| !e.is_deleted && e.id == container_id)
        else {
            return false;
        };
        if !is_valid_text_container(&self.scene.elements[container_idx]) {
            return false;
        }
        let before_snapshot = HistoryEntry::capture(&self.scene);
        if let Some(existing) =
            get_bound_text_element(&self.scene.elements[container_idx], &self.scene.elements)
                .cloned()
        {
            self.scene.clear_selection();
            self.scene.selected_element_ids.insert(container_id.to_string());
            self.editing_text = Some(EditingTextState {
                element_id: existing.id,
                buffer: existing.original_text.or(existing.text).unwrap_or_default(),
                before_snapshot,
            });
            return true;
        }

        let now = now_ms();
        let mut nonce = self.scene.next_nonce();
        let text_id = random_id();
        let stroke_color = self.scene.elements[container_idx].stroke_color.clone();
        let lh = get_line_height(DEFAULT_FONT_FAMILY);
        let text_el = Element {
            id: text_id.clone(),
            kind: "text".to_string(),
            width: 8.0,
            height: DEFAULT_FONT_SIZE * lh,
            stroke_color,
            seed: random_seed(),
            text: Some(String::new()),
            original_text: Some(String::new()),
            font_size: Some(DEFAULT_FONT_SIZE),
            font_family: Some(DEFAULT_FONT_FAMILY),
            line_height: Some(lh),
            text_align: Some("center".to_string()),
            vertical_align: Some("middle".to_string()),
            container_id: Some(container_id.to_string()),
            auto_resize: Some(true),
            created: Some(now),
            updated: now,
            ..Default::default()
        };
        {
            let c = &mut self.scene.elements[container_idx];
            let bound = c.bound_elements.get_or_insert_with(Vec::new);
            if !bound.iter().any(|b| b.id == text_id) {
                bound.push(BoundElement {
                    id: text_id.clone(),
                    kind: "text".to_string(),
                });
            }
            nonce = nonce.wrapping_mul(48271).max(1);
            c.bump_version(nonce & 0x7FFF_FFFF, now);
        }
        let insert_at = (container_idx + 1).min(self.scene.elements.len());
        self.scene.elements.insert(insert_at, text_el);
        let mut gen = || {
            nonce = nonce.wrapping_mul(48271).max(1);
            nonce & 0x7FFF_FFFF
        };
        update_bound_text_for_container(&mut self.scene.elements, container_id, &mut gen, now);
        self.scene.clear_selection();
        self.scene.selected_element_ids.insert(container_id.to_string());
        self.scene.bump_static_revision();
        self.editing_text = Some(EditingTextState {
            element_id: text_id,
            buffer: String::new(),
            before_snapshot,
        });
        true
    }

    pub fn set_selected_arrow_style(&mut self, style: &str) {
        let before = HistoryEntry::capture(&self.scene);
        let now = now_ms();
        let mut nonce = self.scene.next_nonce();
        let mut gen = || {
            nonce = nonce.wrapping_mul(48271).max(1);
            nonce & 0x7FFF_FFFF
        };
        let selected_ids: Vec<String> = self.scene.selected_element_ids.iter().cloned().collect();
        let mut changed = false;
        let snapshot = self.scene.elements.clone();
        for el in &mut self.scene.elements {
            if !el.is_deleted && el.is_linear() && selected_ids.contains(&el.id) {
                match style {
                    "sharp" => {
                        el.elbowed = None;
                        el.roundness = None;
                    }
                    "curved" => {
                        el.elbowed = None;
                        el.roundness = Some(Roundness {
                            kind: RoundnessType::ProportionalRadius,
                            value: None,
                        });
                    }
                    "elbow" if el.is_arrow() => {
                        el.elbowed = Some(true);
                        el.roundness = None;
                        update_elbow_arrow_route(el, &snapshot, false, self.scene.camera.zoom);
                    }
                    _ => continue,
                }
                el.bump_version(gen(), now);
                changed = true;
            }
        }
        if changed {
            for cid in &selected_ids {
                update_bound_text_for_container(&mut self.scene.elements, cid, &mut gen, now);
            }
            self.scene.bump_static_revision();
            self.history
                .record_if_changed(before, &HistoryEntry::capture(&self.scene));
        }
    }

    pub fn toggle_selected_arrowhead(&mut self, is_start: bool) {
        let before = HistoryEntry::capture(&self.scene);
        let now = now_ms();
        let mut nonce = self.scene.next_nonce();
        let mut gen = || {
            nonce = nonce.wrapping_mul(48271).max(1);
            nonce & 0x7FFF_FFFF
        };
        let selected_ids: Vec<String> = self.scene.selected_element_ids.iter().cloned().collect();
        let mut changed = false;
        const CYCLE: &[Option<&str>] = &[
            None,
            Some("arrow"),
            Some("triangle"),
            Some("bar"),
            Some("circle"),
        ];
        for el in &mut self.scene.elements {
            if !el.is_deleted && el.is_linear() && selected_ids.contains(&el.id) {
                let slot = if is_start {
                    &mut el.start_arrowhead
                } else {
                    &mut el.end_arrowhead
                };
                let idx = CYCLE
                    .iter()
                    .position(|c| c.as_deref() == slot.as_deref())
                    .unwrap_or(0);
                *slot = CYCLE[(idx + 1) % CYCLE.len()].map(str::to_string);
                el.bump_version(gen(), now);
                changed = true;
            }
        }
        if changed {
            self.scene.bump_static_revision();
            self.history
                .record_if_changed(before, &HistoryEntry::capture(&self.scene));
        }
    }

    pub fn update_text_edit(&mut self, text: String) {
        let Some(state) = self.editing_text.as_mut() else {
            return;
        };
        state.buffer = text.clone();
        let target_id = state.element_id.clone();
        let now = now_ms();
        let mut nonce = self.scene.next_nonce();
        let mut container_id: Option<String> = None;
        if let Some(el) = self.scene.elements.iter_mut().find(|e| e.id == target_id) {
            container_id = el.container_id.clone();
            let ff = el.font_family.unwrap_or(DEFAULT_FONT_FAMILY);
            let fs = el.font_size.unwrap_or(DEFAULT_FONT_SIZE);
            let lh = el.line_height.unwrap_or_else(|| get_line_height(ff));
            let (mw, mh) = measure_text(&text, ff, fs, lh);
            el.text = Some(text.clone());
            el.original_text = Some(text);
            el.width = mw.max(8.0);
            el.height = mh.max(fs * lh);
            el.bump_version(nonce, now);
            self.scene.bump_static_revision();
        }
        if let Some(cid) = container_id {
            let mut gen = || {
                nonce = nonce.wrapping_mul(48271).max(1);
                nonce & 0x7FFF_FFFF
            };
            update_bound_text_for_container(&mut self.scene.elements, &cid, &mut gen, now);
            self.scene.bump_static_revision();
        }
    }

    pub fn commit_text_edit(&mut self) {
        let Some(state) = self.editing_text.take() else {
            return;
        };
        let is_empty = state.buffer.trim().is_empty();
        let mut container_id: Option<String> = None;
        let now = now_ms();
        let mut nonce = self.scene.next_nonce();
        if is_empty {
            if let Some(pos) = self
                .scene
                .elements
                .iter()
                .position(|e| e.id == state.element_id)
            {
                container_id = self.scene.elements[pos].container_id.clone();
                self.scene.elements.remove(pos);
                self.scene.selected_element_ids.remove(&state.element_id);
                if let Some(cid) = &container_id {
                    if let Some(c) = self.scene.elements.iter_mut().find(|e| &e.id == cid) {
                        if let Some(bound) = c.bound_elements.as_mut() {
                            bound.retain(|b| b.id != state.element_id);
                            if bound.is_empty() {
                                c.bound_elements = None;
                            }
                        }
                        nonce = nonce.wrapping_mul(48271).max(1);
                        c.bump_version(nonce & 0x7FFF_FFFF, now);
                    }
                }
                self.scene.bump_static_revision();
            }
        } else {
            if let Some(el) = self
                .scene
                .elements
                .iter_mut()
                .find(|e| e.id == state.element_id)
            {
                container_id = el.container_id.clone();
                let ff = el.font_family.unwrap_or(DEFAULT_FONT_FAMILY);
                let fs = el.font_size.unwrap_or(DEFAULT_FONT_SIZE);
                let lh = el.line_height.unwrap_or_else(|| get_line_height(ff));
                let (mw, mh) = measure_text(&state.buffer, ff, fs, lh);
                el.text = Some(state.buffer.clone());
                el.original_text = Some(state.buffer);
                el.width = mw;
                el.height = mh;
                el.bump_version(nonce, now);
                self.scene.bump_static_revision();
            }
            if let Some(cid) = container_id {
                let mut gen = || {
                    nonce = nonce.wrapping_mul(48271).max(1);
                    nonce & 0x7FFF_FFFF
                };
                update_bound_text_for_container(&mut self.scene.elements, &cid, &mut gen, now);
                self.scene.bump_static_revision();
            }
        }
        let after = HistoryEntry::capture(&self.scene);
        self.history
            .record_if_changed(state.before_snapshot, &after);
        if !self.tool_locked {
            self.active_tool = Tool::Selection;
        }
    }

    pub fn finish_linear_creation(&mut self) {
        self.suggested_binding_target_ids.clear();
        self.snap_lines.clear();
        let prev = std::mem::replace(&mut self.interaction, Interaction::None);
        if let Interaction::CreatingLinear { index, .. } = prev {
            let mut remove = false;
            let now = now_ms();
            let mut nonce = self.scene.next_nonce();
            let mut gen = || {
                nonce = nonce.wrapping_mul(48271).max(1);
                nonce & 0x7FFF_FFFF
            };
            if let Some(el) = self.scene.elements.get_mut(index) {
                normalize_linear_anchor(el);
                let total_len: f64 = el
                    .points
                    .as_deref()
                    .map(|pts| {
                        pts.windows(2)
                            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
                            .sum()
                    })
                    .unwrap_or(0.0);
                if total_len < 2.0 {
                    remove = true;
                }
            }
            if remove {
                let id = self.scene.elements[index].id.clone();
                self.scene.elements.remove(index);
                self.scene.selected_element_ids.remove(&id);
                fix_bindings_after_deletion(&mut self.scene.elements, &[id], &mut gen, now);
            } else if let Some(el) = self.scene.elements.get(index) {
                if el.is_elbow_arrow() {
                    let snapshot = self.scene.elements.clone();
                    update_elbow_arrow_route(
                        &mut self.scene.elements[index],
                        &snapshot,
                        false,
                        self.scene.camera.zoom,
                    );
                }
            }
            self.scene.bump_static_revision();
            self.flush_pending_history();
            if !self.tool_locked {
                self.active_tool = Tool::Selection;
            }
        }
    }

    pub fn insert_image_bytes(
        &mut self,
        mime_type: &str,
        bytes: &[u8],
        viewport_w: f32,
        viewport_h: f32,
    ) -> Result<String, String> {
        let before = HistoryEntry::capture(&self.scene);
        let pixmap = decode_raster_bytes(bytes)
            .ok_or_else(|| "Unsupported or corrupt image data".to_string())?;
        let nat_w = pixmap.width() as f64;
        let nat_h = pixmap.height() as f64;
        let max_w = (viewport_w as f64 * 0.6) / self.scene.camera.zoom.max(0.1);
        let max_h = (viewport_h as f64 * 0.6) / self.scene.camera.zoom.max(0.1);
        let scale = (max_w / nat_w).min(max_h / nat_h).min(1.0).max(0.05);
        let w = nat_w * scale;
        let h = nat_h * scale;
        let center = self
            .scene
            .camera
            .screen_to_scene(viewport_w / 2.0, viewport_h / 2.0);
        let now = now_ms();
        let file_id = random_id();
        let data_url = encode_data_url(mime_type, bytes);
        self.scene.files.insert(
            file_id.clone(),
            BinaryFileData {
                mime_type: mime_type.to_string(),
                id: file_id.clone(),
                data_url,
                created: now,
                last_retrieved: None,
            },
        );

        let el_id = random_id();
        let el = Element {
            id: el_id.clone(),
            kind: "image".to_string(),
            x: center[0] - w / 2.0,
            y: center[1] - h / 2.0,
            width: w,
            height: h,
            seed: random_seed(),
            roundness: Some(Roundness {
                kind: RoundnessType::AdaptiveRadius,
                value: None,
            }),
            file_id: Some(file_id),
            status: Some("saved".to_string()),
            scale: Some([1.0, 1.0]),
            created: Some(now),
            updated: now,
            ..Default::default()
        };
        self.scene.elements.push(el);
        self.scene.clear_selection();
        self.scene.selected_element_ids.insert(el_id.clone());
        self.active_tool = Tool::Selection;
        self.scene.bump_static_revision();
        self.history
            .record_if_changed(before, &HistoryEntry::capture(&self.scene));
        Ok(el_id)
    }

    pub fn pointer_down(
        &mut self,
        screen: (f32, f32),
        middle_or_space: bool,
        shift: bool,
        ctrl: bool,
    ) {
        if middle_or_space || self.active_tool == Tool::Hand {
            self.interaction = Interaction::Panning {
                origin_screen: screen,
                origin_scroll: (self.scene.camera.scroll_x, self.scene.camera.scroll_y),
            };
            return;
        }

        if self.editing_text.is_some() {
            self.commit_text_edit();
        }

        let scene_pt = self.scene.camera.screen_to_scene(screen.0, screen.1);

        // If actively placing a multi-point line/arrow, append a point or commit if near start
        if let Interaction::CreatingLinear {
            index,
            multi_point: true,
            ..
        } = self.interaction
        {
            let now = now_ms();
            let nonce = self.scene.next_nonce();
            if let Some(el) = self.scene.elements.get_mut(index) {
                let rel = [scene_pt[0] - el.x, scene_pt[1] - el.y];
                let close_thresh = 8.0 / self.scene.camera.zoom.max(0.1);
                if el.points.as_ref().is_some_and(|p| p.len() >= 3)
                    && rel[0].hypot(rel[1]) <= close_thresh
                {
                    if let Some(last) = el.points.as_mut().and_then(|p| p.last_mut()) {
                        *last = [0.0, 0.0];
                    }
                    el.bump_version(nonce, now);
                    self.finish_linear_creation();
                    return;
                }
                if let Some(pts) = el.points.as_mut() {
                    let prev = pts
                        .len()
                        .checked_sub(2)
                        .and_then(|i| pts.get(i).copied())
                        .unwrap_or([0.0, 0.0]);
                    let snapped = if shift { snap_angle_point(prev, rel) } else { rel };
                    if let Some(last) = pts.last_mut() {
                        *last = snapped;
                    }
                    pts.push(snapped);
                }
                update_linear_dimensions(el);
                el.bump_version(nonce, now);
                self.scene.bump_static_revision();
            }
            return;
        }

        match self.active_tool {
            Tool::Hand => {}
            Tool::Selection => {
                if let Some((idx, pi)) = self.hit_editing_linear_point(scene_pt) {
                    self.pending_gesture_before = Some(HistoryEntry::capture(&self.scene));
                    self.interaction = Interaction::DraggingLinearPoint {
                        index: idx,
                        point_idx: pi,
                    };
                    return;
                }

                if let Some(handle) = self.hit_transform_handle(scene_pt) {
                    self.pending_gesture_before = Some(HistoryEntry::capture(&self.scene));
                    let selected_ids: Vec<String> =
                        self.scene.selected_elements().iter().map(|e| e.id.clone()).collect();
                    let original: OriginalElements = self
                        .scene
                        .elements
                        .iter()
                        .filter(|e| !e.is_deleted && self.scene.selected_element_ids.contains(&e.id))
                        .map(|e| (e.id.clone(), e.clone()))
                        .collect();
                    match handle {
                        TransformHandleType::Rotation => {
                            let center = if selected_ids.len() == 1 {
                                let el = &original[&selected_ids[0]];
                                element_center_point(el)
                            } else {
                                let cb = self.scene.selection_bounds().unwrap();
                                [(cb[0] + cb[2]) / 2.0, (cb[1] + cb[3]) / 2.0]
                            };
                            self.interaction = Interaction::Rotating {
                                center,
                                original,
                                selected_ids,
                            };
                        }
                        TransformHandleType::Dir(dir) => {
                            self.interaction = Interaction::Resizing {
                                dir,
                                original,
                                selected_ids,
                            };
                        }
                    }
                    return;
                }

                if let Some(idx) = self.scene.hit_test_topmost(scene_pt) {
                    let hit_el = self.scene.elements[idx].clone();
                    let hit_id = hit_el.id.clone();

                    if self.editing_linear_id.as_deref() != Some(&hit_id) {
                        self.editing_linear_id = None;
                    }

                    if ctrl {
                        self.scene.editing_group_id = hit_el.group_ids.first().cloned();
                        self.scene.selected_group_ids.clear();
                        self.scene.selected_element_ids.clear();
                        self.scene.selected_element_ids.insert(hit_id.clone());
                    } else if shift {
                        if self.scene.selected_element_ids.contains(&hit_id) {
                            self.scene.selected_element_ids.remove(&hit_id);
                        } else {
                            self.scene.selected_element_ids.insert(hit_id.clone());
                        }
                        self.scene.normalize_group_selection();
                        return;
                    } else if !self.scene.selected_element_ids.contains(&hit_id) {
                        self.scene.selected_element_ids.clear();
                        self.scene.selected_element_ids.insert(hit_id.clone());
                        self.scene.normalize_group_selection();
                        if get_selected_group_for_element(
                            &hit_el,
                            &self.scene.selected_group_ids,
                            self.scene.editing_group_id.as_deref(),
                        )
                        .is_none()
                        {
                            self.scene.editing_group_id = None;
                        }
                    }

                    let original: HashMap<String, (f64, f64)> = self
                        .scene
                        .elements
                        .iter()
                        .filter(|e| !e.is_deleted && self.scene.selected_element_ids.contains(&e.id))
                        .map(|e| (e.id.clone(), (e.x, e.y)))
                        .collect();
                    self.pending_gesture_before = Some(HistoryEntry::capture(&self.scene));
                    self.interaction = Interaction::Moving {
                        origin: scene_pt,
                        original,
                    };
                } else {
                    self.editing_linear_id = None;
                    if !shift {
                        self.scene.clear_selection();
                    }
                    self.interaction = Interaction::Marquee {
                        origin: scene_pt,
                        current: scene_pt,
                    };
                }
            }
            Tool::Rectangle | Tool::Diamond | Tool::Ellipse => {
                self.pending_gesture_before = Some(HistoryEntry::capture(&self.scene));
                let kind = match self.active_tool {
                    Tool::Rectangle => "rectangle",
                    Tool::Diamond => "diamond",
                    Tool::Ellipse => "ellipse",
                    _ => unreachable!(),
                };
                let origin = self.snap_creation_origin(scene_pt, ctrl);
                let roundness = if kind == "rectangle" {
                    Some(Roundness {
                        kind: RoundnessType::AdaptiveRadius,
                        value: Some(DEFAULT_ADAPTIVE_RADIUS),
                    })
                } else if kind == "diamond" {
                    Some(Roundness {
                        kind: RoundnessType::ProportionalRadius,
                        value: None,
                    })
                } else {
                    None
                };
                let now = now_ms();
                let el = Element {
                    id: random_id(),
                    kind: kind.to_string(),
                    x: origin[0],
                    y: origin[1],
                    seed: random_seed(),
                    roundness,
                    created: Some(now),
                    updated: now,
                    ..Default::default()
                };
                self.scene.elements.push(el);
                let index = self.scene.elements.len() - 1;
                self.scene.clear_selection();
                self.scene
                    .selected_element_ids
                    .insert(self.scene.elements[index].id.clone());
                self.scene.bump_static_revision();
                self.interaction = Interaction::Creating { index, origin };
            }
            Tool::Arrow | Tool::Line => {
                self.pending_gesture_before = Some(HistoryEntry::capture(&self.scene));
                let is_arrow = self.active_tool == Tool::Arrow;
                let elbowed = is_arrow && self.default_arrow_elbowed;
                let start_pt = if !is_arrow {
                    self.snap_grid_only(scene_pt, ctrl)
                } else {
                    scene_pt
                };
                let now = now_ms();
                let el = Element {
                    id: random_id(),
                    kind: if is_arrow { "arrow" } else { "line" }.to_string(),
                    x: start_pt[0],
                    y: start_pt[1],
                    seed: random_seed(),
                    roundness: if elbowed {
                        None
                    } else {
                        Some(Roundness {
                            kind: RoundnessType::ProportionalRadius,
                            value: None,
                        })
                    },
                    elbowed: if elbowed { Some(true) } else { None },
                    points: Some(vec![[0.0, 0.0], [0.0, 0.0]]),
                    end_arrowhead: if is_arrow {
                        Some("arrow".to_string())
                    } else {
                        None
                    },
                    created: Some(now),
                    updated: now,
                    ..Default::default()
                };
                let arrow_id = el.id.clone();
                self.scene.elements.push(el);
                let index = self.scene.elements.len() - 1;
                self.suggested_binding_target_ids.clear();
                if is_arrow && !ctrl {
                    if let Some(t_idx) = find_bindable_target(
                        &self.scene.elements,
                        start_pt,
                        self.scene.camera.zoom,
                        Some(&arrow_id),
                    ) {
                        let tid = self.scene.elements[t_idx].id.clone();
                        let mut nonce = self.scene.next_nonce();
                        let mut gen = || {
                            nonce = nonce.wrapping_mul(48271).max(1);
                            nonce & 0x7FFF_FFFF
                        };
                        bind_arrow_endpoint(
                            &mut self.scene.elements,
                            index,
                            true,
                            &tid,
                            "orbit",
                            Some(start_pt),
                            self.scene.camera.zoom,
                            &mut gen,
                            now,
                        );
                        self.suggested_binding_target_ids.push(tid);
                    }
                } else if is_arrow {
                    // Grid snap free start if ctrl isn't held? Here ctrl IS held so leave un-snapped.
                }
                if is_arrow && !ctrl && self.suggested_binding_target_ids.is_empty() {
                    let gs = self.snap_grid_only(start_pt, ctrl);
                    if gs != start_pt {
                        self.scene.elements[index].x = gs[0];
                        self.scene.elements[index].y = gs[1];
                    }
                }
                let final_origin = [self.scene.elements[index].x, self.scene.elements[index].y];
                self.scene.clear_selection();
                self.scene
                    .selected_element_ids
                    .insert(self.scene.elements[index].id.clone());
                self.scene.bump_static_revision();
                self.interaction = Interaction::CreatingLinear {
                    index,
                    origin: final_origin,
                    multi_point: false,
                    has_dragged: false,
                };
            }
            Tool::Freedraw => {
                self.pending_gesture_before = Some(HistoryEntry::capture(&self.scene));
                let now = now_ms();
                let el = Element {
                    id: random_id(),
                    kind: "freedraw".to_string(),
                    x: scene_pt[0],
                    y: scene_pt[1],
                    width: 1.0,
                    height: 1.0,
                    seed: random_seed(),
                    points: Some(vec![[0.0, 0.0]]),
                    pressures: Some(vec![0.5]),
                    simulate_pressure: Some(true),
                    created: Some(now),
                    updated: now,
                    ..Default::default()
                };
                self.scene.elements.push(el);
                let index = self.scene.elements.len() - 1;
                self.scene.clear_selection();
                self.scene
                    .selected_element_ids
                    .insert(self.scene.elements[index].id.clone());
                self.scene.bump_static_revision();
                self.interaction = Interaction::CreatingFreedraw {
                    index,
                    origin: scene_pt,
                };
            }
            Tool::Text => {
                let before_snapshot = HistoryEntry::capture(&self.scene);
                if let Some(idx) = self.scene.hit_test_topmost(scene_pt) {
                    let hit = self.scene.elements[idx].clone();
                    if hit.is_text() {
                        self.scene.clear_selection();
                        self.scene.selected_element_ids.insert(hit.id.clone());
                        self.editing_text = Some(EditingTextState {
                            element_id: hit.id,
                            buffer: hit.text.unwrap_or_default(),
                            before_snapshot,
                        });
                        return;
                    }
                }
                let origin = self.snap_creation_origin(scene_pt, ctrl);
                let now = now_ms();
                let id = random_id();
                let lh = get_line_height(DEFAULT_FONT_FAMILY);
                let (mw, mh) = measure_text(" ", DEFAULT_FONT_FAMILY, DEFAULT_FONT_SIZE, lh);
                let el = Element {
                    id: id.clone(),
                    kind: "text".to_string(),
                    x: origin[0],
                    y: origin[1],
                    width: mw.max(8.0),
                    height: mh.max(DEFAULT_FONT_SIZE * lh),
                    seed: random_seed(),
                    text: Some(String::new()),
                    original_text: Some(String::new()),
                    font_size: Some(DEFAULT_FONT_SIZE),
                    font_family: Some(DEFAULT_FONT_FAMILY),
                    line_height: Some(lh),
                    text_align: Some("left".to_string()),
                    vertical_align: Some("top".to_string()),
                    auto_resize: Some(true),
                    created: Some(now),
                    updated: now,
                    ..Default::default()
                };
                self.scene.elements.push(el);
                self.scene.clear_selection();
                self.scene.selected_element_ids.insert(id.clone());
                self.scene.bump_static_revision();
                self.editing_text = Some(EditingTextState {
                    element_id: id,
                    buffer: String::new(),
                    before_snapshot,
                });
            }
        }
    }

    pub fn pointer_double_click(&mut self, screen: (f32, f32)) {
        if matches!(
            self.interaction,
            Interaction::CreatingLinear {
                multi_point: true,
                ..
            }
        ) {
            self.finish_linear_creation();
            return;
        }
        if self.active_tool != Tool::Selection {
            return;
        }
        let scene_pt = self.scene.camera.screen_to_scene(screen.0, screen.1);
        if let Some(idx) = self.scene.hit_test_for_double_click(scene_pt) {
            let el = self.scene.elements[idx].clone();
            if !el.group_ids.is_empty()
                && self.scene.editing_group_id.as_deref()
                    != el.group_ids.first().map(String::as_str)
            {
                self.scene.editing_group_id = el.group_ids.first().cloned();
                self.scene.selected_group_ids.clear();
                self.scene.selected_element_ids.clear();
                self.scene.selected_element_ids.insert(el.id);
            } else if el.is_text() {
                let before_snapshot = HistoryEntry::capture(&self.scene);
                self.scene.clear_selection();
                self.scene.selected_element_ids.insert(el.id.clone());
                self.editing_text = Some(EditingTextState {
                    element_id: el.id,
                    buffer: el.original_text.or(el.text).unwrap_or_default(),
                    before_snapshot,
                });
            } else if is_valid_text_container(&el) {
                self.open_bound_text_editor_for_container(&el.id);
            } else if el.is_linear() && !el.is_elbow_arrow() {
                self.scene.clear_selection();
                self.scene.selected_element_ids.insert(el.id.clone());
                self.editing_linear_id = Some(el.id);
            }
        }
    }

    fn active_grid_size(&self, ctrl: bool) -> Option<i64> {
        if self.scene.grid_mode_enabled && !ctrl && self.scene.grid_size > 0 {
            Some(self.scene.grid_size)
        } else {
            None
        }
    }

    fn snap_grid_only(&self, pt: Point, ctrl: bool) -> Point {
        get_grid_point(pt[0], pt[1], self.active_grid_size(ctrl))
    }

    fn snap_creation_origin(&self, pt: Point, ctrl: bool) -> Point {
        let obj_snap = is_snapping_enabled(
            self.scene.objects_snap_mode_enabled,
            ctrl,
            self.scene.grid_mode_enabled,
            &[],
        );
        if obj_snap {
            let res = get_snap_lines_at_pointer(
                &self.scene.elements,
                pt,
                self.scene.camera.zoom,
                true,
                None,
            );
            [pt[0] + res.origin_offset[0], pt[1] + res.origin_offset[1]]
        } else {
            self.snap_grid_only(pt, ctrl)
        }
    }

    #[cfg(test)]
    pub fn pointer_moved(&mut self, screen: (f32, f32), shift: bool, alt: bool) {
        self.pointer_moved_with_mods(screen, shift, alt, false);
    }

    pub fn pointer_moved_with_mods(
        &mut self,
        screen: (f32, f32),
        shift: bool,
        alt: bool,
        ctrl: bool,
    ) {
        let scene_pt = self.scene.camera.screen_to_scene(screen.0, screen.1);
        let now = now_ms();
        let grid_sz = self.active_grid_size(ctrl);
        let obj_snap = is_snapping_enabled(
            self.scene.objects_snap_mode_enabled,
            ctrl,
            self.scene.grid_mode_enabled,
            &[],
        );
        let zoom = self.scene.camera.zoom;

        match &mut self.interaction {
            Interaction::None => {
                if obj_snap
                    && matches!(
                        self.active_tool,
                        Tool::Rectangle | Tool::Diamond | Tool::Ellipse | Tool::Text
                    )
                {
                    let res = get_snap_lines_at_pointer(&self.scene.elements, scene_pt, zoom, true, None);
                    self.snap_lines = res.snap_lines;
                } else {
                    self.snap_lines.clear();
                }
            }
            Interaction::Panning {
                origin_screen,
                origin_scroll,
            } => {
                self.snap_lines.clear();
                self.scene.camera.scroll_x =
                    origin_scroll.0 + (screen.0 - origin_screen.0) as f64 / self.scene.camera.zoom;
                self.scene.camera.scroll_y =
                    origin_scroll.1 + (screen.1 - origin_screen.1) as f64 / self.scene.camera.zoom;
            }
            Interaction::Marquee { origin, current } => {
                self.snap_lines.clear();
                *current = scene_pt;
                let rect = [
                    origin[0].min(current[0]),
                    origin[1].min(current[1]),
                    origin[0].max(current[0]),
                    origin[1].max(current[1]),
                ];
                self.scene.update_marquee_selection(rect);
            }
            Interaction::Moving { origin, original } => {
                let dx = scene_pt[0] - origin[0];
                let dy = scene_pt[1] - origin[1];
                let orig_map = original.clone();
                // Restore original positions first so snapping & grid deltas evaluate cleanly from origin
                let mut primary_orig: Option<(f64, f64)> = None;
                for el in &mut self.scene.elements {
                    if let Some(&(ox, oy)) = orig_map.get(&el.id) {
                        if !el.locked {
                            el.x = ox;
                            el.y = oy;
                            if primary_orig.is_none() {
                                primary_orig = Some((ox, oy));
                            }
                        }
                    }
                }

                let (final_dx, final_dy, lines) = if obj_snap {
                    let sel_refs: Vec<&Element> = self
                        .scene
                        .elements
                        .iter()
                        .filter(|e| !e.is_deleted && !e.locked && orig_map.contains_key(&e.id))
                        .collect();
                    let snap = snap_dragged_elements(
                        &self.scene.elements,
                        &sel_refs,
                        [dx, dy],
                        zoom,
                        true,
                        None,
                    );
                    (dx + snap.snap_offset[0], dy + snap.snap_offset[1], snap.snap_lines)
                } else if let (Some(gs), Some((ox0, oy0))) = (grid_sz, primary_orig) {
                    let g = get_grid_point(ox0 + dx, oy0 + dy, Some(gs));
                    (g[0] - ox0, g[1] - oy0, Vec::new())
                } else {
                    (dx, dy, Vec::new())
                };
                self.snap_lines = lines;

                let mut nonce = self.scene.next_nonce();
                let mut moved_ids = Vec::new();
                for el in &mut self.scene.elements {
                    if let Some(&(ox, oy)) = orig_map.get(&el.id) {
                        if !el.locked {
                            el.x = ox + final_dx;
                            el.y = oy + final_dy;
                            nonce = nonce.wrapping_mul(48271).max(1);
                            el.bump_version(nonce & 0x7FFF_FFFF, now);
                            moved_ids.push(el.id.clone());
                        }
                    }
                }
                if !moved_ids.is_empty() {
                    let mut gen = || {
                        nonce = nonce.wrapping_mul(48271).max(1);
                        nonce & 0x7FFF_FFFF
                    };
                    for cid in &moved_ids {
                        update_bound_text_for_container(&mut self.scene.elements, cid, &mut gen, now);
                    }
                    update_bound_elements(&mut self.scene.elements, &moved_ids, &mut gen, now);
                }
                self.scene.bump_static_revision();
            }
            Interaction::Resizing {
                dir,
                original,
                selected_ids,
            } => {
                let dir_val = *dir;
                let orig_clone = original.clone();
                let sel_ids = selected_ids.clone();
                let base_ptr = get_grid_point(scene_pt[0], scene_pt[1], if obj_snap { None } else { grid_sz });

                let (snap_off, drag_off) = if obj_snap {
                    let orig_refs: Vec<&Element> = sel_ids
                        .iter()
                        .filter_map(|id| orig_clone.get(id))
                        .collect();
                    let cur_refs: Vec<&Element> = self
                        .scene
                        .elements
                        .iter()
                        .filter(|e| !e.is_deleted && sel_ids.contains(&e.id))
                        .collect();
                    if let Some([omin_x, omin_y, omax_x, omax_y]) =
                        get_common_bounds(orig_refs.iter().copied())
                    {
                        let hx = if dir_val.includes_e() { omax_x } else { omin_x };
                        let hy = if dir_val.includes_s() { omax_y } else { omin_y };
                        let doff = [
                            if dir_val.includes_e() || dir_val.includes_w() {
                                base_ptr[0] - hx
                            } else {
                                0.0
                            },
                            if dir_val.includes_n() || dir_val.includes_s() {
                                base_ptr[1] - hy
                            } else {
                                0.0
                            },
                        ];
                        let snap = snap_resizing_elements(
                            &self.scene.elements,
                            &cur_refs,
                            &orig_refs,
                            doff,
                            dir_val,
                            zoom,
                            true,
                            None,
                        );
                        (snap.snap_offset, doff)
                    } else {
                        ([0.0, 0.0], [0.0, 0.0])
                    }
                } else {
                    ([0.0, 0.0], [0.0, 0.0])
                };

                let px = base_ptr[0] + snap_off[0];
                let py = base_ptr[1] + snap_off[1];
                let mut nonce_val = self.scene.next_nonce();
                let mut gen = || {
                    nonce_val = nonce_val.wrapping_mul(48271).max(1);
                    nonce_val & 0x7FFF_FFFF
                };
                if sel_ids.len() == 1 {
                    let id = &sel_ids[0];
                    if let (Some(el), Some(orig)) = (
                        self.scene.elements.iter_mut().find(|e| &e.id == id),
                        orig_clone.get(id),
                    ) {
                        resize_single_element_from_pointer(
                            el, orig, dir_val, px, py, shift, alt, &mut gen, now,
                        );
                    }
                } else {
                    resize_multiple_elements_from_pointer(
                        &mut self.scene.elements,
                        &orig_clone,
                        &sel_ids,
                        dir_val,
                        px,
                        py,
                        shift,
                        alt,
                        &mut gen,
                        now,
                    );
                }
                for cid in &sel_ids {
                    update_bound_text_for_container(&mut self.scene.elements, cid, &mut gen, now);
                }
                update_bound_elements(&mut self.scene.elements, &sel_ids, &mut gen, now);

                if obj_snap {
                    let orig_refs: Vec<&Element> = sel_ids
                        .iter()
                        .filter_map(|id| orig_clone.get(id))
                        .collect();
                    let cur_refs: Vec<&Element> = self
                        .scene
                        .elements
                        .iter()
                        .filter(|e| !e.is_deleted && sel_ids.contains(&e.id))
                        .collect();
                    let snap2 = snap_resizing_elements(
                        &self.scene.elements,
                        &cur_refs,
                        &orig_refs,
                        [drag_off[0] + snap_off[0], drag_off[1] + snap_off[1]],
                        dir_val,
                        zoom,
                        true,
                        None,
                    );
                    self.snap_lines = snap2.snap_lines;
                } else {
                    self.snap_lines.clear();
                }
                self.scene.bump_static_revision();
            }
            Interaction::Rotating {
                center,
                original,
                selected_ids,
            } => {
                self.snap_lines.clear();
                let mut nonce_val = self.scene.next_nonce();
                let mut gen = || {
                    nonce_val = nonce_val.wrapping_mul(48271).max(1);
                    nonce_val & 0x7FFF_FFFF
                };
                if selected_ids.len() == 1 {
                    let id = &selected_ids[0];
                    if let Some(el) = self.scene.elements.iter_mut().find(|e| &e.id == id) {
                        rotate_single_element(
                            el,
                            scene_pt[0],
                            scene_pt[1],
                            shift,
                            &mut gen,
                            now,
                        );
                    }
                } else {
                    rotate_multiple_elements(
                        &mut self.scene.elements,
                        original,
                        selected_ids,
                        scene_pt[0],
                        scene_pt[1],
                        shift,
                        center[0],
                        center[1],
                        &mut gen,
                        now,
                    );
                }
                let changed = selected_ids.clone();
                for cid in &changed {
                    update_bound_text_for_container(&mut self.scene.elements, cid, &mut gen, now);
                }
                update_bound_elements(&mut self.scene.elements, &changed, &mut gen, now);
                self.scene.bump_static_revision();
            }
            Interaction::Creating { index, origin } => {
                let idx = *index;
                let orig = *origin;
                let base_pt = get_grid_point(scene_pt[0], scene_pt[1], if obj_snap { None } else { grid_sz });
                let mut target_pt = base_pt;
                if obj_snap {
                    if let Some(el_clone) = self.scene.elements.get(idx).cloned() {
                        let snap = snap_new_element(
                            &self.scene.elements,
                            &el_clone,
                            orig,
                            [base_pt[0] - orig[0], base_pt[1] - orig[1]],
                            zoom,
                            true,
                            None,
                        );
                        target_pt[0] += snap.snap_offset[0];
                        target_pt[1] += snap.snap_offset[1];
                    }
                }
                let mut w = target_pt[0] - orig[0];
                let mut h = target_pt[1] - orig[1];
                if shift {
                    let (ph, pw) = get_perfect_element_size(h, w);
                    w = pw;
                    h = ph;
                }
                let mut nx = if w < 0.0 { orig[0] + w } else { orig[0] };
                let mut ny = if h < 0.0 { orig[1] + h } else { orig[1] };
                let mut abs_w = w.abs();
                let mut abs_h = h.abs();
                if alt {
                    abs_w *= 2.0;
                    abs_h *= 2.0;
                    nx = orig[0] - abs_w / 2.0;
                    ny = orig[1] - abs_h / 2.0;
                }
                let nonce = self.scene.next_nonce();
                if let Some(el) = self.scene.elements.get_mut(idx) {
                    el.x = nx;
                    el.y = ny;
                    el.width = abs_w;
                    el.height = abs_h;
                    el.bump_version(nonce, now);
                }
                if obj_snap {
                    if let Some(el_clone) = self.scene.elements.get(idx).cloned() {
                        let snap2 = snap_new_element(
                            &self.scene.elements,
                            &el_clone,
                            orig,
                            [target_pt[0] - orig[0], target_pt[1] - orig[1]],
                            zoom,
                            true,
                            None,
                        );
                        self.snap_lines = snap2.snap_lines;
                    }
                } else {
                    self.snap_lines.clear();
                }
                self.scene.bump_static_revision();
            }
            Interaction::CreatingLinear {
                index,
                origin,
                has_dragged,
                ..
            } => {
                let idx = *index;
                if (scene_pt[0] - origin[0]).hypot(scene_pt[1] - origin[1]) > 4.0 {
                    *has_dragged = true;
                }
                let mut nonce = self.scene.next_nonce();
                if let Some(el) = self.scene.elements.get_mut(idx) {
                    let rel = [scene_pt[0] - el.x, scene_pt[1] - el.y];
                    if let Some(pts) = el.points.as_mut() {
                        let prev = pts
                            .len()
                            .checked_sub(2)
                            .and_then(|i| pts.get(i).copied())
                            .unwrap_or([0.0, 0.0]);
                        let snapped = if shift { snap_angle_point(prev, rel) } else { rel };
                        if let Some(last) = pts.last_mut() {
                            *last = snapped;
                        }
                    }
                    update_linear_dimensions(el);
                    el.bump_version(nonce, now);
                }
                self.suggested_binding_target_ids.clear();
                if self.scene.elements.get(idx).is_some_and(Element::is_arrow) {
                    let arrow_id = self.scene.elements[idx].id.clone();
                    let zoom = self.scene.camera.zoom;
                    let mut gen = || {
                        nonce = nonce.wrapping_mul(48271).max(1);
                        nonce & 0x7FFF_FFFF
                    };
                    let end_target = if !ctrl {
                        find_bindable_target(&self.scene.elements, scene_pt, zoom, Some(&arrow_id))
                            .map(|ti| self.scene.elements[ti].id.clone())
                    } else {
                        None
                    };
                    if let Some(tid) = end_target {
                        bind_arrow_endpoint(
                            &mut self.scene.elements,
                            idx,
                            false,
                            &tid,
                            "orbit",
                            Some(scene_pt),
                            zoom,
                            &mut gen,
                            now,
                        );
                        self.suggested_binding_target_ids.push(tid);
                    } else {
                        unbind_arrow_endpoint(&mut self.scene.elements, idx, false, &mut gen, now);
                    }
                    if self.scene.elements[idx].is_elbow_arrow() {
                        let snapshot = self.scene.elements.clone();
                        update_elbow_arrow_route(
                            &mut self.scene.elements[idx],
                            &snapshot,
                            true,
                            zoom,
                        );
                    }
                }
                self.scene.bump_static_revision();
            }
            Interaction::CreatingFreedraw { index, origin } => {
                let nonce = self.scene.next_nonce();
                if let Some(el) = self.scene.elements.get_mut(*index) {
                    let rel = [scene_pt[0] - origin[0], scene_pt[1] - origin[1]];
                    if let Some(pts) = el.points.as_mut() {
                        let too_close = pts
                            .last()
                            .is_some_and(|p| (p[0] - rel[0]).hypot(p[1] - rel[1]) < 0.5);
                        if !too_close {
                            pts.push(rel);
                            if let Some(pressures) = el.pressures.as_mut() {
                                pressures.push(0.5);
                            }
                            let mut min_x = 0.0f64;
                            let mut min_y = 0.0f64;
                            let mut max_x = 0.0f64;
                            let mut max_y = 0.0f64;
                            for p in pts.iter() {
                                min_x = min_x.min(p[0]);
                                min_y = min_y.min(p[1]);
                                max_x = max_x.max(p[0]);
                                max_y = max_y.max(p[1]);
                            }
                            el.width = (max_x - min_x).max(1.0);
                            el.height = (max_y - min_y).max(1.0);
                            el.bump_version(nonce, now);
                            self.scene.bump_static_revision();
                        }
                    }
                }
            }
            Interaction::DraggingLinearPoint { index, point_idx } => {
                let idx = *index;
                let pidx = *point_idx;
                let mut nonce = self.scene.next_nonce();
                let mut pts_len = 0usize;
                if let Some(el) = self.scene.elements.get_mut(idx) {
                    let center = element_center_point(el);
                    let unrotated = point_rotate_rads(scene_pt, center, -el.angle);
                    let mut rel = [unrotated[0] - el.x, unrotated[1] - el.y];
                    if shift {
                        if let Some(pts) = el.points.as_deref() {
                            if let Some(&prev) = pidx
                                .checked_sub(1)
                                .and_then(|i| pts.get(i))
                                .or_else(|| pts.get(pidx + 1))
                            {
                                rel = snap_angle_point(prev, rel);
                            }
                        }
                    }
                    if let Some(pts) = el.points.as_mut() {
                        pts_len = pts.len();
                        if let Some(slot) = pts.get_mut(pidx) {
                            *slot = rel;
                        }
                    }
                    normalize_linear_anchor(el);
                    el.bump_version(nonce, now);
                }
                self.suggested_binding_target_ids.clear();
                if self.scene.elements.get(idx).is_some_and(Element::is_arrow)
                    && (pidx == 0 || pidx + 1 == pts_len)
                {
                    let is_start = pidx == 0;
                    let arrow_id = self.scene.elements[idx].id.clone();
                    let zoom = self.scene.camera.zoom;
                    let mut gen = || {
                        nonce = nonce.wrapping_mul(48271).max(1);
                        nonce & 0x7FFF_FFFF
                    };
                    let target = if !ctrl {
                        find_bindable_target(&self.scene.elements, scene_pt, zoom, Some(&arrow_id))
                            .map(|ti| self.scene.elements[ti].id.clone())
                    } else {
                        None
                    };
                    if let Some(tid) = target {
                        bind_arrow_endpoint(
                            &mut self.scene.elements,
                            idx,
                            is_start,
                            &tid,
                            "orbit",
                            Some(scene_pt),
                            zoom,
                            &mut gen,
                            now,
                        );
                        self.suggested_binding_target_ids.push(tid);
                    } else {
                        unbind_arrow_endpoint(&mut self.scene.elements, idx, is_start, &mut gen, now);
                    }
                    if self.scene.elements[idx].is_elbow_arrow() {
                        let snapshot = self.scene.elements.clone();
                        update_elbow_arrow_route(
                            &mut self.scene.elements[idx],
                            &snapshot,
                            true,
                            zoom,
                        );
                    }
                    let aid = self.scene.elements[idx].id.clone();
                    update_bound_text_for_container(&mut self.scene.elements, &aid, &mut gen, now);
                }
                self.scene.bump_static_revision();
            }
        }
    }

    pub fn pointer_up(&mut self) {
        if let Interaction::CreatingLinear {
            index,
            origin,
            multi_point: false,
            has_dragged: false,
        } = self.interaction
        {
            let is_elbow = self
                .scene
                .elements
                .get(index)
                .is_some_and(Element::is_elbow_arrow);
            if !is_elbow {
                self.interaction = Interaction::CreatingLinear {
                    index,
                    origin,
                    multi_point: true,
                    has_dragged: false,
                };
                return;
            }
        }
        if matches!(
            self.interaction,
            Interaction::CreatingLinear {
                multi_point: true,
                ..
            }
        ) {
            return;
        }

        let prev = std::mem::replace(&mut self.interaction, Interaction::None);
        self.suggested_binding_target_ids.clear();
        self.snap_lines.clear();
        match prev {
            Interaction::Creating { index, .. } => {
                if let Some(el) = self.scene.elements.get(index) {
                    if el.width < 2.0 && el.height < 2.0 {
                        let id = el.id.clone();
                        self.scene.elements.remove(index);
                        self.scene.selected_element_ids.remove(&id);
                        self.scene.bump_static_revision();
                    }
                }
                if !self.tool_locked {
                    self.active_tool = Tool::Selection;
                }
            }
            Interaction::CreatingLinear { index, .. } => {
                let mut remove = false;
                let now = now_ms();
                let mut nonce = self.scene.next_nonce();
                let mut gen = || {
                    nonce = nonce.wrapping_mul(48271).max(1);
                    nonce & 0x7FFF_FFFF
                };
                if let Some(el) = self.scene.elements.get_mut(index) {
                    normalize_linear_anchor(el);
                    let len: f64 = el
                        .points
                        .as_deref()
                        .map(|pts| {
                            pts.windows(2)
                                .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
                                .sum()
                        })
                        .unwrap_or(0.0);
                    if len < 2.0 {
                        remove = true;
                    }
                }
                if remove {
                    let id = self.scene.elements[index].id.clone();
                    self.scene.elements.remove(index);
                    self.scene.selected_element_ids.remove(&id);
                    fix_bindings_after_deletion(&mut self.scene.elements, &[id], &mut gen, now);
                } else if let Some(el) = self.scene.elements.get(index) {
                    if el.is_elbow_arrow() {
                        let snapshot = self.scene.elements.clone();
                        update_elbow_arrow_route(
                            &mut self.scene.elements[index],
                            &snapshot,
                            false,
                            self.scene.camera.zoom,
                        );
                    }
                }
                self.scene.bump_static_revision();
                if !self.tool_locked {
                    self.active_tool = Tool::Selection;
                }
            }
            Interaction::DraggingLinearPoint { index, .. } => {
                if let Some(el) = self.scene.elements.get(index) {
                    let aid = el.id.clone();
                    let is_elbow = el.is_elbow_arrow();
                    if is_elbow {
                        let snapshot = self.scene.elements.clone();
                        update_elbow_arrow_route(
                            &mut self.scene.elements[index],
                            &snapshot,
                            false,
                            self.scene.camera.zoom,
                        );
                    }
                    let mut nonce = self.scene.next_nonce();
                    let now = now_ms();
                    let mut gen = || {
                        nonce = nonce.wrapping_mul(48271).max(1);
                        nonce & 0x7FFF_FFFF
                    };
                    update_bound_text_for_container(&mut self.scene.elements, &aid, &mut gen, now);
                    self.scene.bump_static_revision();
                }
            }
            Interaction::CreatingFreedraw { index, .. } => {
                let nonce = self.scene.next_nonce();
                let now = now_ms();
                if let Some(el) = self.scene.elements.get_mut(index) {
                    normalize_freedraw_element(el);
                    el.bump_version(nonce, now);
                }
                self.scene.bump_static_revision();
                if !self.tool_locked {
                    self.active_tool = Tool::Selection;
                }
            }
            _ => {}
        }
        self.flush_pending_history();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_select_move_resize_rotate_group_and_create() {
        let mut ctrl = EditorController::new();
        let json = include_str!("../../excalidraw-core/tests/sample_scene.excalidraw");
        ctrl.load_scene_str(json, 1280.0, 800.0).unwrap();
        assert_eq!(ctrl.scene.elements.len(), 4);

        // Click on element 0 (in group "grp-1" with element 1) -> selects both!
        let el0_center = [
            ctrl.scene.elements[0].x + ctrl.scene.elements[0].width / 2.0,
            ctrl.scene.elements[0].y + ctrl.scene.elements[0].height / 2.0,
        ];
        let s_el0 = ctrl.scene.camera.scene_to_screen(el0_center[0], el0_center[1]);
        ctrl.pointer_down(s_el0, false, false, false);
        assert_eq!(ctrl.scene.selected_element_ids.len(), 2);
        assert!(ctrl.scene.selected_group_ids.contains("grp-1"));

        // Move group by +40, +30 screen px
        let orig_x = ctrl.scene.elements[0].x;
        let orig_y = ctrl.scene.elements[0].y;
        ctrl.pointer_moved((s_el0.0 + 40.0, s_el0.1 + 30.0), false, false);
        ctrl.pointer_up();
        assert!((ctrl.scene.elements[0].x - orig_x - 40.0 / ctrl.scene.camera.zoom).abs() < 1e-6);
        assert!((ctrl.scene.elements[0].y - orig_y - 30.0 / ctrl.scene.camera.zoom).abs() < 1e-6);

        // Double click dives into group -> selects single element
        let s_el0_new = ctrl.scene.camera.scene_to_screen(
            ctrl.scene.elements[0].x + ctrl.scene.elements[0].width / 2.0,
            ctrl.scene.elements[0].y + ctrl.scene.elements[0].height / 2.0,
        );
        ctrl.pointer_double_click(s_el0_new);
        assert_eq!(ctrl.scene.selected_element_ids.len(), 1);
        assert!(ctrl.scene.editing_group_id.is_some());

        // Resize single element via SE handle
        let handles = get_transform_handles(&ctrl.scene.elements[0], ctrl.scene.camera.zoom);
        let se = handles.se.unwrap();
        let se_screen = ctrl
            .scene
            .camera
            .scene_to_screen(se[0] + se[2] / 2.0, se[1] + se[3] / 2.0);
        let w_before = ctrl.scene.elements[0].width;
        ctrl.pointer_down(se_screen, false, false, false);
        ctrl.pointer_moved((se_screen.0 + 30.0, se_screen.1 + 20.0), false, false);
        ctrl.pointer_up();
        assert!(ctrl.scene.elements[0].width > w_before);

        // Rotate single element via rotation handle
        let handles = get_transform_handles(&ctrl.scene.elements[0], ctrl.scene.camera.zoom);
        let rot = handles.rotation.unwrap();
        let rot_screen = ctrl
            .scene
            .camera
            .scene_to_screen(rot[0] + rot[2] / 2.0, rot[1] + rot[3] / 2.0);
        ctrl.pointer_down(rot_screen, false, false, false);
        ctrl.pointer_moved((rot_screen.0 + 50.0, rot_screen.1 + 40.0), false, false);
        ctrl.pointer_up();
        assert!(ctrl.scene.elements[0].angle > 0.0);

        // Create new rectangle
        ctrl.active_tool = Tool::Rectangle;
        ctrl.pointer_down((100.0, 100.0), false, false, false);
        ctrl.pointer_moved((220.0, 180.0), false, false);
        ctrl.pointer_up();
        assert_eq!(ctrl.scene.elements.len(), 5);
        assert_eq!(ctrl.active_tool, Tool::Selection);
    }

    #[test]
    fn phase2_create_arrow_line_freedraw_text_and_image() {
        let mut ctrl = EditorController::new();
        // 1. Drag-create an arrow
        ctrl.active_tool = Tool::Arrow;
        ctrl.pointer_down((50.0, 50.0), false, false, false);
        ctrl.pointer_moved((180.0, 90.0), false, false);
        ctrl.pointer_up();
        assert_eq!(ctrl.scene.elements.len(), 1);
        assert_eq!(ctrl.scene.elements[0].kind, "arrow");
        assert_eq!(ctrl.scene.elements[0].end_arrowhead.as_deref(), Some("arrow"));

        // 2. Multi-point line creation
        ctrl.active_tool = Tool::Line;
        ctrl.pointer_down((100.0, 100.0), false, false, false);
        ctrl.pointer_up(); // transitions to multi-point
        ctrl.pointer_moved((160.0, 120.0), false, false);
        ctrl.pointer_down((160.0, 120.0), false, false, false);
        ctrl.pointer_up();
        ctrl.pointer_moved((220.0, 80.0), false, false);
        ctrl.finish_linear_creation();
        assert_eq!(ctrl.scene.elements.len(), 2);
        assert_eq!(ctrl.scene.elements[1].kind, "line");
        assert!(ctrl.scene.elements[1].points.as_ref().unwrap().len() >= 3);

        // 3. Freedraw stroke
        ctrl.active_tool = Tool::Freedraw;
        ctrl.pointer_down((30.0, 200.0), false, false, false);
        ctrl.pointer_moved((50.0, 220.0), false, false);
        ctrl.pointer_moved((80.0, 210.0), false, false);
        ctrl.pointer_up();
        assert_eq!(ctrl.scene.elements.len(), 3);
        assert_eq!(ctrl.scene.elements[2].kind, "freedraw");
        assert!(ctrl.scene.elements[2].width > 10.0);

        // 4. Text creation & editing
        ctrl.active_tool = Tool::Text;
        ctrl.pointer_down((60.0, 260.0), false, false, false);
        ctrl.pointer_up();
        assert!(ctrl.editing_text.is_some());
        ctrl.update_text_edit("Hello Phase 2".to_string());
        ctrl.commit_text_edit();
        assert_eq!(ctrl.scene.elements.len(), 4);
        assert_eq!(ctrl.scene.elements[3].kind, "text");
        assert_eq!(
            ctrl.scene.elements[3].text.as_deref(),
            Some("Hello Phase 2")
        );
        assert!(ctrl.scene.elements[3].width > 40.0);

        // 5. Image insertion
        let sample2 = include_str!("../../excalidraw-core/tests/sample_phase2.excalidraw");
        let parsed = excalidraw_core::parse_scene(sample2).unwrap();
        let png =
            excalidraw_render::decode_data_url_bytes(&parsed.files["imgfile1"].data_url).unwrap();
        ctrl.insert_image_bytes("image/png", &png, 1280.0, 800.0)
            .unwrap();
        assert_eq!(ctrl.scene.elements.len(), 5);
        assert_eq!(ctrl.scene.elements[4].kind, "image");
        assert_eq!(ctrl.scene.files.len(), 1);
    }

    #[test]
    fn phase4_arrow_binding_follow_elbow_and_labels() {
        let mut ctrl = EditorController::new();
        ctrl.scene.camera.zoom = 1.0;

        // Create two rectangles: A at (50, 100, 120x80), B at (360, 240, 120x80)
        ctrl.active_tool = Tool::Rectangle;
        ctrl.pointer_down((50.0, 100.0), false, false, false);
        ctrl.pointer_moved((170.0, 180.0), false, false);
        ctrl.pointer_up();

        ctrl.active_tool = Tool::Rectangle;
        ctrl.pointer_down((360.0, 240.0), false, false, false);
        ctrl.pointer_moved((480.0, 320.0), false, false);
        ctrl.pointer_up();
        assert_eq!(ctrl.scene.elements.len(), 2);
        let id_a = ctrl.scene.elements[0].id.clone();
        let id_b = ctrl.scene.elements[1].id.clone();

        // 1. Draw an elbow arrow from right edge of A to top edge of B
        ctrl.default_arrow_elbowed = true;
        ctrl.active_tool = Tool::Arrow;
        ctrl.pointer_down((170.0, 140.0), false, false, false);
        assert!(
            ctrl.suggested_binding_target_ids.contains(&id_a),
            "start should detect rect A bind target"
        );
        ctrl.pointer_moved((420.0, 240.0), false, false);
        assert!(
            ctrl.suggested_binding_target_ids.contains(&id_b),
            "end should detect rect B bind target"
        );
        ctrl.pointer_up();
        assert!(ctrl.suggested_binding_target_ids.is_empty());

        let arrow_idx = 2;
        assert!(ctrl.scene.elements[arrow_idx].is_elbow_arrow());
        assert_eq!(
            ctrl.scene.elements[arrow_idx]
                .start_binding
                .as_ref()
                .map(|b| b.element_id.as_str()),
            Some(id_a.as_str())
        );
        assert_eq!(
            ctrl.scene.elements[arrow_idx]
                .end_binding
                .as_ref()
                .map(|b| b.element_id.as_str()),
            Some(id_b.as_str())
        );
        assert!(
            ctrl.scene.elements[arrow_idx]
                .points
                .as_ref()
                .unwrap()
                .len()
                >= 3,
            "elbow arrow should route >=3 orthogonal points"
        );

        // 2. Add label to elbow arrow by double clicking the arrow (first find midpoint on first segment)
        let arr = &ctrl.scene.elements[arrow_idx];
        let p0 = arr.points.as_ref().unwrap()[0];
        let p1 = arr.points.as_ref().unwrap()[1];
        let mid_arrow = (
            (arr.x + (p0[0] + p1[0]) / 2.0) as f32,
            (arr.y + (p0[1] + p1[1]) / 2.0) as f32,
        );
        ctrl.pointer_double_click(mid_arrow);
        assert!(ctrl.editing_text.is_some(), "double clicking arrow opens label edit");
        ctrl.update_text_edit("Flow".to_string());
        ctrl.commit_text_edit();
        assert_eq!(ctrl.scene.elements.len(), 4);
        assert_eq!(
            ctrl.scene.elements[3].container_id.as_deref(),
            Some(ctrl.scene.elements[arrow_idx].id.as_str())
        );
        let label_x_before = ctrl.scene.elements[3].x;

        // 3. Double click Rect A -> creates container-bound text
        ctrl.pointer_double_click((110.0, 140.0));
        assert!(ctrl.editing_text.is_some(), "double clicking rect opens bound text");
        ctrl.update_text_edit("Source Box".to_string());
        ctrl.commit_text_edit();
        assert_eq!(ctrl.scene.elements.len(), 5);
        assert_eq!(ctrl.scene.elements[1].container_id.as_deref(), Some(id_a.as_str()));

        // Find current indices cleanly
        let b_idx = ctrl.scene.elements.iter().position(|e| e.id == id_b).unwrap();
        let arr_x_before = ctrl
            .scene
            .elements
            .iter()
            .find(|e| e.kind == "arrow")
            .unwrap()
            .x;
        let arr_id = ctrl
            .scene
            .elements
            .iter()
            .find(|e| e.kind == "arrow")
            .unwrap()
            .id
            .clone();

        // 4. Move Rect B (drag its left border) -> bound arrow and arrow label update automatically!
        ctrl.pointer_down((360.0, 280.0), false, false, false);
        ctrl.pointer_moved((460.0, 340.0), false, false);
        ctrl.pointer_up();
        assert!((ctrl.scene.elements[b_idx].x - 460.0).abs() < 1e-6);

        let arr_after = ctrl.scene.elements.iter().find(|e| e.id == arr_id).unwrap();
        let last_pt = arr_after.points.as_ref().unwrap().last().unwrap();
        assert!(
            arr_after.x + last_pt[0] > 460.0,
            "arrow end should follow moved Rect B: {} + {}",
            arr_after.x,
            last_pt[0]
        );
        let _ = arr_x_before;
        let arrow_label = ctrl
            .scene
            .elements
            .iter()
            .find(|e| e.container_id.as_deref() == Some(&arr_id))
            .unwrap();
        assert!(
            arrow_label.x > label_x_before,
            "arrow label should track re-routed arrow: before={label_x_before}, after={}",
            arrow_label.x
        );

        // 5. Delete Rect B -> arrow.end_binding cleared AND Rect B selected cleanup works!
        ctrl.scene.clear_selection();
        ctrl.scene.selected_element_ids.insert(id_b);
        assert!(ctrl.scene.delete_selected(now_ms()));
        let arr_after_del = ctrl.scene.elements.iter().find(|e| e.id == arr_id).unwrap();
        assert!(
            arr_after_del.end_binding.is_none(),
            "deleting Rect B should clear arrow end_binding"
        );
        assert!(
            arr_after_del.start_binding.is_some(),
            "arrow start_binding to Rect A must remain"
        );

        // 6. Delete Rect A -> Rect A AND its bound text child are both deleted, and arrow start_binding cleared
        ctrl.scene.clear_selection();
        ctrl.scene.selected_element_ids.insert(id_a.clone());
        assert!(ctrl.scene.delete_selected(now_ms()));
        assert!(ctrl
            .scene
            .elements
            .iter()
            .filter(|e| e.container_id.as_deref() == Some(&id_a))
            .all(|e| e.is_deleted));
        let arr_after_del_a = ctrl.scene.elements.iter().find(|e| e.id == arr_id).unwrap();
        assert!(arr_after_del_a.start_binding.is_none());
    }

    #[test]
    fn phase5_grid_and_object_snapping() {
        let mut ctrl = EditorController::new();
        ctrl.scene.camera.zoom = 1.0;

        // 1. Grid mode snapping (grid_size = 20)
        ctrl.scene.grid_mode_enabled = true;
        ctrl.scene.grid_size = 20;
        ctrl.active_tool = Tool::Rectangle;
        ctrl.pointer_down((103.0, 97.0), false, false, false);
        ctrl.pointer_moved((224.0, 178.0), false, false);
        ctrl.pointer_up();
        assert_eq!(ctrl.scene.elements.len(), 1);
        assert_eq!(ctrl.scene.elements[0].x, 100.0);
        assert_eq!(ctrl.scene.elements[0].y, 100.0);
        assert_eq!(ctrl.scene.elements[0].width, 120.0);
        assert_eq!(ctrl.scene.elements[0].height, 80.0);

        // Grid drag snapping + Ctrl override bypasses grid snap
        ctrl.pointer_down((100.0, 140.0), false, false, false);
        ctrl.pointer_moved((146.0, 159.0), false, false);
        ctrl.pointer_up();
        assert_eq!(ctrl.scene.elements[0].x, 140.0);
        assert_eq!(ctrl.scene.elements[0].y, 120.0);

        // 2. Object snap mode + live alignment guides
        ctrl.scene.grid_mode_enabled = false;
        ctrl.scene.objects_snap_mode_enabled = true;
        ctrl.active_tool = Tool::Rectangle;
        ctrl.pointer_down((143.0, 260.0), false, false, false); // snaps origin x=140
        ctrl.pointer_moved((262.0, 340.0), false, false); // snaps right x=260 (140 + 120)
        assert!(!ctrl.snap_lines.is_empty(), "creation should emit alignment snap_lines");
        ctrl.pointer_up();
        assert!(ctrl.snap_lines.is_empty());
        assert_eq!(ctrl.scene.elements.len(), 2);
        assert_eq!(ctrl.scene.elements[1].x, 140.0);
        assert_eq!(ctrl.scene.elements[1].width, 120.0);

        // Hover pointer snap lines before placing another box
        ctrl.active_tool = Tool::Rectangle;
        ctrl.pointer_moved((143.0, 420.0), false, false);
        assert!(
            !ctrl.snap_lines.is_empty(),
            "hovering near existing x=140 corner should show pointer guide"
        );
        ctrl.active_tool = Tool::Selection;
        ctrl.pointer_moved((143.0, 420.0), false, false);
        assert!(ctrl.snap_lines.is_empty());

        // Drag second rect horizontally near x=140 while keeping gap/alignment
        ctrl.pointer_down((140.0, 300.0), false, false, false);
        ctrl.pointer_moved((144.0, 300.0), false, false);
        assert!(!ctrl.snap_lines.is_empty(), "dragging near x=140 should show alignment guides");
        assert_eq!(ctrl.scene.elements[1].x, 140.0);
        ctrl.pointer_up();
        assert!(ctrl.snap_lines.is_empty());
    }

    #[test]
    fn phase6_undo_redo_copy_paste_duplicate_nudge_and_delete() {
        let mut ctrl = EditorController::new();
        ctrl.scene.camera.zoom = 1.0;

        // 1. Create box + label -> 2 history entries (create rect, edit bound text)
        ctrl.active_tool = Tool::Rectangle;
        ctrl.pointer_down((50.0, 50.0), false, false, false);
        ctrl.pointer_moved((170.0, 130.0), false, false);
        ctrl.pointer_up();
        assert_eq!(ctrl.scene.elements.len(), 1);
        assert_eq!(ctrl.history.undo_len(), 1);

        let box_id = ctrl.scene.elements[0].id.clone();
        assert!(ctrl.open_bound_text_editor_for_container(&box_id));
        ctrl.update_text_edit("Node".to_string());
        ctrl.commit_text_edit();
        assert_eq!(ctrl.scene.elements.len(), 2);
        assert_eq!(ctrl.history.undo_len(), 2);

        // 2. Nudge by 10px with Shift -> moves container AND bound text
        ctrl.scene.clear_selection();
        ctrl.scene.selected_element_ids.insert(box_id.clone());
        assert!(ctrl.nudge_selected(1.0, 0.0, true));
        assert_eq!(ctrl.scene.elements[0].x, 60.0);
        assert_eq!(ctrl.history.undo_len(), 3);

        // Undo nudge & redo nudge
        assert!(ctrl.undo());
        assert_eq!(ctrl.scene.elements[0].x, 50.0);
        assert!(ctrl.history.can_redo());
        assert!(ctrl.redo());
        assert_eq!(ctrl.scene.elements[0].x, 60.0);

        // 3. Duplicate selected box -> duplicates box + bound text with remapped container_id
        assert!(ctrl.duplicate_selected(20.0, 30.0));
        assert_eq!(ctrl.scene.non_deleted_elements().count(), 4);
        let dup_box_id = ctrl
            .scene
            .selected_element_ids
            .iter()
            .next()
            .unwrap()
            .clone();
        assert_ne!(dup_box_id, box_id);
        let dup_text = ctrl
            .scene
            .elements
            .iter()
            .find(|e| e.is_text() && e.container_id.as_deref() == Some(dup_box_id.as_str()))
            .expect("duplicated container must keep bound text");
        assert_eq!(dup_text.text.as_deref(), Some("Node"));

        // 4. Copy + Cut + Paste
        let clip = ctrl.copy_selected().unwrap();
        assert!(clip.contains("excalidraw/clipboard"));
        assert!(ctrl.cut_selected().is_some());
        assert_eq!(ctrl.scene.non_deleted_elements().count(), 2);
        assert!(ctrl.paste_text(&clip, Some([300.0, 200.0])));
        assert_eq!(ctrl.scene.non_deleted_elements().count(), 4);

        // Plain-text paste fallback
        assert!(ctrl.paste_text("Hello Clipboard", Some([400.0, 300.0])));
        assert_eq!(ctrl.scene.non_deleted_elements().count(), 5);

        // Undo back removes plain text, then paste, then cut!
        assert!(ctrl.undo());
        assert_eq!(ctrl.scene.non_deleted_elements().count(), 4);
        assert!(ctrl.undo());
        assert_eq!(ctrl.scene.non_deleted_elements().count(), 2);
        assert!(ctrl.undo()); // undoes cut (restores duplicated box + text)
        assert_eq!(ctrl.scene.non_deleted_elements().count(), 4);
    }
}
