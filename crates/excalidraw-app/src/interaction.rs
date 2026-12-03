use std::collections::HashMap;
use std::f64::consts::PI;

use excalidraw_core::bounds::{
    element_center_point, get_element_absolute_coords, get_transform_handles,
    get_transform_handles_from_coords, hit_test_transform_handles, Bounds,
    TransformHandleDirection, TransformHandleType,
};
use excalidraw_core::groups::get_selected_group_for_element;
use excalidraw_core::transform::{
    get_perfect_element_size, resize_multiple_elements_from_pointer,
    resize_single_element_from_pointer, rotate_multiple_elements, rotate_single_element,
    OriginalElements,
};
use excalidraw_core::{
    get_line_height, measure_text, BinaryFileData, Element, Roundness, RoundnessType, Scene,
    DEFAULT_ADAPTIVE_RADIUS, DEFAULT_FONT_FAMILY, DEFAULT_FONT_SIZE, DEFAULT_TRANSFORM_HANDLE_SPACING,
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
    pub interaction: Interaction,
    pub editing_text: Option<EditingTextState>,
    pub editing_linear_id: Option<String>,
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
            interaction: Interaction::None,
            editing_text: None,
            editing_linear_id: None,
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

    pub fn update_text_edit(&mut self, text: String) {
        let Some(state) = self.editing_text.as_mut() else {
            return;
        };
        state.buffer = text.clone();
        let target_id = state.element_id.clone();
        let now = now_ms();
        let nonce = self.scene.next_nonce();
        if let Some(el) = self.scene.elements.iter_mut().find(|e| e.id == target_id) {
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
    }

    pub fn commit_text_edit(&mut self) {
        let Some(state) = self.editing_text.take() else {
            return;
        };
        let is_empty = state.buffer.trim().is_empty();
        if is_empty {
            if let Some(pos) = self
                .scene
                .elements
                .iter()
                .position(|e| e.id == state.element_id)
            {
                self.scene.elements.remove(pos);
                self.scene.selected_element_ids.remove(&state.element_id);
                self.scene.bump_static_revision();
            }
        } else {
            let now = now_ms();
            let nonce = self.scene.next_nonce();
            if let Some(el) = self
                .scene
                .elements
                .iter_mut()
                .find(|e| e.id == state.element_id)
            {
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
        }
        if !self.tool_locked {
            self.active_tool = Tool::Selection;
        }
    }

    pub fn finish_linear_creation(&mut self) {
        let prev = std::mem::replace(&mut self.interaction, Interaction::None);
        if let Interaction::CreatingLinear { index, .. } = prev {
            let mut remove = false;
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
            }
            self.scene.bump_static_revision();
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
                    self.interaction = Interaction::DraggingLinearPoint {
                        index: idx,
                        point_idx: pi,
                    };
                    return;
                }

                if let Some(handle) = self.hit_transform_handle(scene_pt) {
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
                let kind = match self.active_tool {
                    Tool::Rectangle => "rectangle",
                    Tool::Diamond => "diamond",
                    Tool::Ellipse => "ellipse",
                    _ => unreachable!(),
                };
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
                    x: scene_pt[0],
                    y: scene_pt[1],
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
                self.interaction = Interaction::Creating {
                    index,
                    origin: scene_pt,
                };
            }
            Tool::Arrow | Tool::Line => {
                let is_arrow = self.active_tool == Tool::Arrow;
                let now = now_ms();
                let el = Element {
                    id: random_id(),
                    kind: if is_arrow { "arrow" } else { "line" }.to_string(),
                    x: scene_pt[0],
                    y: scene_pt[1],
                    seed: random_seed(),
                    roundness: Some(Roundness {
                        kind: RoundnessType::ProportionalRadius,
                        value: None,
                    }),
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
                self.scene.elements.push(el);
                let index = self.scene.elements.len() - 1;
                self.scene.clear_selection();
                self.scene
                    .selected_element_ids
                    .insert(self.scene.elements[index].id.clone());
                self.scene.bump_static_revision();
                self.interaction = Interaction::CreatingLinear {
                    index,
                    origin: scene_pt,
                    multi_point: false,
                    has_dragged: false,
                };
            }
            Tool::Freedraw => {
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
                if let Some(idx) = self.scene.hit_test_topmost(scene_pt) {
                    let hit = self.scene.elements[idx].clone();
                    if hit.is_text() {
                        self.scene.clear_selection();
                        self.scene.selected_element_ids.insert(hit.id.clone());
                        self.editing_text = Some(EditingTextState {
                            element_id: hit.id,
                            buffer: hit.text.unwrap_or_default(),
                        });
                        return;
                    }
                }
                let now = now_ms();
                let id = random_id();
                let lh = get_line_height(DEFAULT_FONT_FAMILY);
                let (mw, mh) = measure_text(" ", DEFAULT_FONT_FAMILY, DEFAULT_FONT_SIZE, lh);
                let el = Element {
                    id: id.clone(),
                    kind: "text".to_string(),
                    x: scene_pt[0],
                    y: scene_pt[1],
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
        if let Some(idx) = self.scene.hit_test_topmost(scene_pt) {
            let el = self.scene.elements[idx].clone();
            if el.is_text() {
                self.scene.clear_selection();
                self.scene.selected_element_ids.insert(el.id.clone());
                self.editing_text = Some(EditingTextState {
                    element_id: el.id,
                    buffer: el.text.unwrap_or_default(),
                });
            } else if el.is_linear() && !el.is_elbow_arrow() {
                self.scene.clear_selection();
                self.scene.selected_element_ids.insert(el.id.clone());
                self.editing_linear_id = Some(el.id);
            } else if !el.group_ids.is_empty() {
                self.scene.editing_group_id = el.group_ids.first().cloned();
                self.scene.selected_group_ids.clear();
                self.scene.selected_element_ids.clear();
                self.scene.selected_element_ids.insert(el.id);
            }
        }
    }

    pub fn pointer_moved(&mut self, screen: (f32, f32), shift: bool, alt: bool) {
        let scene_pt = self.scene.camera.screen_to_scene(screen.0, screen.1);
        let now = now_ms();
        match &mut self.interaction {
            Interaction::None => {}
            Interaction::Panning {
                origin_screen,
                origin_scroll,
            } => {
                self.scene.camera.scroll_x =
                    origin_scroll.0 + (screen.0 - origin_screen.0) as f64 / self.scene.camera.zoom;
                self.scene.camera.scroll_y =
                    origin_scroll.1 + (screen.1 - origin_screen.1) as f64 / self.scene.camera.zoom;
            }
            Interaction::Marquee { origin, current } => {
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
                let mut nonce = self.scene.next_nonce();
                for el in &mut self.scene.elements {
                    if let Some(&(ox, oy)) = original.get(&el.id) {
                        if !el.locked {
                            el.x = ox + dx;
                            el.y = oy + dy;
                            nonce = nonce.wrapping_mul(48271).max(1);
                            el.bump_version(nonce & 0x7FFF_FFFF, now);
                        }
                    }
                }
                self.scene.bump_static_revision();
            }
            Interaction::Resizing {
                dir,
                original,
                selected_ids,
            } => {
                let mut nonce_val = self.scene.next_nonce();
                let mut gen = || {
                    nonce_val = nonce_val.wrapping_mul(48271).max(1);
                    nonce_val & 0x7FFF_FFFF
                };
                if selected_ids.len() == 1 {
                    let id = &selected_ids[0];
                    if let (Some(el), Some(orig)) = (
                        self.scene.elements.iter_mut().find(|e| &e.id == id),
                        original.get(id),
                    ) {
                        resize_single_element_from_pointer(
                            el,
                            orig,
                            *dir,
                            scene_pt[0],
                            scene_pt[1],
                            shift,
                            alt,
                            &mut gen,
                            now,
                        );
                    }
                } else {
                    resize_multiple_elements_from_pointer(
                        &mut self.scene.elements,
                        original,
                        selected_ids,
                        *dir,
                        scene_pt[0],
                        scene_pt[1],
                        shift,
                        alt,
                        &mut gen,
                        now,
                    );
                }
                self.scene.bump_static_revision();
            }
            Interaction::Rotating {
                center,
                original,
                selected_ids,
            } => {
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
                self.scene.bump_static_revision();
            }
            Interaction::Creating { index, origin } => {
                let mut w = scene_pt[0] - origin[0];
                let mut h = scene_pt[1] - origin[1];
                if shift {
                    let (ph, pw) = get_perfect_element_size(h, w);
                    w = pw;
                    h = ph;
                }
                let mut nx = if w < 0.0 { origin[0] + w } else { origin[0] };
                let mut ny = if h < 0.0 { origin[1] + h } else { origin[1] };
                let mut abs_w = w.abs();
                let mut abs_h = h.abs();
                if alt {
                    abs_w *= 2.0;
                    abs_h *= 2.0;
                    nx = origin[0] - abs_w / 2.0;
                    ny = origin[1] - abs_h / 2.0;
                }
                let nonce = self.scene.next_nonce();
                if let Some(el) = self.scene.elements.get_mut(*index) {
                    el.x = nx;
                    el.y = ny;
                    el.width = abs_w;
                    el.height = abs_h;
                    el.bump_version(nonce, now);
                }
                self.scene.bump_static_revision();
            }
            Interaction::CreatingLinear {
                index,
                origin,
                has_dragged,
                ..
            } => {
                if (scene_pt[0] - origin[0]).hypot(scene_pt[1] - origin[1]) > 4.0 {
                    *has_dragged = true;
                }
                let nonce = self.scene.next_nonce();
                if let Some(el) = self.scene.elements.get_mut(*index) {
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
                let nonce = self.scene.next_nonce();
                if let Some(el) = self.scene.elements.get_mut(*index) {
                    let center = element_center_point(el);
                    let unrotated = point_rotate_rads(scene_pt, center, -el.angle);
                    let mut rel = [unrotated[0] - el.x, unrotated[1] - el.y];
                    if shift {
                        if let Some(pts) = el.points.as_deref() {
                            if let Some(&prev) = (*point_idx)
                                .checked_sub(1)
                                .and_then(|i| pts.get(i))
                                .or_else(|| pts.get(*point_idx + 1))
                            {
                                rel = snap_angle_point(prev, rel);
                            }
                        }
                    }
                    if let Some(pts) = el.points.as_mut() {
                        if let Some(slot) = pts.get_mut(*point_idx) {
                            *slot = rel;
                        }
                    }
                    normalize_linear_anchor(el);
                    el.bump_version(nonce, now);
                    self.scene.bump_static_revision();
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
            self.interaction = Interaction::CreatingLinear {
                index,
                origin,
                multi_point: true,
                has_dragged: false,
            };
            return;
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
                }
                self.scene.bump_static_revision();
                if !self.tool_locked {
                    self.active_tool = Tool::Selection;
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
}
