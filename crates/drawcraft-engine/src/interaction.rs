use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

use drawcraft_core::binding::{
    bind_arrow_endpoint, find_bindable_target, fix_bindings_after_deletion, unbind_arrow_endpoint,
    update_bound_elements,
};
use drawcraft_core::bounds::{
    element_center_point, get_common_bounds, get_element_absolute_coords, get_transform_handles,
    get_transform_handles_from_coords, hit_test_transform_handles, Bounds,
    TransformHandleDirection, TransformHandleType,
};
use drawcraft_core::duplicate::{
    build_clipboard_json, duplicate_elements, parse_clipboard_json, translate_elements,
};
use drawcraft_core::elbow::update_elbow_arrow_route;
use drawcraft_core::eraser::EraserState;
use drawcraft_core::frame::{
    add_elements_to_frame, element_overlaps_with_frame, find_frame_at_point,
    get_elements_in_new_frame_ids, get_frame_child_ids, get_frame_like_title,
    get_frame_name_bounds, remove_elements_from_frame, replace_all_elements_in_frame,
    FRAME_STROKE_COLOR,
};
use drawcraft_core::groups::{get_elements_in_group, get_selected_group_for_element};
use drawcraft_core::history::{History, HistoryEntry};
use drawcraft_core::library::{
    instantiate_library_item, merge_library_items, parse_library, serialize_library, LibraryItem,
};
use drawcraft_core::shape::{
    linear_element_segments, linear_segment_midpoint, nearest_point_on_linear_segments,
    LinearSegment,
};
use drawcraft_core::snapping::{
    get_grid_point, get_snap_lines_at_pointer, is_snapping_enabled, snap_dragged_elements,
    snap_new_element, snap_resizing_elements, SnapLine,
};
use drawcraft_core::text::{
    get_bound_text_element, get_bound_text_element_id, is_valid_text_container,
    update_bound_text_for_container,
};
use drawcraft_core::trail::{LaserPointerConfig, LaserPointerTrail, TrailPoint};
use drawcraft_core::transform::{
    get_perfect_element_size, resize_multiple_elements_from_pointer,
    resize_single_element_from_pointer, rotate_multiple_elements, rotate_single_element,
    OriginalElements,
};
use drawcraft_core::zindex::ZOrderAction;
use drawcraft_core::{
    get_line_height, measure_text, BinaryFileData, BoundElement, Element, FillStyle, Roundness,
    RoundnessType, Scene, StrokeStyle, COLOR_CHARCOAL_BLACK, DEFAULT_ADAPTIVE_RADIUS,
    DEFAULT_FONT_FAMILY, DEFAULT_FONT_SIZE, DEFAULT_TRANSFORM_HANDLE_SPACING, ERASER_SIZE,
    LASER_SIZE,
};
use drawcraft_math::{is_point_within_bounds, point_rotate_rads, Point};
use drawcraft_render::{decode_raster_bytes, encode_data_url};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Selection,
    Hand,
    Rectangle,
    Triangle,
    Diamond,
    Ellipse,
    Arrow,
    Line,
    Freedraw,
    Text,
    Frame,
    Eraser,
    Laser,
}

#[derive(Clone, Debug)]
pub struct EditingTextState {
    pub element_id: String,
    pub buffer: String,
    pub before_snapshot: HistoryEntry,
}

#[derive(Clone, Debug)]
pub struct EditingFrameState {
    pub frame_id: String,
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
        frame_moving: bool,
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
        raw_points: Vec<Point>,
    },
    DraggingLinearPoint {
        index: usize,
        point_idx: usize,
    },
    Erasing {
        origin_screen: (f32, f32),
        has_dragged: bool,
        last_scene: Point,
    },
    Laser,
}

#[derive(Clone, Copy, Debug)]
enum LinearHandleHit {
    Point(usize),
    InsertMidpoint { insert_at: usize, mid: Point },
}

pub fn random_id() -> String {
    let mut bytes = [0u8; 16];
    let _ = getrandom::getrandom(&mut bytes);
    let mut out = String::with_capacity(21);
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-";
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

fn bow_linear_points_if_collinear(el: &mut Element, factor: f64) {
    let Some(pts) = el.points.as_mut() else {
        return;
    };
    if pts.len() < 2 {
        return;
    }
    let p0 = pts[0];
    let Some(&p1) = pts.last() else {
        return;
    };
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let len = dx.hypot(dy);
    if len <= 4.0 {
        return;
    }
    let is_collinear = if pts.len() == 2 {
        true
    } else {
        pts.iter().all(|p| {
            let perp = ((p[0] - p0[0]) * dy - (p[1] - p0[1]) * dx).abs() / len;
            perp < 1.0
        })
    };
    if is_collinear {
        let nx = -dy / len;
        let ny = dx / len;
        let bow = (len * factor).clamp(12.0, 40.0);
        let mid = [
            (p0[0] + p1[0]) * 0.5 + nx * bow,
            (p0[1] + p1[1]) * 0.5 + ny * bow,
        ];
        if pts.len() == 2 {
            *pts = vec![p0, mid, p1];
        } else {
            let mid_idx = pts.len() / 2;
            pts[mid_idx] = mid;
        }
        normalize_linear_anchor(el);
    }
}

/// Simplifies and smooths raw pointer samples for the pencil tool while
/// respecting the element's Sloppiness (`roughness`) setting.
fn smooth_freedraw_points(raw: &[Point], roughness: i64) -> Vec<Point> {
    if raw.len() <= 2 {
        return raw.to_vec();
    }
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in raw {
        min_x = min_x.min(p[0]);
        min_y = min_y.min(p[1]);
        max_x = max_x.max(p[0]);
        max_y = max_y.max(p[1]);
    }
    let diag = (max_x - min_x).hypot(max_y - min_y);
    let mut pre = raw.to_vec();
    let ma_passes = match roughness {
        0 => 2,
        1 => 1,
        _ => 0,
    };
    for _ in 0..ma_passes {
        let mut next = pre.clone();
        for i in 1..pre.len() - 1 {
            next[i][0] = 0.25 * pre[i - 1][0] + 0.5 * pre[i][0] + 0.25 * pre[i + 1][0];
            next[i][1] = 0.25 * pre[i - 1][1] + 0.5 * pre[i][1] + 0.25 * pre[i + 1][1];
        }
        pre = next;
    }

    let base_eps: f64 = match roughness {
        0 => 2.6,
        1 => 1.6,
        _ => 0.8,
    };
    let eps = base_eps.min((diag * 0.04).max(0.25));
    let mut pts = drawcraft_rough::simplify(&pre, eps);
    let passes = match roughness {
        0 => 3,
        1 => 2,
        _ => 1,
    };
    for _ in 0..passes {
        if pts.len() < 3 || pts.len() > 2_000 {
            break;
        }
        let mut out = Vec::with_capacity(pts.len() * 2);
        out.push(pts[0]);
        for i in 0..pts.len() - 1 {
            let a = pts[i];
            let b = pts[i + 1];
            if i > 0 {
                out.push([0.75 * a[0] + 0.25 * b[0], 0.75 * a[1] + 0.25 * b[1]]);
            }
            if i + 1 < pts.len() - 1 {
                out.push([0.25 * a[0] + 0.75 * b[0], 0.25 * a[1] + 0.75 * b[1]]);
            }
        }
        if let Some(&last) = pts.last() {
            out.push(last);
        }
        pts = out;
    }
    pts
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
    pub default_linear_curved: bool,
    pub default_start_arrowhead: Option<String>,
    pub default_end_arrowhead: Option<String>,
    pub current_stroke_color: String,
    pub current_background_color: String,
    pub current_fill_style: FillStyle,
    pub current_stroke_width: f64,
    pub current_stroke_style: StrokeStyle,
    pub current_roughness: i64,
    pub current_opacity: i64,
    pub current_roundness_sharp: bool,
    pub current_font_family: i64,
    pub current_font_size: f64,
    pub current_text_align: String,
    pub interaction: Interaction,
    pub editing_text: Option<EditingTextState>,
    pub editing_frame: Option<EditingFrameState>,
    pub editing_linear_id: Option<String>,
    pub suggested_binding_target_ids: Vec<String>,
    pub snap_lines: Vec<SnapLine>,
    pub frame_to_highlight_id: Option<String>,
    pub eraser_state: EraserState,
    pub active_eraser_trail: Option<LaserPointerTrail>,
    pub past_eraser_trails: Vec<LaserPointerTrail>,
    pub active_laser_trail: Option<LaserPointerTrail>,
    pub past_laser_trails: Vec<LaserPointerTrail>,
    pub library_items: Vec<LibraryItem>,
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
            default_linear_curved: false,
            default_start_arrowhead: None,
            default_end_arrowhead: Some("arrow".to_string()),
            current_stroke_color: COLOR_CHARCOAL_BLACK.to_string(),
            current_background_color: "transparent".to_string(),
            current_fill_style: FillStyle::Solid,
            current_stroke_width: 2.0,
            current_stroke_style: StrokeStyle::Solid,
            current_roughness: 1,
            current_opacity: 100,
            current_roundness_sharp: false,
            current_font_family: DEFAULT_FONT_FAMILY,
            current_font_size: DEFAULT_FONT_SIZE,
            current_text_align: "left".to_string(),
            interaction: Interaction::None,
            editing_text: None,
            editing_frame: None,
            editing_linear_id: None,
            suggested_binding_target_ids: Vec::new(),
            snap_lines: Vec::new(),
            frame_to_highlight_id: None,
            eraser_state: EraserState::default(),
            active_eraser_trail: None,
            past_eraser_trails: Vec::new(),
            active_laser_trail: None,
            past_laser_trails: Vec::new(),
            library_items: Vec::new(),
            history: History::default(),
            pending_gesture_before: None,
            clipboard_text: None,
            status_message: None,
        }
    }

    pub fn load_scene_str(
        &mut self,
        json: &str,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Result<(), String> {
        let loaded = drawcraft_core::parse_scene(json).map_err(|e| e.to_string())?;
        self.scene.elements = loaded.elements;
        self.scene.view_background_color = loaded.view_background_color;
        self.scene.dark_mode = loaded.dark_mode;
        self.scene.grid_mode_enabled = loaded.grid_mode_enabled;
        self.scene.grid_size = loaded.grid_size;
        self.scene.grid_step = loaded.grid_step;
        self.scene.files = loaded.files;
        self.editing_text = None;
        self.editing_frame = None;
        self.editing_linear_id = None;
        self.suggested_binding_target_ids.clear();
        self.snap_lines.clear();
        self.frame_to_highlight_id = None;
        self.eraser_state.clear();
        self.active_eraser_trail = None;
        self.past_eraser_trails.clear();
        self.active_laser_trail = None;
        self.past_laser_trails.clear();
        self.history.clear();
        self.pending_gesture_before = None;
        self.interaction = Interaction::None;
        self.scene.clear_selection();
        if let Some(bounds) = self.scene.content_bounds() {
            self.scene
                .camera
                .zoom_to_rect(bounds, viewport_w, viewport_h);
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
            if el.is_linear() {
                return None;
            }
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
        let thresh = 14.0 / self.scene.camera.zoom.max(0.1);
        for (pi, p) in pts.iter().enumerate() {
            let gp = point_rotate_rads([el.x + p[0], el.y + p[1]], center, el.angle);
            if (scene_pt[0] - gp[0]).hypot(scene_pt[1] - gp[1]) <= thresh {
                return Some((idx, pi));
            }
        }
        None
    }

    /// Hits any existing control point handle on a single selected line/arrow, or
    /// any segment midpoint insert handle (on non-elbow lines and arrows).
    fn hit_selected_linear_handle(&self, scene_pt: Point) -> Option<(usize, LinearHandleHit)> {
        if self.scene.selected_element_ids.len() != 1 {
            return None;
        }
        let sel_id = self.scene.selected_element_ids.iter().next()?;
        let (idx, el) = self
            .scene
            .elements
            .iter()
            .enumerate()
            .find(|(_, e)| !e.is_deleted && &e.id == sel_id && e.is_linear() && !e.locked)?;
        let pts = el.points.as_deref()?;
        if pts.is_empty() {
            return None;
        }
        let center = element_center_point(el);
        let zoom = self.scene.camera.zoom.max(0.1);
        let thresh = 14.0 / zoom;
        let mut best: Option<(f64, LinearHandleHit)> = None;
        let mut consider = |local_pt: Point, hit: LinearHandleHit| {
            let gp = point_rotate_rads([el.x + local_pt[0], el.y + local_pt[1]], center, el.angle);
            let d = (scene_pt[0] - gp[0]).hypot(scene_pt[1] - gp[1]);
            if d <= thresh && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                best = Some((d, hit));
            }
        };

        // Check all existing points first (so existing handles beat midpoints).
        for (pi, &pt) in pts.iter().enumerate() {
            consider(pt, LinearHandleHit::Point(pi));
        }

        if !el.is_elbow_arrow() && pts.len() >= 2 {
            for (i, seg) in linear_element_segments(el).into_iter().enumerate() {
                let (p1, p2) = match seg {
                    LinearSegment::Line { p1, p2 } | LinearSegment::Cubic { p1, p2, .. } => {
                        (p1, p2)
                    }
                };
                let seg_len_px = (p2[0] - p1[0]).hypot(p2[1] - p1[1]) * zoom;
                if seg_len_px < 32.0 {
                    continue;
                }
                let mid = linear_segment_midpoint(&seg);
                consider(
                    mid,
                    LinearHandleHit::InsertMidpoint {
                        insert_at: i + 1,
                        mid,
                    },
                );
            }
        }

        best.map(|(_, hit)| (idx, hit))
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
        if self.editing_frame.is_some() {
            self.commit_frame_edit();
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
        if self.editing_frame.is_some() {
            self.commit_frame_edit();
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
        let dup_ids: Vec<String> = res
            .duplicated_elements
            .iter()
            .map(|d| d.id.clone())
            .collect();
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
            let (dx, dy) = match (target_center, get_common_bounds(refs)) {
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
            self.scene
                .selected_element_ids
                .insert(container_id.to_string());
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
        self.scene
            .selected_element_ids
            .insert(container_id.to_string());
        self.scene.bump_static_revision();
        self.editing_text = Some(EditingTextState {
            element_id: text_id,
            buffer: String::new(),
            before_snapshot,
        });
        true
    }

    pub fn set_linear_style(&mut self, style: &str) {
        match style {
            "sharp" => {
                self.default_arrow_elbowed = false;
                self.default_linear_curved = false;
            }
            "curved" => {
                self.default_arrow_elbowed = false;
                self.default_linear_curved = true;
            }
            "elbow" => {
                self.default_arrow_elbowed = true;
                self.default_linear_curved = false;
            }
            _ => {}
        }
        self.set_selected_arrow_style(style);
    }

    pub fn set_arrowhead(&mut self, is_start: bool, arrowhead: Option<&str>) {
        if self.active_tool == Tool::Arrow
            || self.scene.selected_elements().iter().any(|e| e.is_arrow())
        {
            if is_start {
                self.default_start_arrowhead = arrowhead.map(str::to_string);
            } else {
                self.default_end_arrowhead = arrowhead.map(str::to_string);
            }
        }
        let before = HistoryEntry::capture(&self.scene);
        let now = now_ms();
        let nonce = self.scene.next_nonce();
        let selected_ids: Vec<String> = self.scene.selected_element_ids.iter().cloned().collect();
        let mut changed = false;
        for el in &mut self.scene.elements {
            if !el.is_deleted && el.is_arrow() && selected_ids.contains(&el.id) {
                let slot = if is_start {
                    &mut el.start_arrowhead
                } else {
                    &mut el.end_arrowhead
                };
                if slot.as_deref() != arrowhead {
                    *slot = arrowhead.map(str::to_string);
                    el.bump_version(nonce, now);
                    changed = true;
                }
            }
        }
        if changed {
            self.scene.bump_static_revision();
            self.history
                .record_if_changed(before, &HistoryEntry::capture(&self.scene));
        }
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
                        bow_linear_points_if_collinear(el, 0.16);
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
            if !el.is_deleted && el.is_arrow() && selected_ids.contains(&el.id) {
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
                if let Some(pts) = el.points.as_mut() {
                    while pts.len() > 2 {
                        let n = pts.len();
                        if (pts[n - 1][0] - pts[n - 2][0]).hypot(pts[n - 1][1] - pts[n - 2][1])
                            < 1e-6
                        {
                            pts.pop();
                        } else {
                            break;
                        }
                    }
                }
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
                } else {
                    if !el.is_elbow_arrow() && el.roundness.is_some() {
                        bow_linear_points_if_collinear(el, 0.14);
                    }
                    el.bump_version(gen(), now);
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
        let scale = (max_w / nat_w).min(max_h / nat_h).clamp(0.05, 1.0);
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

    fn apply_current_style(&self, el: &mut Element) {
        if el.is_frame_like() {
            return;
        }
        el.stroke_color = self.current_stroke_color.clone();
        el.stroke_width = self.current_stroke_width;
        el.stroke_style = self.current_stroke_style;
        el.roughness = self.current_roughness;
        el.opacity = self.current_opacity;
        if el.has_background() {
            el.background_color = self.current_background_color.clone();
            el.fill_style = self.current_fill_style;
        }
        if el.is_text() {
            el.font_family = Some(self.current_font_family);
            el.font_size = Some(self.current_font_size);
            el.line_height = Some(get_line_height(self.current_font_family));
            el.text_align = Some(self.current_text_align.clone());
        } else if el.is_linear() {
            el.roundness = if self.default_linear_curved && !el.is_elbow_arrow() {
                Some(Roundness {
                    kind: RoundnessType::ProportionalRadius,
                    value: None,
                })
            } else {
                None
            };
        } else if el.can_change_roundness() {
            el.roundness = if self.current_roundness_sharp {
                None
            } else if el.kind == "rectangle" || el.is_image() {
                Some(Roundness {
                    kind: RoundnessType::AdaptiveRadius,
                    value: Some(DEFAULT_ADAPTIVE_RADIUS),
                })
            } else {
                Some(Roundness {
                    kind: RoundnessType::ProportionalRadius,
                    value: None,
                })
            };
        }
    }

    fn mutate_selected_style(&mut self, mut f: impl FnMut(&mut Element)) {
        if self.scene.selected_element_ids.is_empty() {
            return;
        }
        let before = HistoryEntry::capture(&self.scene);
        let now = now_ms();
        let mut nonce = self.scene.next_nonce();
        let mut gen = || {
            nonce = nonce.wrapping_mul(48271).max(1);
            nonce & 0x7FFF_FFFF
        };
        let selected_ids: Vec<String> = self.scene.selected_element_ids.iter().cloned().collect();
        let mut target_text_containers: Vec<String> = Vec::new();
        let mut changed = false;

        for el in &mut self.scene.elements {
            if el.is_deleted {
                continue;
            }
            let direct = selected_ids.contains(&el.id);
            let is_bound_text = el.is_text()
                && el
                    .container_id
                    .as_ref()
                    .is_some_and(|cid| selected_ids.contains(cid));
            if direct || is_bound_text {
                f(el);
                if el.is_text() {
                    let ff = el.font_family.unwrap_or(DEFAULT_FONT_FAMILY);
                    let fs = el.font_size.unwrap_or(DEFAULT_FONT_SIZE);
                    let lh = get_line_height(ff);
                    el.line_height = Some(lh);
                    if let Some(txt) = el.original_text.as_deref().or(el.text.as_deref()) {
                        let (mw, mh) = measure_text(txt, ff, fs, lh);
                        el.width = mw.max(8.0);
                        el.height = mh.max(fs * lh);
                    }
                    if let Some(cid) = &el.container_id {
                        if !target_text_containers.contains(cid) {
                            target_text_containers.push(cid.clone());
                        }
                    }
                } else if el.bound_elements.is_some() && !target_text_containers.contains(&el.id) {
                    target_text_containers.push(el.id.clone());
                }
                el.bump_version(gen(), now);
                changed = true;
            }
        }
        if changed {
            for cid in &target_text_containers {
                update_bound_text_for_container(&mut self.scene.elements, cid, &mut gen, now);
            }
            self.scene.bump_static_revision();
            self.history
                .record_if_changed(before, &HistoryEntry::capture(&self.scene));
        }
    }

    pub fn update_selected_stroke_color(&mut self, color: &str) {
        self.current_stroke_color = color.to_string();
        let c = color.to_string();
        self.mutate_selected_style(|el| {
            if !el.is_frame_like() {
                el.stroke_color = c.clone();
            }
        });
    }

    pub fn update_selected_background_color(&mut self, color: &str) {
        self.current_background_color = color.to_string();
        let c = color.to_string();
        self.mutate_selected_style(|el| {
            if el.has_background() {
                el.background_color = c.clone();
            }
        });
    }

    pub fn update_selected_fill_style(&mut self, fill: FillStyle) {
        self.current_fill_style = fill;
        self.mutate_selected_style(|el| {
            if el.has_background() {
                el.fill_style = fill;
            }
        });
    }

    pub fn update_selected_stroke_width(&mut self, width: f64) {
        self.current_stroke_width = width;
        self.mutate_selected_style(|el| {
            if !el.is_frame_like() && !el.is_text() && !el.is_image() {
                el.stroke_width = width;
            }
        });
    }

    pub fn update_selected_stroke_style(&mut self, style: StrokeStyle) {
        self.current_stroke_style = style;
        self.mutate_selected_style(|el| {
            if !el.is_frame_like() && !el.is_text() && !el.is_image() {
                el.stroke_style = style;
            }
        });
    }

    pub fn update_selected_roughness(&mut self, roughness: i64) {
        self.current_roughness = roughness;
        self.mutate_selected_style(|el| {
            if !el.is_frame_like() && !el.is_text() && !el.is_freedraw() && !el.is_image() {
                el.roughness = roughness;
            }
        });
    }

    pub fn update_selected_opacity(&mut self, opacity: i64) {
        let clamped = opacity.clamp(0, 100);
        self.current_opacity = clamped;
        self.mutate_selected_style(|el| {
            el.opacity = clamped;
        });
    }

    pub fn update_selected_roundness(&mut self, rounded: bool) {
        self.current_roundness_sharp = !rounded;
        self.mutate_selected_style(|el| {
            if el.can_change_roundness() {
                el.roundness = if !rounded {
                    None
                } else if el.kind == "rectangle" || el.is_image() {
                    Some(Roundness {
                        kind: RoundnessType::AdaptiveRadius,
                        value: Some(DEFAULT_ADAPTIVE_RADIUS),
                    })
                } else {
                    Some(Roundness {
                        kind: RoundnessType::ProportionalRadius,
                        value: None,
                    })
                };
            }
        });
    }

    pub fn update_selected_font_family(&mut self, family: i64) {
        self.current_font_family = family;
        self.mutate_selected_style(|el| {
            if el.is_text() {
                el.font_family = Some(family);
            }
        });
    }

    pub fn update_selected_font_size(&mut self, size: f64) {
        self.current_font_size = size;
        self.mutate_selected_style(|el| {
            if el.is_text() {
                el.font_size = Some(size);
            }
        });
    }

    pub fn update_selected_text_align(&mut self, align: &str) {
        self.current_text_align = align.to_string();
        let a = align.to_string();
        self.mutate_selected_style(|el| {
            if el.is_text() {
                el.text_align = Some(a.clone());
            }
        });
    }

    pub fn toggle_selected_locked(&mut self) {
        let all_locked = {
            let sel = self.scene.selected_elements();
            !sel.is_empty() && sel.iter().all(|e| e.locked)
        };
        let next_locked = !all_locked;
        self.mutate_selected_style(|el| {
            el.locked = next_locked;
        });
    }

    pub fn set_selected_frame_name(&mut self, name: &str) {
        let trimmed = name.trim();
        let next = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
        self.mutate_selected_style(|el| {
            if el.is_frame_like() {
                el.name = next.clone();
            }
        });
    }

    pub fn remove_all_children_from_selected_frame(&mut self) {
        let frame_id = self
            .scene
            .selected_elements()
            .into_iter()
            .find(|e| e.is_frame_like())
            .map(|e| e.id.clone());
        let Some(fid) = frame_id else {
            return;
        };
        let before = HistoryEntry::capture(&self.scene);
        let mut nonce = self.scene.next_nonce();
        let mut gen = || {
            nonce = nonce.wrapping_mul(48271).max(1);
            nonce & 0x7FFF_FFFF
        };
        drawcraft_core::remove_all_elements_from_frame(
            &mut self.scene.elements,
            &fid,
            &mut gen,
            now_ms(),
        );
        self.scene.bump_static_revision();
        self.history
            .record_if_changed(before, &HistoryEntry::capture(&self.scene));
    }

    pub fn update_frame_edit(&mut self, buf: String) {
        let Some(state) = self.editing_frame.as_mut() else {
            return;
        };
        state.buffer = buf.clone();
        let fid = state.frame_id.clone();
        let nonce = self.scene.next_nonce();
        let now = now_ms();
        if let Some(frame) = self.scene.elements.iter_mut().find(|e| e.id == fid) {
            let trimmed = buf.trim();
            frame.name = if trimmed.is_empty() { None } else { Some(buf) };
            frame.bump_version(nonce, now);
            self.scene.bump_static_revision();
        }
    }

    pub fn commit_frame_edit(&mut self) {
        let Some(state) = self.editing_frame.take() else {
            return;
        };
        let after = HistoryEntry::capture(&self.scene);
        self.history
            .record_if_changed(state.before_snapshot, &after);
    }

    pub fn load_library_str(&mut self, json: &str) -> Result<usize, String> {
        let incoming = parse_library(json).map_err(|e| e.to_string())?;
        let before_len = self.library_items.len();
        self.library_items = merge_library_items(&self.library_items, &incoming);
        Ok(self.library_items.len().saturating_sub(before_len))
    }

    pub fn save_library_str(&self) -> String {
        serialize_library(&self.library_items)
    }

    pub fn try_save_library_str(&self) -> Result<String, String> {
        drawcraft_core::try_serialize_library(&self.library_items).map_err(|e| e.to_string())
    }

    pub fn add_selection_to_library(&mut self) -> Result<(), String> {
        if self.scene.selected_element_ids.is_empty() {
            return Err("Select at least one element".to_string());
        }
        let mut include = self.scene.selected_element_ids.clone();
        for el in &self.scene.elements {
            if !el.is_deleted
                && ((el.is_text()
                    && el
                        .container_id
                        .as_ref()
                        .is_some_and(|cid| self.scene.selected_element_ids.contains(cid)))
                    || (el
                        .frame_id
                        .as_ref()
                        .is_some_and(|fid| self.scene.selected_element_ids.contains(fid))))
            {
                include.insert(el.id.clone());
            }
        }
        let items: Vec<Element> = self
            .scene
            .elements
            .iter()
            .filter(|e| !e.is_deleted && include.contains(&e.id))
            .cloned()
            .collect();
        if items.is_empty() {
            return Err("Nothing to add".to_string());
        }
        let new_item = LibraryItem {
            id: random_id(),
            status: "unpublished".to_string(),
            elements: items,
            created: now_ms(),
            name: None,
        };
        self.library_items = merge_library_items(&self.library_items, &[new_item]);
        self.status_message = Some("Added selection to library".to_string());
        Ok(())
    }

    pub fn insert_library_item(&mut self, item_id: &str, viewport_w: f32, viewport_h: f32) -> bool {
        let Some(item) = self.library_items.iter().find(|i| i.id == item_id).cloned() else {
            return false;
        };
        let before = HistoryEntry::capture(&self.scene);
        let center = self
            .scene
            .camera
            .screen_to_scene(viewport_w / 2.0, viewport_h / 2.0);
        let now = now_ms();
        let mut nonce = self.scene.next_nonce();
        let mut seed = self.scene.next_seed();
        let mut placed = instantiate_library_item(
            &item,
            center,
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
        if placed.is_empty() {
            return false;
        }
        let ids: Vec<String> = placed.iter().map(|e| e.id.clone()).collect();
        self.scene.elements.append(&mut placed);
        self.scene.clear_selection();
        for id in ids {
            let is_bt = self
                .scene
                .elements
                .iter()
                .find(|e| e.id == id)
                .is_some_and(|e| e.is_text() && e.container_id.is_some());
            if !is_bt {
                self.scene.selected_element_ids.insert(id);
            }
        }
        self.scene.normalize_group_selection();
        self.scene.bump_static_revision();
        self.history
            .record_if_changed(before, &HistoryEntry::capture(&self.scene));
        self.status_message = Some("Inserted library item".to_string());
        true
    }

    pub fn delete_library_item(&mut self, item_id: &str) {
        self.library_items.retain(|i| i.id != item_id);
    }

    pub fn rename_library_item(&mut self, item_id: &str, new_name: &str) {
        let trimmed = new_name.trim();
        if let Some(item) = self.library_items.iter_mut().find(|i| i.id == item_id) {
            item.name = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            };
        }
    }

    pub fn tick_trails(&mut self, now_f64: f64) -> (Vec<Vec<TrailPoint>>, Vec<TrailPoint>, bool) {
        let zoom = self.scene.camera.zoom.max(0.01);
        let laser_size = Some(LASER_SIZE / zoom);
        let eraser_size = Some(ERASER_SIZE / zoom);

        let mut lasers = Vec::new();
        self.past_laser_trails.retain(|t| {
            let out = t.stroke_outline(laser_size, now_f64);
            if out.is_empty() {
                false
            } else {
                lasers.push(out);
                true
            }
        });
        if let Some(t) = &self.active_laser_trail {
            let out = t.stroke_outline(laser_size, now_f64);
            if !out.is_empty() {
                lasers.push(out);
            }
        }

        let mut eraser_poly = Vec::new();
        self.past_eraser_trails.retain(|t| {
            let out = t.stroke_outline(eraser_size, now_f64);
            if out.is_empty() {
                false
            } else {
                eraser_poly = out;
                true
            }
        });
        if let Some(t) = &self.active_eraser_trail {
            let out = t.stroke_outline(eraser_size, now_f64);
            if !out.is_empty() {
                eraser_poly = out;
            }
        }

        let animating = !self.past_laser_trails.is_empty()
            || self.active_laser_trail.is_some()
            || !self.past_eraser_trails.is_empty()
            || self.active_eraser_trail.is_some();
        (lasers, eraser_poly, animating)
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
        if self.editing_frame.is_some() {
            self.commit_frame_edit();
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
                    let snapped = if shift {
                        snap_angle_point(prev, rel)
                    } else {
                        rel
                    };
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
                if let Some((idx, hit)) = self.hit_selected_linear_handle(scene_pt) {
                    self.pending_gesture_before = Some(HistoryEntry::capture(&self.scene));
                    let now = now_ms();
                    let nonce = self.scene.next_nonce();
                    let point_idx = match hit {
                        LinearHandleHit::Point(pi) => pi,
                        LinearHandleHit::InsertMidpoint { insert_at, mid } => {
                            if let Some(el) = self.scene.elements.get_mut(idx) {
                                if let Some(pts) = el.points.as_mut() {
                                    pts.insert(insert_at, mid);
                                }
                                normalize_linear_anchor(el);
                                el.bump_version(nonce, now);
                                self.scene.bump_static_revision();
                            }
                            insert_at
                        }
                    };
                    self.interaction = Interaction::DraggingLinearPoint {
                        index: idx,
                        point_idx,
                    };
                    return;
                }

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
                    let selected_ids: Vec<String> = self
                        .scene
                        .selected_elements()
                        .iter()
                        .map(|e| e.id.clone())
                        .collect();
                    let original: OriginalElements = self
                        .scene
                        .elements
                        .iter()
                        .filter(|e| {
                            !e.is_deleted && self.scene.selected_element_ids.contains(&e.id)
                        })
                        .map(|e| (e.id.clone(), e.clone()))
                        .collect();
                    match handle {
                        TransformHandleType::Rotation => {
                            let center = if selected_ids.len() == 1 {
                                original
                                    .get(&selected_ids[0])
                                    .map(element_center_point)
                                    .unwrap_or(scene_pt)
                            } else if let Some(cb) = self.scene.selection_bounds() {
                                [(cb[0] + cb[2]) / 2.0, (cb[1] + cb[3]) / 2.0]
                            } else {
                                return;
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

                    let mut original: HashMap<String, (f64, f64)> = self
                        .scene
                        .elements
                        .iter()
                        .filter(|e| {
                            !e.is_deleted && self.scene.selected_element_ids.contains(&e.id)
                        })
                        .map(|e| (e.id.clone(), (e.x, e.y)))
                        .collect();
                    let selected_frames: Vec<String> = self
                        .scene
                        .elements
                        .iter()
                        .filter(|e| {
                            !e.is_deleted
                                && e.is_frame_like()
                                && self.scene.selected_element_ids.contains(&e.id)
                        })
                        .map(|e| e.id.clone())
                        .collect();
                    let frame_moving = !selected_frames.is_empty();
                    for fid in &selected_frames {
                        for cid in get_frame_child_ids(&self.scene.elements, fid) {
                            if let Some(child) = self.scene.elements.iter().find(|e| e.id == cid) {
                                original.entry(cid).or_insert((child.x, child.y));
                            }
                        }
                    }
                    self.pending_gesture_before = Some(HistoryEntry::capture(&self.scene));
                    self.interaction = Interaction::Moving {
                        origin: scene_pt,
                        original,
                        frame_moving,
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
            Tool::Rectangle | Tool::Triangle | Tool::Diamond | Tool::Ellipse => {
                self.pending_gesture_before = Some(HistoryEntry::capture(&self.scene));
                let kind = match self.active_tool {
                    Tool::Triangle => "triangle",
                    Tool::Diamond => "diamond",
                    Tool::Ellipse => "ellipse",
                    _ => "rectangle",
                };
                let origin = self.snap_creation_origin(scene_pt, ctrl);
                let now = now_ms();
                let mut el = Element {
                    id: random_id(),
                    kind: kind.to_string(),
                    x: origin[0],
                    y: origin[1],
                    seed: random_seed(),
                    created: Some(now),
                    updated: now,
                    ..Default::default()
                };
                self.apply_current_style(&mut el);
                self.scene.elements.push(el);
                let index = self.scene.elements.len() - 1;
                self.scene.clear_selection();
                self.scene
                    .selected_element_ids
                    .insert(self.scene.elements[index].id.clone());
                self.scene.bump_static_revision();
                self.interaction = Interaction::Creating { index, origin };
            }
            Tool::Frame => {
                self.pending_gesture_before = Some(HistoryEntry::capture(&self.scene));
                let origin = self.snap_creation_origin(scene_pt, ctrl);
                let now = now_ms();
                let el = Element {
                    id: random_id(),
                    kind: "frame".to_string(),
                    x: origin[0],
                    y: origin[1],
                    stroke_color: FRAME_STROKE_COLOR.to_string(),
                    background_color: "transparent".to_string(),
                    fill_style: FillStyle::Solid,
                    stroke_width: 2.0,
                    stroke_style: StrokeStyle::Solid,
                    roughness: 0,
                    opacity: 100,
                    roundness: None,
                    seed: random_seed(),
                    name: None,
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
                let mut el = Element {
                    id: random_id(),
                    kind: if is_arrow { "arrow" } else { "line" }.to_string(),
                    x: start_pt[0],
                    y: start_pt[1],
                    seed: random_seed(),
                    elbowed: if elbowed { Some(true) } else { None },
                    points: Some(vec![[0.0, 0.0], [0.0, 0.0]]),
                    start_arrowhead: None,
                    end_arrowhead: if is_arrow {
                        self.default_end_arrowhead.clone()
                    } else {
                        None
                    },
                    created: Some(now),
                    updated: now,
                    ..Default::default()
                };
                self.apply_current_style(&mut el);
                if elbowed {
                    el.roundness = None;
                }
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
                let mut el = Element {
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
                self.apply_current_style(&mut el);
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
                    raw_points: vec![[0.0, 0.0]],
                };
            }
            Tool::Eraser => {
                self.eraser_state.start(scene_pt);
                let mut trail = LaserPointerTrail::new(LaserPointerConfig::eraser(true));
                trail.add_point([scene_pt[0], scene_pt[1], now_ms() as f64]);
                self.active_eraser_trail = Some(trail);
                self.interaction = Interaction::Erasing {
                    origin_screen: screen,
                    has_dragged: false,
                    last_scene: scene_pt,
                };
            }
            Tool::Laser => {
                let mut trail = LaserPointerTrail::new(LaserPointerConfig::laser(true));
                trail.add_point([scene_pt[0], scene_pt[1], now_ms() as f64]);
                self.active_laser_trail = Some(trail);
                self.interaction = Interaction::Laser;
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
                let lh = get_line_height(self.current_font_family);
                let (mw, mh) =
                    measure_text(" ", self.current_font_family, self.current_font_size, lh);
                let mut el = Element {
                    id: id.clone(),
                    kind: "text".to_string(),
                    x: origin[0],
                    y: origin[1],
                    width: mw.max(8.0),
                    height: mh.max(self.current_font_size * lh),
                    seed: random_seed(),
                    text: Some(String::new()),
                    original_text: Some(String::new()),
                    vertical_align: Some("top".to_string()),
                    auto_resize: Some(true),
                    created: Some(now),
                    updated: now,
                    ..Default::default()
                };
                self.apply_current_style(&mut el);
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
            } else if el.is_frame_like() {
                let nb = get_frame_name_bounds(&el, self.scene.camera.zoom);
                if is_point_within_bounds(
                    [nb[0] - 6.0, nb[1] - 6.0],
                    scene_pt,
                    [nb[2] + 6.0, nb[3] + 6.0],
                ) {
                    let before_snapshot = HistoryEntry::capture(&self.scene);
                    self.scene.clear_selection();
                    self.scene.selected_element_ids.insert(el.id.clone());
                    self.editing_frame = Some(EditingFrameState {
                        frame_id: el.id.clone(),
                        buffer: get_frame_like_title(&el).to_string(),
                        before_snapshot,
                    });
                }
            } else if el.is_linear() && !el.is_elbow_arrow() && !el.locked {
                let center = element_center_point(&el);
                let unrot = point_rotate_rads(scene_pt, center, -el.angle);
                let local_pt = [unrot[0] - el.x, unrot[1] - el.y];
                let zoom = self.scene.camera.zoom.max(0.1);
                if let Some((seg_idx, insert_pt, dist)) =
                    nearest_point_on_linear_segments(&el, local_pt)
                {
                    if dist <= 16.0 / zoom {
                        let vertex_tol = 8.0 / zoom;
                        let near_vertex = el.points.as_deref().is_some_and(|pts| {
                            pts.iter().any(|p| {
                                (p[0] - insert_pt[0]).hypot(p[1] - insert_pt[1]) <= vertex_tol
                            })
                        });
                        let before = HistoryEntry::capture(&self.scene);
                        if !near_vertex {
                            let nonce = self.scene.next_nonce();
                            let now = now_ms();
                            if let Some(target_el) = self.scene.elements.get_mut(idx) {
                                if let Some(pts) = target_el.points.as_mut() {
                                    pts.insert(seg_idx + 1, insert_pt);
                                }
                                normalize_linear_anchor(target_el);
                                target_el.bump_version(nonce, now);
                            }
                        }
                        self.scene.clear_selection();
                        self.scene.selected_element_ids.insert(el.id.clone());
                        self.editing_linear_id = Some(el.id);
                        self.scene.bump_static_revision();
                        let after = HistoryEntry::capture(&self.scene);
                        self.history.record_if_changed(before, &after);
                    }
                }
            } else if is_valid_text_container(&el) {
                self.open_bound_text_editor_for_container(&el.id);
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
                        Tool::Rectangle
                            | Tool::Triangle
                            | Tool::Diamond
                            | Tool::Ellipse
                            | Tool::Text
                    )
                {
                    let res =
                        get_snap_lines_at_pointer(&self.scene.elements, scene_pt, zoom, true, None);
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
            Interaction::Moving {
                origin,
                original,
                frame_moving,
            } => {
                let is_frame_moving = *frame_moving;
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
                    (
                        dx + snap.snap_offset[0],
                        dy + snap.snap_offset[1],
                        snap.snap_lines,
                    )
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
                        update_bound_text_for_container(
                            &mut self.scene.elements,
                            cid,
                            &mut gen,
                            now,
                        );
                    }
                    update_bound_elements(&mut self.scene.elements, &moved_ids, &mut gen, now);
                }
                if !is_frame_moving {
                    let excluded: HashSet<String> = orig_map.keys().cloned().collect();
                    self.frame_to_highlight_id =
                        find_frame_at_point(&self.scene.elements, scene_pt, &excluded)
                            .map(|f| f.id.clone());
                } else {
                    self.frame_to_highlight_id = None;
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
                let base_ptr = get_grid_point(
                    scene_pt[0],
                    scene_pt[1],
                    if obj_snap { None } else { grid_sz },
                );

                let (snap_off, drag_off) = if obj_snap {
                    let orig_refs: Vec<&Element> =
                        sel_ids.iter().filter_map(|id| orig_clone.get(id)).collect();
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
                    let orig_refs: Vec<&Element> =
                        sel_ids.iter().filter_map(|id| orig_clone.get(id)).collect();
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
                        rotate_single_element(el, scene_pt[0], scene_pt[1], shift, &mut gen, now);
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
                let base_pt = get_grid_point(
                    scene_pt[0],
                    scene_pt[1],
                    if obj_snap { None } else { grid_sz },
                );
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
                        let snapped = if shift {
                            snap_angle_point(prev, rel)
                        } else {
                            rel
                        };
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
            Interaction::CreatingFreedraw {
                index,
                origin,
                raw_points,
            } => {
                let nonce = self.scene.next_nonce();
                let min_step = 1.5 / zoom.max(0.25);
                let rel = [scene_pt[0] - origin[0], scene_pt[1] - origin[1]];
                let too_close = raw_points
                    .last()
                    .is_some_and(|p| (p[0] - rel[0]).hypot(p[1] - rel[1]) < min_step);
                if !too_close {
                    raw_points.push(rel);
                    if let Some(el) = self.scene.elements.get_mut(*index) {
                        let smoothed = smooth_freedraw_points(raw_points, el.roughness);
                        let p_len = smoothed.len();
                        let mut min_x = 0.0f64;
                        let mut min_y = 0.0f64;
                        let mut max_x = 0.0f64;
                        let mut max_y = 0.0f64;
                        for p in &smoothed {
                            min_x = min_x.min(p[0]);
                            min_y = min_y.min(p[1]);
                            max_x = max_x.max(p[0]);
                            max_y = max_y.max(p[1]);
                        }
                        el.points = Some(smoothed);
                        el.pressures = Some(vec![0.5; p_len]);
                        el.width = (max_x - min_x).max(1.0);
                        el.height = (max_y - min_y).max(1.0);
                        el.bump_version(nonce, now);
                        self.scene.bump_static_revision();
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
                        unbind_arrow_endpoint(
                            &mut self.scene.elements,
                            idx,
                            is_start,
                            &mut gen,
                            now,
                        );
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
            Interaction::Erasing {
                origin_screen,
                has_dragged,
                last_scene,
            } => {
                *last_scene = scene_pt;
                if (screen.0 - origin_screen.0).hypot(screen.1 - origin_screen.1) > 1.5 {
                    *has_dragged = true;
                }
                if let Some(t) = &mut self.active_eraser_trail {
                    t.add_point([scene_pt[0], scene_pt[1], now as f64]);
                }
                self.eraser_state
                    .add_point(scene_pt, &self.scene.elements, zoom, alt);
            }
            Interaction::Laser => {
                if let Some(t) = &mut self.active_laser_trail {
                    t.add_point([scene_pt[0], scene_pt[1], now as f64]);
                }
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
        let drop_frame_id = self.frame_to_highlight_id.take();
        match prev {
            Interaction::Creating { index, .. } => {
                let mut removed = false;
                let mut created_frame_id = None;
                if let Some(el) = self.scene.elements.get(index) {
                    if el.width < 2.0 && el.height < 2.0 {
                        let id = el.id.clone();
                        self.scene.elements.remove(index);
                        self.scene.selected_element_ids.remove(&id);
                        self.scene.bump_static_revision();
                        removed = true;
                    } else if el.is_frame_like() {
                        created_frame_id = Some(el.id.clone());
                    }
                }
                if !removed {
                    if let Some(fid) = created_frame_id {
                        let frame_snapshot =
                            self.scene.elements.iter().find(|e| e.id == fid).cloned();
                        if let Some(frame) = frame_snapshot {
                            let child_ids =
                                get_elements_in_new_frame_ids(&self.scene.elements, &frame);
                            if !child_ids.is_empty() {
                                let now = now_ms();
                                let mut nonce = self.scene.next_nonce();
                                let mut gen = || {
                                    nonce = nonce.wrapping_mul(48271).max(1);
                                    nonce & 0x7FFF_FFFF
                                };
                                add_elements_to_frame(
                                    &mut self.scene.elements,
                                    &child_ids,
                                    &fid,
                                    &mut gen,
                                    now,
                                );
                                self.scene.bump_static_revision();
                            }
                        }
                    }
                }
                if !self.tool_locked {
                    self.active_tool = Tool::Selection;
                }
            }
            Interaction::Moving {
                original,
                frame_moving,
                ..
            } => {
                if !frame_moving {
                    let now = now_ms();
                    let mut nonce = self.scene.next_nonce();
                    let mut gen = || {
                        nonce = nonce.wrapping_mul(48271).max(1);
                        nonce & 0x7FFF_FFFF
                    };
                    let moved_top_ids: Vec<String> = self
                        .scene
                        .elements
                        .iter()
                        .filter(|e| {
                            !e.is_deleted
                                && original.contains_key(&e.id)
                                && !e.is_frame_like()
                                && !(e.is_text() && e.container_id.is_some())
                        })
                        .map(|e| e.id.clone())
                        .collect();
                    if let Some(target_fid) = drop_frame_id {
                        let to_detach: HashSet<String> = self
                            .scene
                            .elements
                            .iter()
                            .filter(|e| {
                                !e.is_deleted
                                    && moved_top_ids.contains(&e.id)
                                    && e.frame_id
                                        .as_deref()
                                        .is_some_and(|old| old != target_fid.as_str())
                            })
                            .map(|e| e.id.clone())
                            .collect();
                        if !to_detach.is_empty() {
                            remove_elements_from_frame(
                                &mut self.scene.elements,
                                &to_detach,
                                &mut gen,
                                now,
                            );
                        }
                        add_elements_to_frame(
                            &mut self.scene.elements,
                            &moved_top_ids,
                            &target_fid,
                            &mut gen,
                            now,
                        );
                        self.scene.bump_static_revision();
                    } else {
                        let mut to_detach = HashSet::new();
                        for id in &moved_top_ids {
                            if let Some(el) = self.scene.elements.iter().find(|e| &e.id == id) {
                                if let Some(old_fid) = &el.frame_id {
                                    if let Some(old_frame) = self
                                        .scene
                                        .elements
                                        .iter()
                                        .find(|f| !f.is_deleted && &f.id == old_fid)
                                    {
                                        let still_overlaps = if el.group_ids.is_empty() {
                                            element_overlaps_with_frame(
                                                el,
                                                old_frame,
                                                &self.scene.elements,
                                            )
                                        } else {
                                            el.group_ids.iter().any(|gid| {
                                                get_elements_in_group(&self.scene.elements, gid)
                                                    .into_iter()
                                                    .any(|ge| {
                                                        element_overlaps_with_frame(
                                                            ge,
                                                            old_frame,
                                                            &self.scene.elements,
                                                        )
                                                    })
                                            })
                                        };
                                        if !still_overlaps {
                                            to_detach.insert(id.clone());
                                        }
                                    }
                                }
                            }
                        }
                        if !to_detach.is_empty() {
                            remove_elements_from_frame(
                                &mut self.scene.elements,
                                &to_detach,
                                &mut gen,
                                now,
                            );
                            self.scene.bump_static_revision();
                        }
                    }
                }
            }
            Interaction::Resizing { selected_ids, .. } => {
                let frame_ids: Vec<String> = self
                    .scene
                    .elements
                    .iter()
                    .filter(|e| !e.is_deleted && e.is_frame_like() && selected_ids.contains(&e.id))
                    .map(|e| e.id.clone())
                    .collect();
                if !frame_ids.is_empty() {
                    let now = now_ms();
                    let mut nonce = self.scene.next_nonce();
                    let mut gen = || {
                        nonce = nonce.wrapping_mul(48271).max(1);
                        nonce & 0x7FFF_FFFF
                    };
                    for fid in frame_ids {
                        if let Some(frame) =
                            self.scene.elements.iter().find(|e| e.id == fid).cloned()
                        {
                            let mut next_children =
                                get_elements_in_new_frame_ids(&self.scene.elements, &frame);
                            for el in &self.scene.elements {
                                if !el.is_deleted
                                    && el.frame_id.as_deref() == Some(fid.as_str())
                                    && !next_children.contains(&el.id)
                                    && element_overlaps_with_frame(el, &frame, &self.scene.elements)
                                {
                                    next_children.push(el.id.clone());
                                }
                            }
                            replace_all_elements_in_frame(
                                &mut self.scene.elements,
                                &next_children,
                                &fid,
                                &mut gen,
                                now,
                            );
                        }
                    }
                    self.scene.bump_static_revision();
                }
            }
            Interaction::CreatingLinear {
                index, multi_point, ..
            } => {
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
                    } else if !multi_point && !el.is_elbow_arrow() && el.roundness.is_some() {
                        bow_linear_points_if_collinear(el, 0.14);
                        el.bump_version(gen(), now);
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
            Interaction::CreatingFreedraw {
                index, raw_points, ..
            } => {
                let nonce = self.scene.next_nonce();
                let now = now_ms();
                if let Some(el) = self.scene.elements.get_mut(index) {
                    let smoothed = smooth_freedraw_points(&raw_points, el.roughness);
                    let p_len = smoothed.len();
                    el.points = Some(smoothed);
                    el.pressures = Some(vec![0.5; p_len]);
                    normalize_freedraw_element(el);
                    el.bump_version(nonce, now);
                }
                self.scene.bump_static_revision();
                if !self.tool_locked {
                    self.active_tool = Tool::Selection;
                }
            }
            Interaction::Erasing {
                has_dragged,
                last_scene,
                ..
            } => {
                if let Some(mut t) = self.active_eraser_trail.take() {
                    t.close();
                    self.past_eraser_trails.push(t);
                }
                if !has_dragged {
                    if let Some(idx) = self.scene.hit_test_topmost(last_scene) {
                        let hit = &self.scene.elements[idx];
                        if !hit.locked {
                            self.eraser_state.elements_to_erase.insert(hit.id.clone());
                            if let Some(shallowest) = hit.group_ids.last() {
                                for g in get_elements_in_group(&self.scene.elements, shallowest) {
                                    self.eraser_state.elements_to_erase.insert(g.id.clone());
                                }
                            }
                            if let Some(bt) = get_bound_text_element_id(hit) {
                                self.eraser_state.elements_to_erase.insert(bt.to_string());
                            }
                            if let Some(cid) = &hit.container_id {
                                self.eraser_state.elements_to_erase.insert(cid.clone());
                            }
                        }
                    }
                }
                let ids = std::mem::take(&mut self.eraser_state.elements_to_erase);
                self.eraser_state.clear();
                if !ids.is_empty() {
                    let before = HistoryEntry::capture(&self.scene);
                    if self.scene.erase_element_ids(&ids, now_ms()) {
                        self.history
                            .record_if_changed(before, &HistoryEntry::capture(&self.scene));
                    }
                }
            }
            Interaction::Laser => {
                if let Some(mut t) = self.active_laser_trail.take() {
                    t.close();
                    self.past_laser_trails.push(t);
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
        let json = include_str!("../../drawcraft-core/tests/sample_scene.drawcraft");
        ctrl.load_scene_str(json, 1280.0, 800.0).unwrap();
        assert_eq!(ctrl.scene.elements.len(), 4);

        // Click on element 0 (in group "grp-1" with element 1) -> selects both!
        let el0_center = [
            ctrl.scene.elements[0].x + ctrl.scene.elements[0].width / 2.0,
            ctrl.scene.elements[0].y + ctrl.scene.elements[0].height / 2.0,
        ];
        let s_el0 = ctrl
            .scene
            .camera
            .scene_to_screen(el0_center[0], el0_center[1]);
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
        assert_eq!(
            ctrl.scene.elements[0].end_arrowhead.as_deref(),
            Some("arrow")
        );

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
        let sample2 = include_str!("../../drawcraft-core/tests/sample_phase2.drawcraft");
        let parsed = drawcraft_core::parse_scene(sample2).unwrap();
        let png =
            drawcraft_render::decode_data_url_bytes(&parsed.files["imgfile1"].data_url).unwrap();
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
        assert!(
            ctrl.editing_text.is_some(),
            "double clicking arrow opens label edit"
        );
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
        assert!(
            ctrl.editing_text.is_some(),
            "double clicking rect opens bound text"
        );
        ctrl.update_text_edit("Source Box".to_string());
        ctrl.commit_text_edit();
        assert_eq!(ctrl.scene.elements.len(), 5);
        assert_eq!(
            ctrl.scene.elements[1].container_id.as_deref(),
            Some(id_a.as_str())
        );

        // Find current indices cleanly
        let b_idx = ctrl
            .scene
            .elements
            .iter()
            .position(|e| e.id == id_b)
            .unwrap();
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
        assert!(
            !ctrl.snap_lines.is_empty(),
            "creation should emit alignment snap_lines"
        );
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
        assert!(
            !ctrl.snap_lines.is_empty(),
            "dragging near x=140 should show alignment guides"
        );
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
        assert!(clip.contains("drawcraft/clipboard"));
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

    #[test]
    fn phase8_frame_eraser_laser_styles_and_library() {
        let mut ctrl = EditorController::new();

        // 1. Style defaults apply to newly created shapes, and properties mutate selection + undo
        ctrl.update_selected_stroke_color("#e03131");
        ctrl.update_selected_background_color("#a5d8ff");
        ctrl.update_selected_fill_style(FillStyle::Hachure);
        ctrl.update_selected_opacity(80);
        ctrl.active_tool = Tool::Rectangle;
        ctrl.pointer_down((100.0, 100.0), false, false, false);
        ctrl.pointer_moved((180.0, 160.0), false, false);
        ctrl.pointer_up();
        assert_eq!(ctrl.scene.elements.len(), 1);
        let r_id = ctrl.scene.elements[0].id.clone();
        assert_eq!(ctrl.scene.elements[0].stroke_color, "#e03131");
        assert_eq!(ctrl.scene.elements[0].background_color, "#a5d8ff");
        assert_eq!(ctrl.scene.elements[0].fill_style, FillStyle::Hachure);
        assert_eq!(ctrl.scene.elements[0].opacity, 80);

        // Mutating selected element captures undo
        ctrl.update_selected_stroke_width(4.0);
        assert_eq!(ctrl.scene.elements[0].stroke_width, 4.0);
        assert!(ctrl.undo());
        assert_eq!(ctrl.scene.elements[0].stroke_width, 2.0);

        // 2. Frame tool around rectangle captures rectangle & reorders rectangle below frame
        ctrl.active_tool = Tool::Frame;
        ctrl.pointer_down((60.0, 60.0), false, false, false);
        ctrl.pointer_moved((260.0, 220.0), false, false);
        ctrl.pointer_up();
        assert_eq!(ctrl.scene.elements.len(), 2);
        let frame_id = ctrl
            .scene
            .elements
            .iter()
            .find(|e| e.is_frame_like())
            .unwrap()
            .id
            .clone();
        assert_eq!(
            ctrl.scene
                .elements
                .iter()
                .find(|e| e.id == r_id)
                .unwrap()
                .frame_id
                .as_deref(),
            Some(frame_id.as_str())
        );
        // Dragging frame moves child rectangle too
        let rx_before = ctrl.scene.elements.iter().find(|e| e.id == r_id).unwrap().x;
        let f_edge = ctrl.scene.camera.scene_to_screen(60.0, 140.0);
        ctrl.pointer_down(f_edge, false, false, false);
        ctrl.pointer_moved((f_edge.0 + 30.0, f_edge.1 + 20.0), false, false);
        ctrl.pointer_up();
        let rx_after = ctrl.scene.elements.iter().find(|e| e.id == r_id).unwrap().x;
        assert!((rx_after - rx_before - 30.0).abs() < 1e-6);

        // 3. Laser tool creates transient decaying trail and never modifies scene elements
        let count_before = ctrl.scene.elements.len();
        ctrl.active_tool = Tool::Laser;
        ctrl.pointer_down((300.0, 300.0), false, false, false);
        ctrl.pointer_moved((340.0, 320.0), false, false);
        ctrl.pointer_moved((380.0, 340.0), false, false);
        let (lasers, _, animating) = ctrl.tick_trails(now_ms() as f64);
        assert!(animating && !lasers.is_empty() && !lasers[0].is_empty());
        ctrl.pointer_up();
        assert_eq!(ctrl.scene.elements.len(), count_before);
        let (lasers_later, _, animating_later) = ctrl.tick_trails(now_ms() as f64 + 5000.0);
        assert!(lasers_later.is_empty() && !animating_later);

        // 4. Library add selection & insert creates fresh copy cleanly
        ctrl.scene.clear_selection();
        ctrl.scene.selected_element_ids.insert(frame_id.clone());
        ctrl.add_selection_to_library().unwrap();
        assert_eq!(ctrl.library_items.len(), 1);
        let lib_id = ctrl.library_items[0].id.clone();
        ctrl.rename_library_item(&lib_id, "  Auth Branch  ");
        assert_eq!(ctrl.library_items[0].name.as_deref(), Some("Auth Branch"));
        ctrl.rename_library_item(&lib_id, "   ");
        assert_eq!(ctrl.library_items[0].name, None);
        assert!(ctrl.insert_library_item(&lib_id, 1280.0, 800.0));
        assert_eq!(ctrl.scene.non_deleted_elements().count(), 4); // 2 frames + 2 rects

        // 5. Eraser marks on swipe and erases on pointer_up with undo support
        ctrl.active_tool = Tool::Eraser;
        let rx_curr = ctrl.scene.elements.iter().find(|e| e.id == r_id).unwrap().x;
        let ry_curr = ctrl.scene.elements.iter().find(|e| e.id == r_id).unwrap().y;
        ctrl.pointer_down(
            (rx_curr as f32 - 15.0, ry_curr as f32 + 20.0),
            false,
            false,
            false,
        );
        ctrl.pointer_moved((rx_curr as f32 + 15.0, ry_curr as f32 + 20.0), false, false);
        assert!(ctrl.eraser_state.elements_to_erase.contains(&r_id));
        ctrl.pointer_up();
        assert!(
            ctrl.scene
                .elements
                .iter()
                .find(|e| e.id == r_id)
                .unwrap()
                .is_deleted
        );
        assert!(ctrl.undo());
        assert!(
            !ctrl
                .scene
                .elements
                .iter()
                .find(|e| e.id == r_id)
                .unwrap()
                .is_deleted
        );
    }

    #[test]
    fn freedraw_smoothing_reduces_wobble_and_respects_sloppiness() {
        let mut raw = Vec::new();
        for i in 0..=40 {
            let x = i as f64 * 4.0;
            let wobble = if i == 0 || i == 40 {
                0.0
            } else if i % 2 == 0 {
                1.8
            } else {
                -1.8
            };
            raw.push([x, wobble]);
        }
        let clean = smooth_freedraw_points(&raw, 0);
        let rough = smooth_freedraw_points(&raw, 2);
        let max_dev =
            |pts: &[[f64; 2]]| -> f64 { pts.iter().map(|p| p[1].abs()).fold(0.0_f64, f64::max) };
        // Architect (roughness=0) simplifies out the +-1.8px wobble completely.
        assert!(
            max_dev(&clean) < 0.2,
            "clean stroke dev={}",
            max_dev(&clean)
        );
        // Cartoonist (roughness=2) preserves more hand-drawn wobble than Architect.
        assert!(max_dev(&rough) > max_dev(&clean));
        assert_eq!(clean.first(), raw.first());
        assert_eq!(clean.last(), raw.last());
    }

    #[test]
    fn curved_arrow_bends_visibly_and_supports_midpoint_and_endpoint_handles() {
        let mut ctrl = EditorController::new();
        ctrl.scene.camera.zoom = 1.0;

        // 1. Draw a straight arrow from (100, 100) to (300, 100)
        ctrl.active_tool = Tool::Arrow;
        ctrl.pointer_down((100.0, 100.0), false, false, false);
        ctrl.pointer_moved((300.0, 100.0), false, false);
        ctrl.pointer_up();
        assert_eq!(ctrl.active_tool, Tool::Selection);
        assert_eq!(ctrl.scene.elements[0].points.as_ref().unwrap().len(), 2);

        // 2. Switch to Curved: must visibly bend right away (insert non-collinear midpoint)
        ctrl.set_linear_style("curved");
        let pts = ctrl.scene.elements[0].points.as_ref().unwrap().clone();
        assert_eq!(pts.len(), 3);
        assert!(
            pts[1][1].abs() >= 10.0,
            "switching to curved must visibly bend arrow: {pts:?}"
        );

        // 3. Grab the midpoint handle using a generous touchpad offset (+10px off center)
        let el = &ctrl.scene.elements[0];
        let mid_screen = ctrl
            .scene
            .camera
            .scene_to_screen(el.x + pts[1][0], el.y + pts[1][1]);
        ctrl.pointer_down((mid_screen.0 + 10.0, mid_screen.1), false, false, false);
        ctrl.pointer_moved((200.0, 40.0), false, false);
        ctrl.pointer_up();
        let el_after_bend = &ctrl.scene.elements[0];
        let mid_y = el_after_bend.y + el_after_bend.points.as_ref().unwrap()[1][1];
        assert!(
            (mid_y - 40.0).abs() < 1e-6,
            "dragging midpoint handle should bend curve to y=40, got {mid_y}"
        );

        // 4. Drag an endpoint handle directly without entering Edit Pts mode (+10px generous hit)
        let end_pt = el_after_bend
            .points
            .as_ref()
            .unwrap()
            .last()
            .copied()
            .unwrap();
        let end_screen = ctrl
            .scene
            .camera
            .scene_to_screen(el_after_bend.x + end_pt[0], el_after_bend.y + end_pt[1]);
        ctrl.pointer_down((end_screen.0 + 10.0, end_screen.1), false, false, false);
        ctrl.pointer_moved((340.0, 140.0), false, false);
        ctrl.pointer_up();
        let el_after_end = &ctrl.scene.elements[0];
        let new_end = el_after_end
            .points
            .as_ref()
            .unwrap()
            .last()
            .copied()
            .unwrap();
        assert!((el_after_end.x + new_end[0] - 340.0).abs() < 1e-6);
        assert!((el_after_end.y + new_end[1] - 140.0).abs() < 1e-6);

        // 5. Drag a segment midpoint on the 3-point curved arrow (evaluated at spline t=0.5) to insert a 4th point
        let segs = linear_element_segments(el_after_end);
        let mid_local = linear_segment_midpoint(&segs[1]);
        let seg_mid = [el_after_end.x + mid_local[0], el_after_end.y + mid_local[1]];
        ctrl.pointer_down((seg_mid[0] as f32, seg_mid[1] as f32), false, false, false);
        ctrl.pointer_moved((280.0, 20.0), false, false);
        ctrl.pointer_up();
        assert_eq!(ctrl.scene.elements[0].points.as_ref().unwrap().len(), 4);

        // 6. Sharp Line can add a midpoint via segment drag AND via double-click, and has no arrowheads
        ctrl.default_linear_curved = false;
        ctrl.active_tool = Tool::Line;
        ctrl.pointer_down((100.0, 300.0), false, false, false);
        ctrl.pointer_moved((300.0, 300.0), false, false);
        ctrl.pointer_up();
        let line_el = &ctrl.scene.elements[1];
        assert_eq!(line_el.start_arrowhead, None);
        assert_eq!(line_el.end_arrowhead, None);
        assert_eq!(
            drawcraft_core::generate_element_shapes(line_el)
                .iter()
                .filter(|item| matches!(
                    item,
                    drawcraft_core::GeneratedShapeItem::Rough {
                        is_arrowhead: true,
                        ..
                    }
                ))
                .count(),
            0,
            "Line must have zero arrowheads"
        );
        let line_id = line_el.id.clone();
        assert_eq!(ctrl.scene.elements[1].points.as_ref().unwrap().len(), 2);
        ctrl.scene.clear_selection();
        ctrl.scene.selected_element_ids.insert(line_id);
        ctrl.pointer_down((200.0, 300.0), false, false, false);
        ctrl.pointer_moved((200.0, 250.0), false, false);
        ctrl.pointer_up();
        assert_eq!(ctrl.scene.elements[1].points.as_ref().unwrap().len(), 3);

        // Double-click segment (250, 275) between (200, 250) and (300, 300) inserts point 4
        ctrl.pointer_double_click((250.0, 275.0));
        assert_eq!(ctrl.scene.elements[1].points.as_ref().unwrap().len(), 4);

        // 7. Sharp default Arrow emits a crisp > end arrowhead aligned with last segment (and moves with end point)
        ctrl.active_tool = Tool::Arrow;
        ctrl.pointer_down((50.0, 400.0), false, false, false);
        ctrl.pointer_moved((200.0, 400.0), false, false);
        ctrl.pointer_up();
        let arrow_idx = ctrl.scene.elements.len() - 1;
        let sharp_arrow = &ctrl.scene.elements[arrow_idx];
        assert_eq!(sharp_arrow.roundness, None);
        assert_eq!(sharp_arrow.start_arrowhead, None);
        assert_eq!(sharp_arrow.end_arrowhead.as_deref(), Some("arrow"));
        let arrow_shapes = drawcraft_core::generate_element_shapes(sharp_arrow);
        let arrow_heads: Vec<_> = arrow_shapes
            .iter()
            .filter_map(|item| match item {
                drawcraft_core::GeneratedShapeItem::Rough {
                    drawable,
                    is_arrowhead: true,
                    ..
                } => Some(drawable),
                _ => None,
            })
            .collect();
        assert_eq!(
            arrow_heads.len(),
            1,
            "Sharp arrow must render 1 > arrowhead"
        );
        let head_ops = &arrow_heads[0].sets[0].ops;
        assert_eq!(
            head_ops.len(),
            3,
            "Arrowhead must be Move + 2 LineTo forming >"
        );
        assert!(
            matches!(head_ops[1], drawcraft_rough::Op::LineTo(tx, ty) if (tx - 150.0).abs() < 1e-6 && ty.abs() < 1e-6)
        );
    }

    #[test]
    fn curved_spline_passes_through_vertices_and_never_overshoots_or_loops() {
        let mut el = Element {
            kind: "line".to_string(),
            x: 0.0,
            y: 0.0,
            roundness: Some(drawcraft_core::Roundness {
                kind: drawcraft_core::RoundnessType::ProportionalRadius,
                value: None,
            }),
            points: Some(vec![
                [0.0, 0.0],
                [300.0, 0.0],
                [290.0, 20.0],
                [0.0, 40.0],
                [320.0, 60.0],
            ]),
            ..Default::default()
        };
        el.width = 320.0;
        el.height = 60.0;
        let segs = linear_element_segments(&el);
        let pts = el.points.as_ref().unwrap();
        assert_eq!(segs.len(), pts.len() - 1);
        for (i, seg) in segs.iter().enumerate() {
            match *seg {
                LinearSegment::Cubic { p1, c1, c2, p2 } => {
                    assert_eq!(p1, pts[i]);
                    assert_eq!(p2, pts[i + 1]);
                    let min_x = p1[0].min(p2[0]);
                    let max_x = p1[0].max(p2[0]);
                    let chord_dx = p2[0] - p1[0];
                    let chord_dy = p2[1] - p1[1];
                    let seg_len = chord_dx.hypot(chord_dy);
                    let mut prev_proj = 0.0;
                    for step in 0..=16 {
                        let t = step as f64 / 16.0;
                        let pt = drawcraft_core::linear_segment_point_at(seg, t);
                        let proj = ((pt[0] - p1[0]) * chord_dx + (pt[1] - p1[1]) * chord_dy)
                            / seg_len.max(1e-9);
                        assert!(
                            proj >= prev_proj - 1e-9 && proj <= seg_len + 1e-6,
                            "segment {i} t={t} regressed or overshot along chord: proj={proj}, prev={prev_proj}, seg_len={seg_len}"
                        );
                        prev_proj = proj;
                    }
                    // Verify midpoint handle lies strictly inside bounding chord slab (never shoots to infinity)
                    let mid = linear_segment_midpoint(seg);
                    assert!(
                        (mid[0] - 0.125 * (p1[0] + p2[0]) - 0.375 * (c1[0] + c2[0])).abs() < 1e-9
                    );
                    let _ = (min_x, max_x);
                }
                LinearSegment::Line { .. } => {
                    panic!("expected cubic segment for curved >=3pt line")
                }
            }
        }
    }

    #[test]
    fn arrow_head_direction_matches_end_tangent_for_all_orientations_and_multipoint() {
        let cases = [
            ("right", (100.0, 100.0), (260.0, 100.0), [1.0, 0.0]),
            ("left", (260.0, 100.0), (100.0, 100.0), [-1.0, 0.0]),
            (
                "down-right",
                (100.0, 100.0),
                (220.0, 220.0),
                [
                    std::f64::consts::FRAC_1_SQRT_2,
                    std::f64::consts::FRAC_1_SQRT_2,
                ],
            ),
            (
                "up-left",
                (220.0, 220.0),
                (100.0, 100.0),
                [
                    -std::f64::consts::FRAC_1_SQRT_2,
                    -std::f64::consts::FRAC_1_SQRT_2,
                ],
            ),
        ];

        for (name, start, end, dir) in cases {
            let mut ctrl = EditorController::new();
            ctrl.scene.camera.zoom = 1.0;
            ctrl.active_tool = Tool::Arrow;
            ctrl.pointer_down(start, false, false, false);
            ctrl.pointer_moved(end, false, false);
            ctrl.pointer_up();

            let arrow = &ctrl.scene.elements[0];
            let shapes = drawcraft_core::generate_element_shapes(arrow);
            let head = shapes
                .iter()
                .find_map(|item| match item {
                    drawcraft_core::GeneratedShapeItem::Rough {
                        drawable,
                        is_arrowhead: true,
                        ..
                    } => Some(drawable),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{name}: expected > arrowhead"));
            let ops = &head.sets[0].ops;
            assert_eq!(
                ops.len(),
                3,
                "{name}: arrowhead should have Move + 2 LineTo"
            );
            let (
                drawcraft_rough::Op::Move(x3, y3),
                drawcraft_rough::Op::LineTo(tx, ty),
                drawcraft_rough::Op::LineTo(x4, y4),
            ) = (ops[0], ops[1], ops[2])
            else {
                panic!("{name}: unexpected arrowhead ops: {ops:?}");
            };
            let pts = arrow.points.as_ref().unwrap();
            let last = pts.last().copied().unwrap();
            assert!(
                (tx - last[0]).abs() < 1e-6 && (ty - last[1]).abs() < 1e-6,
                "{name}: tip ({tx},{ty}) must equal end point {last:?}"
            );
            // Both wings must trail behind the tip (negative dot product with travel direction)
            let dot1 = (x3 - tx) * dir[0] + (y3 - ty) * dir[1];
            let dot2 = (x4 - tx) * dir[0] + (y4 - ty) * dir[1];
            assert!(
                dot1 < -5.0 && dot2 < -5.0,
                "{name}: wings must point backward: dot1={dot1}, dot2={dot2}"
            );
        }

        // Multi-point arrow finished via double-click must trim trailing duplicate point and keep arrowhead
        let mut ctrl = EditorController::new();
        ctrl.scene.camera.zoom = 1.0;
        ctrl.active_tool = Tool::Arrow;
        ctrl.pointer_down((50.0, 50.0), false, false, false);
        ctrl.pointer_up();
        ctrl.pointer_moved((150.0, 50.0), false, false);
        ctrl.pointer_down((150.0, 50.0), false, false, false);
        ctrl.pointer_up();
        ctrl.pointer_moved((220.0, 140.0), false, false);
        ctrl.pointer_down((220.0, 140.0), false, false, false);
        ctrl.pointer_double_click((220.0, 140.0));
        let mp_arrow = &ctrl.scene.elements[0];
        let pts = mp_arrow.points.as_ref().unwrap();
        assert_eq!(
            pts.len(),
            3,
            "double-click finish must trim trailing duplicate point: {pts:?}"
        );
        let has_head = drawcraft_core::generate_element_shapes(mp_arrow)
            .iter()
            .any(|item| {
                matches!(
                    item,
                    drawcraft_core::GeneratedShapeItem::Rough {
                        is_arrowhead: true,
                        ..
                    }
                )
            });
        assert!(
            has_head,
            "multi-point arrow finished by double-click must keep > arrowhead"
        );
    }

    #[test]
    fn midpoint_insertion_places_point_on_stroke_and_bumps_version() {
        let mut ctrl = EditorController::new();
        ctrl.scene.camera.zoom = 1.0;
        ctrl.active_tool = Tool::Line;
        ctrl.pointer_down((100.0, 100.0), false, false, false);
        ctrl.pointer_moved((300.0, 100.0), false, false);
        ctrl.pointer_up();
        let line_id = ctrl.scene.elements[0].id.clone();
        ctrl.scene.clear_selection();
        ctrl.scene.selected_element_ids.insert(line_id);

        let ver_before = (
            ctrl.scene.elements[0].version,
            ctrl.scene.elements[0].version_nonce,
        );
        // Click midpoint handle at (200, 100) without dragging
        ctrl.pointer_down((200.0, 100.0), false, false, false);
        ctrl.pointer_up();
        let el = &ctrl.scene.elements[0];
        let pts = el.points.as_ref().unwrap();
        assert_eq!(pts.len(), 3);
        assert!((el.x + pts[1][0] - 200.0).abs() < 1e-6);
        assert!((el.y + pts[1][1] - 100.0).abs() < 1e-6);
        assert_ne!(
            (el.version, el.version_nonce),
            ver_before,
            "clicking midpoint handle must bump element version so ShapeCache invalidates"
        );
    }
}
