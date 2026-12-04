//! Eraser hit-testing and session state ported from `packages/excalidraw/eraser/index.ts`.

use std::collections::HashSet;

use excalidraw_math::{
    line_segments_distance, point_rotate_rads, polygon_includes_point_non_zero, LineSegment, Point,
};

use crate::bounds::{
    do_bounds_intersect, element_center_point, get_element_bounds, get_element_line_segments,
    Bounds,
};
use crate::collision::{intersect_element_with_line_segment, is_point_in_element, should_test_inside};
use crate::element::Element;
use crate::groups::get_elements_in_group;
use crate::shape::get_freedraw_outline_points;
use crate::text::{
    get_bound_text_element, get_bound_text_element_id, get_bound_text_position_on_arrow,
};

pub const ELEMENT_READY_TO_ERASE_OPACITY: i64 = 20;

/// Port of `eraserTest` from `packages/excalidraw/eraser/index.ts`.
pub fn eraser_test(
    path_segment: LineSegment,
    element: &Element,
    all_elements: &[Element],
    zoom: f64,
) -> bool {
    let last_point = path_segment[1];
    let z = zoom.max(0.01);

    let threshold = if element.is_freedraw() {
        15.0
    } else {
        element.stroke_width / 2.0
    };
    let segment_bounds: Bounds = [
        path_segment[0][0].min(path_segment[1][0]) - threshold,
        path_segment[0][1].min(path_segment[1][1]) - threshold,
        path_segment[0][0].max(path_segment[1][0]) + threshold,
        path_segment[0][1].max(path_segment[1][1]) + threshold,
    ];
    let raw_bounds = get_element_bounds(element, false);
    let element_bounds: Bounds = [
        raw_bounds[0] - threshold,
        raw_bounds[1] - threshold,
        raw_bounds[2] + threshold,
        raw_bounds[3] + threshold,
    ];
    if !do_bounds_intersect(segment_bounds, element_bounds) {
        return false;
    }

    if should_test_inside(element) && is_point_in_element(last_point, element) {
        return true;
    }

    if element.is_freedraw() {
        let segs = get_element_line_segments(element, all_elements);
        let tolerance = 2.25_f64.max(5.0 / z);
        for seg in &segs {
            if line_segments_distance(*seg, path_segment) <= tolerance {
                return true;
            }
        }
        let outline = get_freedraw_outline_points(element);
        if !outline.is_empty() {
            let center = element_center_point(element);
            let poly: Vec<Point> = outline
                .iter()
                .map(|p| {
                    let gp = [element.x + p[0], element.y + p[1]];
                    if element.angle == 0.0 {
                        gp
                    } else {
                        point_rotate_rads(gp, center, element.angle)
                    }
                })
                .collect();
            if polygon_includes_point_non_zero(path_segment[0], &poly) {
                return true;
            }
        }
        return false;
    }

    if element.is_arrow() || (element.kind == "line" && element.polygon != Some(true)) {
        let tolerance = element.stroke_width.max((element.stroke_width * 2.0) / z);
        let segs = get_element_line_segments(element, all_elements);
        for seg in segs {
            if line_segments_distance(seg, path_segment) <= tolerance {
                return true;
            }
        }
        return false;
    }

    if !intersect_element_with_line_segment(element, path_segment, 0.0).is_empty() {
        return true;
    }

    if let Some(bt) = get_bound_text_element(element, all_elements) {
        let mut positioned = bt.clone();
        if element.is_arrow() {
            let [lx, ly] = get_bound_text_position_on_arrow(element, bt);
            positioned.x = lx;
            positioned.y = ly;
        }
        if !intersect_element_with_line_segment(&positioned, path_segment, 0.0).is_empty() {
            return true;
        }
    }

    false
}

#[derive(Clone, Debug, Default)]
pub struct EraserState {
    pub elements_to_erase: HashSet<String>,
    pub groups_to_erase: HashSet<String>,
    last_point: Option<Point>,
}

impl EraserState {
    pub fn start(&mut self, point: Point) {
        self.elements_to_erase.clear();
        self.groups_to_erase.clear();
        self.last_point = Some(point);
    }

    pub fn add_point(
        &mut self,
        point: Point,
        all_elements: &[Element],
        zoom: f64,
        restore: bool,
    ) {
        let Some(prev) = self.last_point else {
            self.last_point = Some(point);
            return;
        };
        if (prev[0] - point[0]).abs() < 1e-9 && (prev[1] - point[1]).abs() < 1e-9 {
            return;
        }
        let seg = [point, prev];
        self.last_point = Some(point);

        for element in all_elements {
            if element.is_deleted || element.locked {
                continue;
            }
            if restore && self.elements_to_erase.contains(&element.id) {
                if eraser_test(seg, element, all_elements, zoom) {
                    if let Some(shallowest) = element.group_ids.last() {
                        if self.groups_to_erase.remove(shallowest) {
                            for g_el in get_elements_in_group(all_elements, shallowest) {
                                self.elements_to_erase.remove(&g_el.id);
                            }
                        }
                    }
                    if let Some(cid) = &element.container_id {
                        self.elements_to_erase.remove(cid);
                    }
                    if let Some(bt_id) = get_bound_text_element_id(element) {
                        self.elements_to_erase.remove(bt_id);
                    }
                    self.elements_to_erase.remove(&element.id);
                }
            } else if !restore && !self.elements_to_erase.contains(&element.id) {
                if eraser_test(seg, element, all_elements, zoom) {
                    if let Some(shallowest) = element.group_ids.last() {
                        if self.groups_to_erase.insert(shallowest.clone()) {
                            for g_el in get_elements_in_group(all_elements, shallowest) {
                                self.elements_to_erase.insert(g_el.id.clone());
                            }
                        }
                    }
                    if let Some(bt_id) = get_bound_text_element_id(element) {
                        self.elements_to_erase.insert(bt_id.to_string());
                    }
                    if let Some(cid) = &element.container_id {
                        self.elements_to_erase.insert(cid.clone());
                    }
                    self.elements_to_erase.insert(element.id.clone());
                }
            }
        }
    }

    pub fn clear(&mut self) {
        self.elements_to_erase.clear();
        self.groups_to_erase.clear();
        self.last_point = None;
    }
}
