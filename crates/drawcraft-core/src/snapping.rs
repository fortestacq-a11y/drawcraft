use std::collections::{HashMap, HashSet};

use drawcraft_math::{
    point_rotate_rads, range_inclusive, range_intersection, ranges_overlap,
    rectangle_intersect_rectangle, Point,
};
use serde::{Deserialize, Serialize};

use crate::bounds::{
    get_common_bounds, get_element_absolute_coords, get_element_bounds, Bounds,
    TransformHandleDirection,
};
use crate::element::Element;
use crate::text::get_bound_text_element;

pub const SNAP_DISTANCE: f64 = 8.0;

#[inline]
pub fn get_snap_distance(zoom: f64) -> f64 {
    SNAP_DISTANCE / zoom.max(1e-6)
}

#[inline]
fn round6(x: f64) -> f64 {
    const FACTOR: f64 = 1_000_000.0;
    let r = (x * FACTOR + 0.5).floor() / FACTOR;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// Port of `getGridPoint` from `packages/common/src/points.ts`.
#[inline]
pub fn get_grid_point(x: f64, y: f64, grid_size: Option<i64>) -> Point {
    match grid_size {
        Some(gs) if gs > 0 => {
            let g = gs as f64;
            [(x / g).round() * g, (y / g).round() * g]
        }
        _ => [x, y],
    }
}

/// Port of `isSnappingEnabled` for DrawCraft snapping.
#[inline]
pub fn is_snapping_enabled(
    objects_snap_mode_enabled: bool,
    ctrl_or_cmd: bool,
    grid_mode_enabled: bool,
    selected_elements: &[&Element],
) -> bool {
    let _ = selected_elements;
    (objects_snap_mode_enabled && !ctrl_or_cmd)
        || (!objects_snap_mode_enabled && ctrl_or_cmd && !grid_mode_enabled)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SnapDirection {
    Horizontal,
    Vertical,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SnapLine {
    Points {
        points: Vec<Point>,
    },
    Gap {
        direction: SnapDirection,
        points: [Point; 2],
    },
    Pointer {
        points: [Point; 2],
        direction: SnapDirection,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapResult {
    pub snap_offset: [f64; 2],
    pub snap_lines: Vec<SnapLine>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PointerSnapResult {
    pub origin_offset: [f64; 2],
    pub snap_lines: Vec<SnapLine>,
}

#[derive(Clone, Debug)]
struct Gap {
    start_bounds: Bounds,
    end_bounds: Bounds,
    start_side: [Point; 2],
    end_side: [Point; 2],
    overlap: [f64; 2],
    length: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GapDirection {
    CenterHorizontal,
    CenterVertical,
    SideLeft,
    SideRight,
    SideTop,
    SideBottom,
}

#[derive(Clone, Debug)]
enum Snap {
    Point {
        points: [Point; 2],
        offset: f64,
    },
    Gap {
        direction: GapDirection,
        gap: Gap,
        offset: f64,
    },
}

impl Snap {
    fn offset(&self) -> f64 {
        match self {
            Snap::Point { offset, .. } | Snap::Gap { offset, .. } => *offset,
        }
    }
}

#[inline]
fn are_roughly_equal(a: f64, b: f64, precision: f64) -> bool {
    (a - b).abs() <= precision
}

/// Port of `getMaximumGroups` from `packages/element/src/groups.ts`.
pub fn get_maximum_groups<'a>(
    elements: &[&'a Element],
    all_elements: &'a [Element],
) -> Vec<Vec<&'a Element>> {
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, Vec<&'a Element>> = HashMap::new();
    for &el in elements {
        let group_id = el
            .group_ids
            .last()
            .cloned()
            .unwrap_or_else(|| el.id.clone());
        let entry = map.entry(group_id.clone()).or_insert_with(|| {
            order.push(group_id);
            Vec::new()
        });
        if let Some(bt) = get_bound_text_element(el, all_elements) {
            entry.push(bt);
        }
        entry.push(el);
    }
    order.into_iter().filter_map(|k| map.remove(&k)).collect()
}

/// Filters non-deleted, non-selected elements (optionally within `visible_bounds`).
pub fn get_reference_elements<'a>(
    all_elements: &'a [Element],
    selected_ids: &[String],
    visible_bounds: Option<Bounds>,
) -> Vec<&'a Element> {
    let sel_set: HashSet<&str> = selected_ids.iter().map(String::as_str).collect();
    all_elements
        .iter()
        .filter(|el| {
            if el.is_deleted || sel_set.contains(el.id.as_str()) {
                return false;
            }
            if let Some(vb) = visible_bounds {
                let b = get_element_bounds(el, false);
                rectangle_intersect_rectangle(
                    [[b[0], b[1]], [b[2], b[3]]],
                    [[vb[0], vb[1]], [vb[2], vb[3]]],
                )
            } else {
                true
            }
        })
        .collect()
}

/// Port of `getElementsCorners` for DrawCraft snapping.
pub fn get_elements_corners(
    elements: &[&Element],
    omit_center: bool,
    bounding_box_corners: bool,
    drag_offset: Point,
) -> Vec<Point> {
    let mut result = Vec::new();
    if elements.len() == 1 {
        let element = elements[0];
        let [mut x1, mut y1, mut x2, mut y2, mut cx, mut cy] = get_element_absolute_coords(element);
        x1 += drag_offset[0];
        x2 += drag_offset[0];
        cx += drag_offset[0];
        y1 += drag_offset[1];
        y2 += drag_offset[1];
        cy += drag_offset[1];

        let half_w = (x2 - x1) / 2.0;
        let half_h = (y2 - y1) / 2.0;

        if element.kind == "triangle" && !bounding_box_corners {
            result.push(point_rotate_rads(
                [x1 + half_w, y1],
                [cx, cy],
                element.angle,
            ));
            result.push(point_rotate_rads([x2, y2], [cx, cy], element.angle));
            result.push(point_rotate_rads([x1, y2], [cx, cy], element.angle));
            if !omit_center {
                result.push([cx, cy]);
            }
        } else if (element.kind == "diamond" || element.kind == "ellipse") && !bounding_box_corners
        {
            result.push(point_rotate_rads(
                [x1, y1 + half_h],
                [cx, cy],
                element.angle,
            ));
            result.push(point_rotate_rads(
                [x1 + half_w, y1],
                [cx, cy],
                element.angle,
            ));
            result.push(point_rotate_rads(
                [x2, y1 + half_h],
                [cx, cy],
                element.angle,
            ));
            result.push(point_rotate_rads(
                [x1 + half_w, y2],
                [cx, cy],
                element.angle,
            ));
            if !omit_center {
                result.push([cx, cy]);
            }
        } else {
            result.push(point_rotate_rads([x1, y1], [cx, cy], element.angle));
            result.push(point_rotate_rads([x2, y1], [cx, cy], element.angle));
            result.push(point_rotate_rads([x1, y2], [cx, cy], element.angle));
            result.push(point_rotate_rads([x2, y2], [cx, cy], element.angle));
            if !omit_center {
                result.push([cx, cy]);
            }
        }
    } else if elements.len() > 1 {
        if let Some([mut min_x, mut min_y, mut max_x, mut max_y]) =
            get_common_bounds(elements.iter().copied())
        {
            min_x += drag_offset[0];
            max_x += drag_offset[0];
            min_y += drag_offset[1];
            max_y += drag_offset[1];
            let width = max_x - min_x;
            let height = max_y - min_y;
            result.push([min_x, min_y]);
            result.push([max_x, min_y]);
            result.push([min_x, max_y]);
            result.push([max_x, max_y]);
            if !omit_center {
                result.push([min_x + width / 2.0, min_y + height / 2.0]);
            }
        }
    }

    result
        .into_iter()
        .map(|p| [round6(p[0]), round6(p[1])])
        .collect()
}

fn is_standalone_bound_text(group: &[&Element]) -> bool {
    group.len() == 1 && group[0].is_text() && group[0].container_id.is_some()
}

pub fn get_reference_snap_points(
    reference_elements: &[&Element],
    all_elements: &[Element],
) -> Vec<Point> {
    get_maximum_groups(reference_elements, all_elements)
        .into_iter()
        .filter(|g| !is_standalone_bound_text(g))
        .flat_map(|g| get_elements_corners(&g, false, false, [0.0, 0.0]))
        .collect()
}

fn compute_visible_gaps(
    reference_elements: &[&Element],
    all_elements: &[Element],
) -> (Vec<Gap>, Vec<Gap>) {
    let mut reference_bounds: Vec<Bounds> = get_maximum_groups(reference_elements, all_elements)
        .into_iter()
        .filter(|g| !is_standalone_bound_text(g))
        .filter_map(|g| {
            get_common_bounds(g).map(|b| [round6(b[0]), round6(b[1]), round6(b[2]), round6(b[3])])
        })
        .collect();

    let mut horiz_sorted = reference_bounds.clone();
    horiz_sorted.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
    let mut horizontal_gaps = Vec::new();
    for i in 0..horiz_sorted.len() {
        let sb = horiz_sorted[i];
        for &eb in &horiz_sorted[i + 1..] {
            let [_, start_min_y, start_max_x, start_max_y] = sb;
            let [end_min_x, end_min_y, _, end_max_y] = eb;
            let r1 = range_inclusive(start_min_y, start_max_y);
            let r2 = range_inclusive(end_min_y, end_max_y);
            if start_max_x < end_min_x && ranges_overlap(r1, r2) {
                if let Some(overlap) = range_intersection(r1, r2) {
                    horizontal_gaps.push(Gap {
                        start_bounds: sb,
                        end_bounds: eb,
                        start_side: [[start_max_x, start_min_y], [start_max_x, start_max_y]],
                        end_side: [[end_min_x, end_min_y], [end_min_x, end_max_y]],
                        length: end_min_x - start_max_x,
                        overlap,
                    });
                }
            }
        }
    }

    reference_bounds.sort_by(|a, b| a[1].partial_cmp(&b[1]).unwrap_or(std::cmp::Ordering::Equal));
    let mut vertical_gaps = Vec::new();
    for i in 0..reference_bounds.len() {
        let sb = reference_bounds[i];
        for &eb in &reference_bounds[i + 1..] {
            let [start_min_x, _, start_max_x, start_max_y] = sb;
            let [end_min_x, end_min_y, end_max_x, _] = eb;
            let r1 = range_inclusive(start_min_x, start_max_x);
            let r2 = range_inclusive(end_min_x, end_max_x);
            if start_max_y < end_min_y && ranges_overlap(r1, r2) {
                if let Some(overlap) = range_intersection(r1, r2) {
                    vertical_gaps.push(Gap {
                        start_bounds: sb,
                        end_bounds: eb,
                        start_side: [[start_min_x, start_max_y], [start_max_x, start_max_y]],
                        end_side: [[end_min_x, end_min_y], [end_max_x, end_min_y]],
                        length: end_min_y - start_max_y,
                        overlap,
                    });
                }
            }
        }
    }

    (horizontal_gaps, vertical_gaps)
}

fn collect_point_snaps(
    selection_snap_points: &[Point],
    reference_snap_points: &[Point],
    nearest_x: &mut Vec<Snap>,
    nearest_y: &mut Vec<Snap>,
    min_offset: &mut [f64; 2],
) {
    for &this_pt in selection_snap_points {
        for &other_pt in reference_snap_points {
            let ox = other_pt[0] - this_pt[0];
            let oy = other_pt[1] - this_pt[1];

            if ox.abs() <= min_offset[0] {
                if ox.abs() < min_offset[0] {
                    nearest_x.clear();
                }
                nearest_x.push(Snap::Point {
                    points: [this_pt, other_pt],
                    offset: ox,
                });
                min_offset[0] = ox.abs();
            }

            if oy.abs() <= min_offset[1] {
                if oy.abs() < min_offset[1] {
                    nearest_y.clear();
                }
                nearest_y.push(Snap::Point {
                    points: [this_pt, other_pt],
                    offset: oy,
                });
                min_offset[1] = oy.abs();
            }
        }
    }
}

fn collect_gap_snaps(
    selected_elements: &[&Element],
    drag_offset: Point,
    horizontal_gaps: &[Gap],
    vertical_gaps: &[Gap],
    nearest_x: &mut Vec<Snap>,
    nearest_y: &mut Vec<Snap>,
    min_offset: &mut [f64; 2],
) {
    let Some(raw) = get_common_bounds(selected_elements.iter().copied()) else {
        return;
    };
    let min_x = round6(raw[0] + drag_offset[0]);
    let min_y = round6(raw[1] + drag_offset[1]);
    let max_x = round6(raw[2] + drag_offset[0]);
    let max_y = round6(raw[3] + drag_offset[1]);
    let center_x = (min_x + max_x) / 2.0;
    let center_y = (min_y + max_y) / 2.0;

    for gap in horizontal_gaps {
        if !ranges_overlap(range_inclusive(min_y, max_y), gap.overlap) {
            continue;
        }
        let gap_mid_x = gap.start_side[0][0] + gap.length / 2.0;
        let center_offset = round6(gap_mid_x - center_x);
        if gap.length > max_x - min_x && center_offset.abs() <= min_offset[0] {
            if center_offset.abs() < min_offset[0] {
                nearest_x.clear();
            }
            min_offset[0] = center_offset.abs();
            nearest_x.push(Snap::Gap {
                direction: GapDirection::CenterHorizontal,
                gap: gap.clone(),
                offset: center_offset,
            });
            continue;
        }

        let end_max_x = gap.end_bounds[2];
        let side_offset_right = round6(gap.length - (min_x - end_max_x));
        if side_offset_right.abs() <= min_offset[0] {
            if side_offset_right.abs() < min_offset[0] {
                nearest_x.clear();
            }
            min_offset[0] = side_offset_right.abs();
            nearest_x.push(Snap::Gap {
                direction: GapDirection::SideRight,
                gap: gap.clone(),
                offset: side_offset_right,
            });
            continue;
        }

        let start_min_x = gap.start_bounds[0];
        let side_offset_left = round6((start_min_x - max_x) - gap.length);
        if side_offset_left.abs() <= min_offset[0] {
            if side_offset_left.abs() < min_offset[0] {
                nearest_x.clear();
            }
            min_offset[0] = side_offset_left.abs();
            nearest_x.push(Snap::Gap {
                direction: GapDirection::SideLeft,
                gap: gap.clone(),
                offset: side_offset_left,
            });
            continue;
        }
    }

    for gap in vertical_gaps {
        if !ranges_overlap(range_inclusive(min_x, max_x), gap.overlap) {
            continue;
        }
        let gap_mid_y = gap.start_side[0][1] + gap.length / 2.0;
        let center_offset = round6(gap_mid_y - center_y);
        if gap.length > max_y - min_y && center_offset.abs() <= min_offset[1] {
            if center_offset.abs() < min_offset[1] {
                nearest_y.clear();
            }
            min_offset[1] = center_offset.abs();
            nearest_y.push(Snap::Gap {
                direction: GapDirection::CenterVertical,
                gap: gap.clone(),
                offset: center_offset,
            });
            continue;
        }

        let start_min_y = gap.start_bounds[1];
        let side_offset_top = round6((start_min_y - max_y) - gap.length);
        if side_offset_top.abs() <= min_offset[1] {
            if side_offset_top.abs() < min_offset[1] {
                nearest_y.clear();
            }
            min_offset[1] = side_offset_top.abs();
            nearest_y.push(Snap::Gap {
                direction: GapDirection::SideTop,
                gap: gap.clone(),
                offset: side_offset_top,
            });
            continue;
        }

        let end_max_y = gap.end_bounds[3];
        let dist_end_y = round6(min_y - end_max_y);
        let side_offset_bottom = gap.length - dist_end_y;
        if side_offset_bottom.abs() <= min_offset[1] {
            if side_offset_bottom.abs() < min_offset[1] {
                nearest_y.clear();
            }
            min_offset[1] = side_offset_bottom.abs();
            nearest_y.push(Snap::Gap {
                direction: GapDirection::SideBottom,
                gap: gap.clone(),
                offset: side_offset_bottom,
            });
            continue;
        }
    }
}

fn fmt_key(v: f64) -> String {
    let r = round6(v);
    format!("{r:.6}")
}

fn dedupe_points(points: Vec<Point>) -> Vec<Point> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in points {
        let key = (p[0].to_bits(), p[1].to_bits());
        if seen.insert(key) {
            out.push(p);
        }
    }
    out
}

fn create_point_snap_lines(nearest_x: &[Snap], nearest_y: &[Snap]) -> Vec<SnapLine> {
    let mut x_order: Vec<(String, f64)> = Vec::new();
    let mut x_map: HashMap<String, Vec<Point>> = HashMap::new();
    for s in nearest_x {
        if let Snap::Point { points, .. } = s {
            let kx_val = round6(points[0][0]);
            let key = fmt_key(kx_val);
            let entry = x_map.entry(key.clone()).or_insert_with(|| {
                x_order.push((key, kx_val));
                Vec::new()
            });
            entry.push([round6(points[0][0]), round6(points[0][1])]);
            entry.push([round6(points[1][0]), round6(points[1][1])]);
        }
    }

    let mut y_order: Vec<(String, f64)> = Vec::new();
    let mut y_map: HashMap<String, Vec<Point>> = HashMap::new();
    for s in nearest_y {
        if let Snap::Point { points, .. } = s {
            let ky_val = round6(points[0][1]);
            let key = fmt_key(ky_val);
            let entry = y_map.entry(key.clone()).or_insert_with(|| {
                y_order.push((key, ky_val));
                Vec::new()
            });
            entry.push([round6(points[0][0]), round6(points[0][1])]);
            entry.push([round6(points[1][0]), round6(points[1][1])]);
        }
    }

    let mut lines = Vec::new();
    for (k, x_val) in x_order {
        if let Some(pts) = x_map.remove(&k) {
            let mut mapped: Vec<Point> = pts.into_iter().map(|p| [x_val, p[1]]).collect();
            mapped.sort_by(|a, b| a[1].partial_cmp(&b[1]).unwrap_or(std::cmp::Ordering::Equal));
            lines.push(SnapLine::Points {
                points: dedupe_points(mapped),
            });
        }
    }
    for (k, y_val) in y_order {
        if let Some(pts) = y_map.remove(&k) {
            let mut mapped: Vec<Point> = pts.into_iter().map(|p| [p[0], y_val]).collect();
            mapped.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
            lines.push(SnapLine::Points {
                points: dedupe_points(mapped),
            });
        }
    }
    lines
}

fn create_gap_snap_lines(
    selected_elements: &[&Element],
    drag_offset: Point,
    snaps: &[&Snap],
) -> Vec<SnapLine> {
    let Some([b0, b1, b2, b3]) = get_common_bounds(selected_elements.iter().copied()) else {
        return Vec::new();
    };
    let min_x = b0 + drag_offset[0];
    let min_y = b1 + drag_offset[1];
    let max_x = b2 + drag_offset[0];
    let max_y = b3 + drag_offset[1];

    let mut raw_lines: Vec<SnapLine> = Vec::new();
    for s in snaps {
        let Snap::Gap { direction, gap, .. } = s else {
            continue;
        };
        let [start_min_x, start_min_y, start_max_x, start_max_y] = gap.start_bounds;
        let [end_min_x, end_min_y, end_max_x, end_max_y] = gap.end_bounds;
        let vert_inter = range_intersection(range_inclusive(min_y, max_y), gap.overlap);
        let horiz_inter = range_intersection(range_inclusive(min_x, max_x), gap.overlap);

        match direction {
            GapDirection::CenterHorizontal => {
                if let Some(vi) = vert_inter {
                    let y = (vi[0] + vi[1]) / 2.0;
                    raw_lines.push(SnapLine::Gap {
                        direction: SnapDirection::Horizontal,
                        points: [[gap.start_side[0][0], y], [min_x, y]],
                    });
                    raw_lines.push(SnapLine::Gap {
                        direction: SnapDirection::Horizontal,
                        points: [[max_x, y], [gap.end_side[0][0], y]],
                    });
                }
            }
            GapDirection::CenterVertical => {
                if let Some(hi) = horiz_inter {
                    let x = (hi[0] + hi[1]) / 2.0;
                    raw_lines.push(SnapLine::Gap {
                        direction: SnapDirection::Vertical,
                        points: [[x, gap.start_side[0][1]], [x, min_y]],
                    });
                    raw_lines.push(SnapLine::Gap {
                        direction: SnapDirection::Vertical,
                        points: [[x, max_y], [x, gap.end_side[0][1]]],
                    });
                }
            }
            GapDirection::SideRight => {
                if let Some(vi) = vert_inter {
                    let y = (vi[0] + vi[1]) / 2.0;
                    raw_lines.push(SnapLine::Gap {
                        direction: SnapDirection::Horizontal,
                        points: [[start_max_x, y], [end_min_x, y]],
                    });
                    raw_lines.push(SnapLine::Gap {
                        direction: SnapDirection::Horizontal,
                        points: [[end_max_x, y], [min_x, y]],
                    });
                }
            }
            GapDirection::SideLeft => {
                if let Some(vi) = vert_inter {
                    let y = (vi[0] + vi[1]) / 2.0;
                    raw_lines.push(SnapLine::Gap {
                        direction: SnapDirection::Horizontal,
                        points: [[max_x, y], [start_min_x, y]],
                    });
                    raw_lines.push(SnapLine::Gap {
                        direction: SnapDirection::Horizontal,
                        points: [[start_max_x, y], [end_min_x, y]],
                    });
                }
            }
            GapDirection::SideTop => {
                if let Some(hi) = horiz_inter {
                    let x = (hi[0] + hi[1]) / 2.0;
                    raw_lines.push(SnapLine::Gap {
                        direction: SnapDirection::Vertical,
                        points: [[x, max_y], [x, start_min_y]],
                    });
                    raw_lines.push(SnapLine::Gap {
                        direction: SnapDirection::Vertical,
                        points: [[x, start_max_y], [x, end_min_y]],
                    });
                }
            }
            GapDirection::SideBottom => {
                if let Some(hi) = horiz_inter {
                    let x = (hi[0] + hi[1]) / 2.0;
                    raw_lines.push(SnapLine::Gap {
                        direction: SnapDirection::Vertical,
                        points: [[x, start_max_y], [x, end_min_y]],
                    });
                    raw_lines.push(SnapLine::Gap {
                        direction: SnapDirection::Vertical,
                        points: [[x, end_max_y], [x, min_y]],
                    });
                }
            }
        }
    }

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for line in raw_lines {
        if let SnapLine::Gap { direction, points } = line {
            let rounded = [
                [round6(points[0][0]), round6(points[0][1])],
                [round6(points[1][0]), round6(points[1][1])],
            ];
            let key = (
                rounded[0][0].to_bits(),
                rounded[0][1].to_bits(),
                rounded[1][0].to_bits(),
                rounded[1][1].to_bits(),
            );
            if seen.insert(key) {
                out.push(SnapLine::Gap {
                    direction,
                    points: rounded,
                });
            }
        }
    }
    out
}

/// Port of `snapDraggedElements` for DrawCraft snapping.
pub fn snap_dragged_elements(
    all_elements: &[Element],
    selected_elements: &[&Element],
    drag_offset: Point,
    zoom: f64,
    snapping_enabled: bool,
    visible_bounds: Option<Bounds>,
) -> SnapResult {
    if !snapping_enabled || selected_elements.is_empty() {
        return SnapResult::default();
    }
    let selected_ids: Vec<String> = selected_elements.iter().map(|e| e.id.clone()).collect();
    let reference_elements = get_reference_elements(all_elements, &selected_ids, visible_bounds);
    let reference_snap_points = get_reference_snap_points(&reference_elements, all_elements);
    let (horizontal_gaps, vertical_gaps) = compute_visible_gaps(&reference_elements, all_elements);

    let drag_offset = [round6(drag_offset[0]), round6(drag_offset[1])];
    let snap_dist = get_snap_distance(zoom);
    let mut min_offset = [snap_dist, snap_dist];
    let mut nearest_x = Vec::new();
    let mut nearest_y = Vec::new();

    let sel_pts = get_elements_corners(selected_elements, false, false, drag_offset);
    collect_point_snaps(
        &sel_pts,
        &reference_snap_points,
        &mut nearest_x,
        &mut nearest_y,
        &mut min_offset,
    );
    collect_gap_snaps(
        selected_elements,
        drag_offset,
        &horizontal_gaps,
        &vertical_gaps,
        &mut nearest_x,
        &mut nearest_y,
        &mut min_offset,
    );

    let snap_offset = [
        nearest_x.first().map_or(0.0, Snap::offset),
        nearest_y.first().map_or(0.0, Snap::offset),
    ];

    min_offset = [0.0, 0.0];
    nearest_x.clear();
    nearest_y.clear();
    let new_drag_offset = [
        round6(drag_offset[0] + snap_offset[0]),
        round6(drag_offset[1] + snap_offset[1]),
    ];

    let snapped_pts = get_elements_corners(selected_elements, false, false, new_drag_offset);
    collect_point_snaps(
        &snapped_pts,
        &reference_snap_points,
        &mut nearest_x,
        &mut nearest_y,
        &mut min_offset,
    );
    collect_gap_snaps(
        selected_elements,
        new_drag_offset,
        &horizontal_gaps,
        &vertical_gaps,
        &mut nearest_x,
        &mut nearest_y,
        &mut min_offset,
    );

    let mut snap_lines = create_point_snap_lines(&nearest_x, &nearest_y);
    let gap_refs: Vec<&Snap> = nearest_x
        .iter()
        .chain(nearest_y.iter())
        .filter(|s| matches!(s, Snap::Gap { .. }))
        .collect();
    snap_lines.extend(create_gap_snap_lines(
        selected_elements,
        new_drag_offset,
        &gap_refs,
    ));

    SnapResult {
        snap_offset,
        snap_lines,
    }
}

/// Port of `snapResizingElements` for DrawCraft snapping.
pub fn snap_resizing_elements(
    all_elements: &[Element],
    selected_elements: &[&Element],
    selected_originals: &[&Element],
    drag_offset: Point,
    handle: TransformHandleDirection,
    zoom: f64,
    snapping_enabled: bool,
    visible_bounds: Option<Bounds>,
) -> SnapResult {
    if !snapping_enabled
        || selected_elements.is_empty()
        || (selected_elements.len() == 1
            && !are_roughly_equal(selected_elements[0].angle, 0.0, 0.01))
    {
        return SnapResult::default();
    }

    let Some([mut min_x, mut min_y, mut max_x, mut max_y]) =
        get_common_bounds(selected_originals.iter().copied())
    else {
        return SnapResult::default();
    };

    if handle.includes_e() {
        max_x += drag_offset[0];
    } else if handle.includes_w() {
        min_x += drag_offset[0];
    }
    if handle.includes_n() {
        min_y += drag_offset[1];
    } else if handle.includes_s() {
        max_y += drag_offset[1];
    }

    let sel_snap_pts: Vec<Point> = match handle {
        TransformHandleDirection::E => vec![[max_x, min_y], [max_x, max_y]],
        TransformHandleDirection::W => vec![[min_x, min_y], [min_x, max_y]],
        TransformHandleDirection::N => vec![[min_x, min_y], [max_x, min_y]],
        TransformHandleDirection::S => vec![[min_x, max_y], [max_x, max_y]],
        TransformHandleDirection::Ne => vec![[max_x, min_y]],
        TransformHandleDirection::Nw => vec![[min_x, min_y]],
        TransformHandleDirection::Se => vec![[max_x, max_y]],
        TransformHandleDirection::Sw => vec![[min_x, max_y]],
    };

    let selected_ids: Vec<String> = selected_elements.iter().map(|e| e.id.clone()).collect();
    let reference_elements = get_reference_elements(all_elements, &selected_ids, visible_bounds);
    let reference_snap_points = get_reference_snap_points(&reference_elements, all_elements);

    let snap_dist = get_snap_distance(zoom);
    let mut min_offset = [snap_dist, snap_dist];
    let mut nearest_x = Vec::new();
    let mut nearest_y = Vec::new();

    collect_point_snaps(
        &sel_snap_pts,
        &reference_snap_points,
        &mut nearest_x,
        &mut nearest_y,
        &mut min_offset,
    );

    let snap_offset = [
        nearest_x.first().map_or(0.0, Snap::offset),
        nearest_y.first().map_or(0.0, Snap::offset),
    ];

    min_offset = [0.0, 0.0];
    nearest_x.clear();
    nearest_y.clear();

    if let Some([x1, y1, x2, y2]) = get_common_bounds(selected_elements.iter().copied()) {
        let corners = [
            [round6(x1), round6(y1)],
            [round6(x1), round6(y2)],
            [round6(x2), round6(y1)],
            [round6(x2), round6(y2)],
        ];
        collect_point_snaps(
            &corners,
            &reference_snap_points,
            &mut nearest_x,
            &mut nearest_y,
            &mut min_offset,
        );
    }

    SnapResult {
        snap_offset,
        snap_lines: create_point_snap_lines(&nearest_x, &nearest_y),
    }
}

/// Port of `snapNewElement` for DrawCraft snapping.
pub fn snap_new_element(
    all_elements: &[Element],
    new_element: &Element,
    origin: Point,
    drag_offset: Point,
    zoom: f64,
    snapping_enabled: bool,
    visible_bounds: Option<Bounds>,
) -> SnapResult {
    if !snapping_enabled {
        return SnapResult::default();
    }

    let selected_ids = vec![new_element.id.clone()];
    let reference_elements = get_reference_elements(all_elements, &selected_ids, visible_bounds);
    let reference_snap_points = get_reference_snap_points(&reference_elements, all_elements);

    let sel_pts = [[origin[0] + drag_offset[0], origin[1] + drag_offset[1]]];
    let snap_dist = get_snap_distance(zoom);
    let mut min_offset = [snap_dist, snap_dist];
    let mut nearest_x = Vec::new();
    let mut nearest_y = Vec::new();

    collect_point_snaps(
        &sel_pts,
        &reference_snap_points,
        &mut nearest_x,
        &mut nearest_y,
        &mut min_offset,
    );

    let snap_offset = [
        nearest_x.first().map_or(0.0, Snap::offset),
        nearest_y.first().map_or(0.0, Snap::offset),
    ];

    min_offset = [0.0, 0.0];
    nearest_x.clear();
    nearest_y.clear();

    let corners = get_elements_corners(&[new_element], true, true, [0.0, 0.0]);
    collect_point_snaps(
        &corners,
        &reference_snap_points,
        &mut nearest_x,
        &mut nearest_y,
        &mut min_offset,
    );

    SnapResult {
        snap_offset,
        snap_lines: create_point_snap_lines(&nearest_x, &nearest_y),
    }
}

/// Port of `getSnapLinesAtPointer` for DrawCraft snapping.
pub fn get_snap_lines_at_pointer(
    all_elements: &[Element],
    pointer: Point,
    zoom: f64,
    snapping_enabled: bool,
    visible_bounds: Option<Bounds>,
) -> PointerSnapResult {
    if !snapping_enabled {
        return PointerSnapResult::default();
    }

    let reference_elements = get_reference_elements(all_elements, &[], visible_bounds);
    let snap_dist = get_snap_distance(zoom);
    let mut min_offset = [snap_dist, snap_dist];
    let mut vertical_lines: Vec<SnapLine> = Vec::new();
    let mut horizontal_lines: Vec<SnapLine> = Vec::new();

    for ref_el in reference_elements {
        let corners = get_elements_corners(&[ref_el], false, false, [0.0, 0.0]);
        for corner in corners {
            let ox = corner[0] - pointer[0];
            if ox.abs() <= min_offset[0].abs() {
                if ox.abs() < min_offset[0].abs() {
                    vertical_lines.clear();
                }
                vertical_lines.push(SnapLine::Pointer {
                    points: [corner, [corner[0], pointer[1]]],
                    direction: SnapDirection::Vertical,
                });
                min_offset[0] = ox;
            }
            let oy = corner[1] - pointer[1];
            if oy.abs() <= min_offset[1].abs() {
                if oy.abs() < min_offset[1].abs() {
                    horizontal_lines.clear();
                }
                horizontal_lines.push(SnapLine::Pointer {
                    points: [corner, [pointer[0], corner[1]]],
                    direction: SnapDirection::Horizontal,
                });
                min_offset[1] = oy;
            }
        }
    }

    let origin_x = match vertical_lines.first() {
        Some(SnapLine::Pointer { points, .. }) => points[0][0] - pointer[0],
        _ => 0.0,
    };
    let origin_y = match horizontal_lines.first() {
        Some(SnapLine::Pointer { points, .. }) => points[0][1] - pointer[1],
        _ => 0.0,
    };
    let mut snap_lines = vertical_lines;
    snap_lines.extend(horizontal_lines);
    PointerSnapResult {
        origin_offset: [origin_x, origin_y],
        snap_lines,
    }
}
