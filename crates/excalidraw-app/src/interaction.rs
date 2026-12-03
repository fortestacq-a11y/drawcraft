use std::collections::HashMap;

use excalidraw_core::bounds::{
    get_element_absolute_coords, get_transform_handles, get_transform_handles_from_coords,
    hit_test_transform_handles, Bounds, TransformHandleDirection, TransformHandleType,
};
use excalidraw_core::groups::get_selected_group_for_element;
use excalidraw_core::transform::{
    get_perfect_element_size, resize_multiple_elements_from_pointer,
    resize_single_element_from_pointer, rotate_multiple_elements, rotate_single_element,
    OriginalElements,
};
use excalidraw_core::{
    Element, Roundness, RoundnessType, Scene, DEFAULT_ADAPTIVE_RADIUS,
    DEFAULT_TRANSFORM_HANDLE_SPACING,
};
use excalidraw_math::Point;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Selection,
    Hand,
    Rectangle,
    Diamond,
    Ellipse,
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

pub struct EditorController {
    pub scene: Scene,
    pub active_tool: Tool,
    pub tool_locked: bool,
    pub interaction: Interaction,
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

        let scene_pt = self.scene.camera.screen_to_scene(screen.0, screen.1);

        match self.active_tool {
            Tool::Hand => {}
            Tool::Selection => {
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
                                [el.x + el.width / 2.0, el.y + el.height / 2.0]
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

                    if ctrl {
                        // Deep-select into groups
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
        }
    }

    pub fn pointer_double_click(&mut self, screen: (f32, f32)) {
        if self.active_tool != Tool::Selection {
            return;
        }
        let scene_pt = self.scene.camera.screen_to_scene(screen.0, screen.1);
        if let Some(idx) = self.scene.hit_test_topmost(scene_pt) {
            let el = &self.scene.elements[idx];
            if !el.group_ids.is_empty() {
                // Dive one level into the outermost group (Excalidraw editGroupForSelectedElement)
                self.scene.editing_group_id = el.group_ids.first().cloned();
                self.scene.selected_group_ids.clear();
                self.scene.selected_element_ids.clear();
                self.scene.selected_element_ids.insert(el.id.clone());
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
            Interaction::Creating { index, origin, .. } => {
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
        }
    }

    pub fn pointer_up(&mut self) {
        let prev = std::mem::replace(&mut self.interaction, Interaction::None);
        if let Interaction::Creating { index, .. } = prev {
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
}
