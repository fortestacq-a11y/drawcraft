use drawcraft_math::{
    clamp, line_segment, point_distance, point_distance_sq, point_from_vector, point_rotate_rads,
    vector_from_point, vector_normalize, vector_scale, LineSegment, Point,
};

use crate::bounds::{
    aabb_for_element, element_center_point, get_center_for_bounds, get_element_absolute_coords,
};
use crate::collision::{
    distance_to_element, hit_element_itself, intersect_element_with_line_segment,
};
use crate::element::{BoundElement, Element, FixedPointBinding};
use crate::heading::{
    heading_for_point_from_element, heading_is_horizontal, vector_to_heading, Heading,
};
use crate::text::update_bound_text_for_container;

pub const BASE_BINDING_GAP: f64 = 5.0;
pub const BASE_ARROW_MIN_LENGTH: f64 = 10.0;
const MIN_BINDABLE_SIZE: f64 = 1.0;
const FIXED_POINT_BOUND: f64 = 10.0;

pub fn is_bindable_element(element: &Element) -> bool {
    !element.is_deleted
        && (matches!(
            element.kind.as_str(),
            "rectangle"
                | "triangle"
                | "diamond"
                | "ellipse"
                | "iframe"
                | "embeddable"
                | "image"
                | "frame"
                | "magicframe"
        ) || (element.is_text() && element.container_id.is_none()))
}

pub fn get_binding_gap(element: &Element) -> f64 {
    BASE_BINDING_GAP + element.stroke_width / 2.0
}

pub fn max_binding_distance(zoom: f64) -> f64 {
    let base = BASE_BINDING_GAP.max(15.0);
    let zv = if zoom < 1.0 && zoom > 0.0 { zoom } else { 1.0 };
    clamp(base / (zv * 1.5), base, base * 2.0)
}

/// Port of `normalizeFixedPoint` from `packages/element/src/binding.ts`.
pub fn normalize_fixed_point(fixed_point: [f64; 2]) -> [f64; 2] {
    if !fixed_point[0].is_finite() || !fixed_point[1].is_finite() {
        return [0.5001, 0.5001];
    }
    const EPSILON: f64 = 0.0001;
    let clamped = [
        clamp(fixed_point[0], -FIXED_POINT_BOUND, FIXED_POINT_BOUND),
        clamp(fixed_point[1], -FIXED_POINT_BOUND, FIXED_POINT_BOUND),
    ];
    [
        if (clamped[0] - 0.5).abs() < EPSILON {
            0.5001
        } else {
            clamped[0]
        },
        if (clamped[1] - 0.5).abs() < EPSILON {
            0.5001
        } else {
            clamped[1]
        },
    ]
}

/// Port of `getGlobalFixedPointForBindableElement` from `packages/element/src/binding.ts`.
pub fn get_global_fixed_point_for_bindable_element(
    fixed_point: [f64; 2],
    element: &Element,
) -> Point {
    let [fx, fy] = normalize_fixed_point(fixed_point);
    point_rotate_rads(
        [
            element.x + element.width * fx,
            element.y + element.height * fy,
        ],
        element_center_point(element),
        element.angle,
    )
}

pub fn get_arrow_point_global(arrow: &Element, index_from_end: bool) -> Point {
    let pts = arrow.points.as_deref().unwrap_or(&[]);
    let local = if pts.is_empty() {
        [0.0, 0.0]
    } else if index_from_end {
        pts[pts.len() - 1]
    } else {
        pts[0]
    };
    let center = element_center_point(arrow);
    point_rotate_rads(
        [arrow.x + local[0], arrow.y + local[1]],
        center,
        arrow.angle,
    )
}

pub fn get_arrow_adjacent_point_global(arrow: &Element, is_start: bool) -> Point {
    let pts = arrow.points.as_deref().unwrap_or(&[]);
    let local = if pts.len() < 2 {
        [0.0, 0.0]
    } else if is_start {
        pts[1]
    } else {
        pts[pts.len() - 2]
    };
    let center = element_center_point(arrow);
    point_rotate_rads(
        [arrow.x + local[0], arrow.y + local[1]],
        center,
        arrow.angle,
    )
}

pub fn create_local_point_from_global(arrow: &Element, gx: f64, gy: f64) -> Point {
    let [_, _, _, _, cx, cy] = get_element_absolute_coords(arrow);
    let r = point_rotate_rads([gx, gy], [cx, cy], -arrow.angle);
    [r[0] - arrow.x, r[1] - arrow.y]
}

/// Port of `avoidRectangularCorner` from `packages/element/src/binding.ts`.
pub fn avoid_rectangular_corner(bind_target: &Element, p: Point) -> Point {
    let center = element_center_point(bind_target);
    let np = point_rotate_rads(p, center, -bind_target.angle);
    let gap = get_binding_gap(bind_target);

    if np[0] < bind_target.x && np[1] < bind_target.y {
        if np[1] - bind_target.y > -gap {
            return point_rotate_rads(
                [bind_target.x - gap, bind_target.y],
                center,
                bind_target.angle,
            );
        }
        return point_rotate_rads(
            [bind_target.x, bind_target.y - gap],
            center,
            bind_target.angle,
        );
    } else if np[0] < bind_target.x && np[1] > bind_target.y + bind_target.height {
        if np[1] - (bind_target.y + bind_target.height) < gap {
            return point_rotate_rads(
                [bind_target.x - gap, bind_target.y + bind_target.height],
                center,
                bind_target.angle,
            );
        }
        return point_rotate_rads(
            [bind_target.x, bind_target.y + bind_target.height + gap],
            center,
            bind_target.angle,
        );
    } else if np[0] > bind_target.x + bind_target.width && np[1] < bind_target.y {
        if np[1] - bind_target.y > -gap {
            return point_rotate_rads(
                [bind_target.x + bind_target.width + gap, bind_target.y],
                center,
                bind_target.angle,
            );
        }
        return point_rotate_rads(
            [bind_target.x + bind_target.width, bind_target.y - gap],
            center,
            bind_target.angle,
        );
    } else if np[0] > bind_target.x + bind_target.width
        && np[1] > bind_target.y + bind_target.height
    {
        if np[1] - (bind_target.y + bind_target.height) < gap {
            return point_rotate_rads(
                [
                    bind_target.x + bind_target.width + gap,
                    bind_target.y + bind_target.height,
                ],
                center,
                bind_target.angle,
            );
        }
        return point_rotate_rads(
            [
                bind_target.x + bind_target.width,
                bind_target.y + bind_target.height + gap,
            ],
            center,
            bind_target.angle,
        );
    }

    p
}

fn find_mid_snap_point(p: Point, target: &Element, zoom: f64) -> Option<(Point, bool)> {
    let aabb = aabb_for_element(target, None);
    let center = get_center_for_bounds(aabb);
    let thresh = (target.width.min(target.height) / 2.0).min(12.0 / zoom.max(0.1));
    if (p[0] - center[0]).abs() <= thresh {
        return Some(([center[0], p[1]], true));
    }
    if (p[1] - center[1]).abs() <= thresh {
        return Some(([p[0], center[1]], true));
    }
    None
}

pub fn get_heading_for_elbow_arrow_snap(
    p: Point,
    other_point: Point,
    bindable: Option<&Element>,
    aabb: Option<[f64; 4]>,
    orig_point: Point,
    zoom: f64,
) -> Heading {
    let other_heading = vector_to_heading(vector_from_point(other_point, p));
    let (Some(el), Some(b)) = (bindable, aabb) else {
        return other_heading;
    };
    let dist = distance_to_element(el, orig_point);
    if dist <= 0.0 || dist > max_binding_distance(zoom) {
        return vector_to_heading(vector_from_point(p, element_center_point(el)));
    }
    heading_for_point_from_element(el, b, p)
}

/// Port of `bindPointToSnapToElementOutline` from `packages/element/src/binding.ts`.
pub fn bind_point_to_snap_to_element_outline(
    arrow: &Element,
    bindable: &Element,
    is_start: bool,
    zoom: f64,
    custom_intersector: Option<LineSegment>,
    is_midpoint_snapping_enabled: bool,
) -> Point {
    let elbowed = arrow.is_elbow_arrow();
    let point = get_arrow_point_global(arrow, !is_start);
    let pts = arrow.points.as_deref().unwrap_or(&[]);
    if pts.len() < 2 {
        return point;
    }

    let edge_point = if bindable.is_rectanguloid() && elbowed {
        avoid_rectangular_corner(bindable, point)
    } else {
        point
    };
    let adjacent = if let Some(ci) = custom_intersector.filter(|_| !elbowed) {
        ci[1]
    } else {
        get_arrow_adjacent_point_global(arrow, is_start)
    };
    let gap = get_binding_gap(bindable);
    let aabb = aabb_for_element(bindable, None);
    let bindable_center = get_center_for_bounds(aabb);

    let mut intersection: Option<Point>;
    if elbowed {
        let snap = if is_midpoint_snapping_enabled {
            find_mid_snap_point(edge_point, bindable, zoom)
        } else {
            None
        };
        let resolved = snap.map(|s| s.0).unwrap_or(point);
        let h = if let Some((sp, true)) = snap {
            vector_to_heading(vector_from_point(sp, bindable_center))
        } else {
            heading_for_point_from_element(bindable, aabb, point)
        };
        let is_horizontal = heading_is_horizontal(h);
        let other_point = if is_horizontal {
            [bindable_center[0], resolved[1]]
        } else {
            [resolved[0], bindable_center[1]]
        };
        let intersector = custom_intersector.unwrap_or_else(|| {
            let dir = vector_normalize(vector_from_point(resolved, other_point));
            let scale = bindable.width.max(bindable.height) * 2.0 + gap * 2.0 + 10.0;
            line_segment(
                other_point,
                point_from_vector(vector_scale(dir, scale), other_point),
            )
        });
        let mut hits = intersect_element_with_line_segment(bindable, intersector, gap);
        hits.sort_by(|a, b| {
            point_distance_sq(*a, resolved)
                .partial_cmp(&point_distance_sq(*b, resolved))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        intersection = hits.into_iter().next();

        if intersection.is_none() {
            let another_pt = if !is_horizontal {
                [bindable_center[0], resolved[1]]
            } else {
                [resolved[0], bindable_center[1]]
            };
            let dir = vector_normalize(vector_from_point(resolved, another_pt));
            let scale = bindable.width.max(bindable.height) * 2.0 + gap * 2.0 + 10.0;
            let seg = line_segment(
                another_pt,
                point_from_vector(vector_scale(dir, scale), another_pt),
            );
            let mut hits2 = intersect_element_with_line_segment(bindable, seg, BASE_BINDING_GAP);
            hits2.sort_by(|a, b| {
                point_distance_sq(*a, resolved)
                    .partial_cmp(&point_distance_sq(*b, resolved))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            intersection = hits2.into_iter().next();
        }
    } else if point_distance(edge_point, adjacent) < 1.0 {
        intersection = Some(edge_point);
    } else {
        let intersector = custom_intersector.unwrap_or_else(|| {
            let dir = vector_normalize(vector_from_point(edge_point, adjacent));
            let half_v = vector_scale(
                dir,
                point_distance(edge_point, adjacent)
                    + bindable.width.max(bindable.height)
                    + gap * 2.0,
            );
            line_segment(
                point_from_vector(half_v, adjacent),
                point_from_vector(vector_scale(half_v, -1.0), adjacent),
            )
        });
        let mut hits = intersect_element_with_line_segment(bindable, intersector, gap);
        hits.sort_by(|a, b| {
            point_distance_sq(*a, adjacent)
                .partial_cmp(&point_distance_sq(*b, adjacent))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        intersection = hits.into_iter().next();
    }

    match intersection {
        Some(p) if point_distance_sq(edge_point, p) >= 1e-5 => p,
        _ => edge_point,
    }
}

pub fn calculate_fixed_point_for_non_elbow_arrow_binding(
    arrow: &Element,
    hovered: &Element,
    is_start: bool,
    focus_point: Option<Point>,
) -> [f64; 2] {
    if hovered.width < MIN_BINDABLE_SIZE || hovered.height < MIN_BINDABLE_SIZE {
        return normalize_fixed_point([0.5, 0.5]);
    }
    let edge_pt = focus_point.unwrap_or_else(|| get_arrow_point_global(arrow, !is_start));
    let center = element_center_point(hovered);
    let non_rot = point_rotate_rads(edge_pt, center, -hovered.angle);
    let floor = get_binding_gap(hovered);
    normalize_fixed_point([
        (non_rot[0] - hovered.x) / hovered.width.max(floor),
        (non_rot[1] - hovered.y) / hovered.height.max(floor),
    ])
}

pub fn calculate_fixed_point_for_elbow_arrow_binding(
    arrow: &Element,
    hovered: &Element,
    is_start: bool,
    zoom: f64,
    should_snap_to_outline: bool,
) -> [f64; 2] {
    if hovered.width < MIN_BINDABLE_SIZE || hovered.height < MIN_BINDABLE_SIZE {
        return normalize_fixed_point([0.5, 0.5]);
    }
    let snapped = if should_snap_to_outline {
        bind_point_to_snap_to_element_outline(arrow, hovered, is_start, zoom, None, true)
    } else {
        get_arrow_point_global(arrow, !is_start)
    };
    let mid = [
        hovered.x + hovered.width / 2.0,
        hovered.y + hovered.height / 2.0,
    ];
    let non_rot = point_rotate_rads(snapped, mid, -hovered.angle);
    let floor = get_binding_gap(hovered);
    normalize_fixed_point([
        (non_rot[0] - hovered.x) / hovered.width.max(floor),
        (non_rot[1] - hovered.y) / hovered.height.max(floor),
    ])
}

fn find_element<'a>(elements: &'a [Element], id: &str) -> Option<&'a Element> {
    elements.iter().find(|e| !e.is_deleted && e.id == id)
}

/// Port of `updateBoundPoint` from `packages/element/src/binding.ts`.
pub fn update_bound_point(
    arrow: &Element,
    is_start: bool,
    bindable: &Element,
    elements: &[Element],
    dragging: bool,
) -> Option<Point> {
    let binding = if is_start {
        arrow.start_binding.as_ref()?
    } else {
        arrow.end_binding.as_ref()?
    };
    let pts = arrow.points.as_deref().unwrap_or(&[]);
    if pts.len() < 2
        || (binding.element_id != bindable.id && pts.len() > 2)
        || (pts[pts.len() - 1][0] == 0.0 && pts[pts.len() - 1][1] == 0.0)
    {
        return None;
    }

    let focus_pt = get_global_fixed_point_for_bindable_element(binding.fixed_point, bindable);
    if binding.mode.as_deref() == Some("inside") {
        return Some(create_local_point_from_global(
            arrow,
            focus_pt[0],
            focus_pt[1],
        ));
    }

    let other_binding = if is_start {
        arrow.end_binding.as_ref()
    } else {
        arrow.start_binding.as_ref()
    };
    let other_bindable = other_binding
        .and_then(|b| find_element(elements, &b.element_id))
        .filter(|e| is_bindable_element(e));
    let other_focus_pt = other_binding
        .zip(other_bindable)
        .map(|(b, el)| get_global_fixed_point_for_bindable_element(b.fixed_point, el));

    let other_arrow_local = if is_start { pts[1] } else { pts[pts.len() - 2] };
    let arrow_center = element_center_point(arrow);
    let other_arrow_pt = point_rotate_rads(
        [
            arrow.x + other_arrow_local[0],
            arrow.y + other_arrow_local[1],
        ],
        arrow_center,
        arrow.angle,
    );
    let other_focus_or_arrow = if pts.len() == 2 {
        other_focus_pt.unwrap_or(other_arrow_pt)
    } else {
        other_arrow_pt
    };

    let intersector = line_segment(focus_pt, other_focus_or_arrow);
    let other_outline_pt = other_bindable.and_then(|ob| {
        let mut hits = intersect_element_with_line_segment(ob, intersector, get_binding_gap(ob));
        hits.sort_by(|a, b| {
            point_distance_sq(*a, focus_pt)
                .partial_cmp(&point_distance_sq(*b, focus_pt))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        hits.into_iter().next()
    });

    let mut outline_hits =
        intersect_element_with_line_segment(bindable, intersector, get_binding_gap(bindable));
    outline_hits.sort_by(|a, b| {
        point_distance_sq(*a, other_focus_or_arrow)
            .partial_cmp(&point_distance_sq(*b, other_focus_or_arrow))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let outline_pt = outline_hits.into_iter().next();

    let start_has_head = arrow.start_arrowhead.is_some();
    let end_has_head = arrow.end_arrowhead.is_some();
    let resolved_target = if (!start_has_head && !end_has_head)
        || (is_start && start_has_head)
        || (!is_start && end_has_head)
    {
        focus_pt
    } else {
        outline_pt.unwrap_or(focus_pt)
    };

    if let (Some(ob), Some(op)) = (other_bindable, outline_pt) {
        if !dragging
            && (ob.width * ob.height) < (bindable.width * bindable.height) * 2.0
            && hit_element_itself(op, ob, get_binding_gap(ob), true)
        {
            return Some(create_local_point_from_global(
                arrow,
                resolved_target[0],
                resolved_target[1],
            ));
        }
    }

    let other_target_pt = if other_bindable.is_some() {
        other_outline_pt
            .or(other_focus_pt)
            .unwrap_or(other_arrow_pt)
    } else {
        other_arrow_pt
    };
    let arrow_too_short =
        point_distance(other_target_pt, outline_pt.unwrap_or(focus_pt)) <= BASE_ARROW_MIN_LENGTH;

    if other_bindable.is_none() {
        let p = if arrow_too_short {
            focus_pt
        } else {
            outline_pt.unwrap_or(focus_pt)
        };
        return Some(create_local_point_from_global(arrow, p[0], p[1]));
    }

    if arrow_too_short {
        return Some(create_local_point_from_global(
            arrow,
            resolved_target[0],
            resolved_target[1],
        ));
    }

    let final_p = outline_pt.unwrap_or(focus_pt);
    Some(create_local_point_from_global(
        arrow, final_p[0], final_p[1],
    ))
}

pub fn find_bindable_target(
    elements: &[Element],
    scene_pt: Point,
    zoom: f64,
    exclude_id: Option<&str>,
) -> Option<usize> {
    let thresh = max_binding_distance(zoom);
    for (idx, el) in elements.iter().enumerate().rev() {
        if exclude_id.is_some_and(|ex| ex == el.id) {
            continue;
        }
        if is_bindable_element(el) && hit_element_itself(scene_pt, el, thresh, true) {
            return Some(idx);
        }
    }
    None
}

fn add_bound_arrow_ref(target: &mut Element, arrow_id: &str) {
    let list = target.bound_elements.get_or_insert_with(Vec::new);
    if !list.iter().any(|b| b.id == arrow_id && b.kind == "arrow") {
        list.push(BoundElement {
            id: arrow_id.to_string(),
            kind: "arrow".to_string(),
        });
    }
}

fn remove_bound_arrow_ref(target: &mut Element, arrow_id: &str) {
    if let Some(list) = target.bound_elements.as_mut() {
        list.retain(|b| !(b.id == arrow_id && b.kind == "arrow"));
        if list.is_empty() {
            target.bound_elements = None;
        }
    }
}

pub fn bind_arrow_endpoint(
    elements: &mut [Element],
    arrow_idx: usize,
    is_start: bool,
    target_id: &str,
    mode: &str,
    focus_point: Option<Point>,
    zoom: f64,
    next_nonce: &mut dyn FnMut() -> i64,
    now_ms: i64,
) {
    let Some(target) = find_element(elements, target_id).cloned() else {
        return;
    };
    let arrow = &elements[arrow_idx];
    let arrow_id = arrow.id.clone();

    let prev_target_id = if is_start {
        arrow.start_binding.as_ref().map(|b| b.element_id.clone())
    } else {
        arrow.end_binding.as_ref().map(|b| b.element_id.clone())
    };
    if let Some(prev_id) = prev_target_id {
        if prev_id != target_id {
            let still_bound_other = if is_start {
                elements[arrow_idx]
                    .end_binding
                    .as_ref()
                    .is_some_and(|b| b.element_id == prev_id)
            } else {
                elements[arrow_idx]
                    .start_binding
                    .as_ref()
                    .is_some_and(|b| b.element_id == prev_id)
            };
            if !still_bound_other {
                if let Some(prev_el) = elements.iter_mut().find(|e| e.id == prev_id) {
                    remove_bound_arrow_ref(prev_el, &arrow_id);
                    prev_el.bump_version(next_nonce(), now_ms);
                }
            }
        }
    }

    let arrow_ref = &elements[arrow_idx];
    let fixed_point = if arrow_ref.is_elbow_arrow() {
        calculate_fixed_point_for_elbow_arrow_binding(arrow_ref, &target, is_start, zoom, true)
    } else {
        calculate_fixed_point_for_non_elbow_arrow_binding(arrow_ref, &target, is_start, focus_point)
    };
    let binding = FixedPointBinding {
        element_id: target_id.to_string(),
        fixed_point,
        mode: Some(mode.to_string()),
        focus: None,
        gap: None,
    };

    if is_start {
        elements[arrow_idx].start_binding = Some(binding);
    } else {
        elements[arrow_idx].end_binding = Some(binding);
    }
    elements[arrow_idx].bump_version(next_nonce(), now_ms);

    if let Some(t) = elements.iter_mut().find(|e| e.id == target_id) {
        add_bound_arrow_ref(t, &arrow_id);
        t.bump_version(next_nonce(), now_ms);
    }
}

pub fn unbind_arrow_endpoint(
    elements: &mut [Element],
    arrow_idx: usize,
    is_start: bool,
    next_nonce: &mut dyn FnMut() -> i64,
    now_ms: i64,
) {
    let arrow_id = elements[arrow_idx].id.clone();
    let target_id = if is_start {
        elements[arrow_idx]
            .start_binding
            .take()
            .map(|b| b.element_id)
    } else {
        elements[arrow_idx].end_binding.take().map(|b| b.element_id)
    };
    if let Some(tid) = target_id {
        let still_bound_other = elements[arrow_idx]
            .start_binding
            .as_ref()
            .is_some_and(|b| b.element_id == tid)
            || elements[arrow_idx]
                .end_binding
                .as_ref()
                .is_some_and(|b| b.element_id == tid);
        elements[arrow_idx].bump_version(next_nonce(), now_ms);
        if !still_bound_other {
            if let Some(t) = elements.iter_mut().find(|e| e.id == tid) {
                remove_bound_arrow_ref(t, &arrow_id);
                t.bump_version(next_nonce(), now_ms);
            }
        }
    }
}

pub fn normalize_linear_points(el: &mut Element) {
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
    el.width = (max_x - min_x).abs();
    el.height = (max_y - min_y).abs();
}

/// Updates all arrows bound to any element in `changed_ids` (moving/resizing/rotating).
pub fn update_bound_elements(
    elements: &mut [Element],
    changed_ids: &[String],
    next_nonce: &mut dyn FnMut() -> i64,
    now_ms: i64,
) {
    // 1. Update container-bound text on changed containers first
    for cid in changed_ids {
        update_bound_text_for_container(elements, cid, next_nonce, now_ms);
    }

    // 2. Collect all non-deleted arrows referencing any changed_id (unless simultaneously moved)
    let arrow_indices: Vec<usize> = elements
        .iter()
        .enumerate()
        .filter(|(_, el)| {
            !el.is_deleted
                && el.is_arrow()
                && !changed_ids.iter().any(|c| c == &el.id)
                && (el
                    .start_binding
                    .as_ref()
                    .is_some_and(|b| changed_ids.iter().any(|c| c == &b.element_id))
                    || el
                        .end_binding
                        .as_ref()
                        .is_some_and(|b| changed_ids.iter().any(|c| c == &b.element_id)))
        })
        .map(|(i, _)| i)
        .collect();

    let snapshot_for_elbow = elements.to_vec();
    for idx in arrow_indices {
        let arrow = elements[idx].clone();
        if arrow.is_elbow_arrow() {
            crate::elbow::update_elbow_arrow_route(
                &mut elements[idx],
                &snapshot_for_elbow,
                false,
                1.0,
            );
            elements[idx].bump_version(next_nonce(), now_ms);
            let aid = elements[idx].id.clone();
            update_bound_text_for_container(elements, &aid, next_nonce, now_ms);
            continue;
        }

        let start_b = arrow
            .start_binding
            .as_ref()
            .and_then(|b| find_element(elements, &b.element_id));
        let end_b = arrow
            .end_binding
            .as_ref()
            .and_then(|b| find_element(elements, &b.element_id));

        let same_both = match (start_b, end_b) {
            (Some(sb), Some(eb)) => sb.id == eb.id && changed_ids.iter().any(|c| c == &sb.id),
            _ => false,
        };

        let new_start = start_b
            .filter(|b| {
                changed_ids.iter().any(|c| c == &b.id)
                    || arrow.points.as_deref().map(|p| p.len()).unwrap_or(0) <= 2
            })
            .and_then(|b| update_bound_point(&arrow, true, b, elements, false));
        let new_end = end_b
            .filter(|b| {
                changed_ids.iter().any(|c| c == &b.id)
                    || arrow.points.as_deref().map(|p| p.len()).unwrap_or(0) <= 2
            })
            .and_then(|b| update_bound_point(&arrow, false, b, elements, false));

        if let Some(pts) = elements[idx].points.as_mut() {
            if !pts.is_empty() {
                if same_both {
                    if let Some(ns) = new_start {
                        let dx = ns[0] - pts[0][0];
                        let dy = ns[1] - pts[0][1];
                        for p in pts.iter_mut() {
                            p[0] += dx;
                            p[1] += dy;
                        }
                    }
                    if let Some(ne) = new_end {
                        let last = pts.len() - 1;
                        pts[last] = ne;
                    }
                } else {
                    if let Some(ns) = new_start {
                        pts[0] = ns;
                    }
                    if let Some(ne) = new_end {
                        let last = pts.len() - 1;
                        pts[last] = ne;
                    }
                }
            }
        }
        normalize_linear_points(&mut elements[idx]);
        elements[idx].bump_version(next_nonce(), now_ms);
        let aid = elements[idx].id.clone();
        update_bound_text_for_container(elements, &aid, next_nonce, now_ms);
    }
}

pub fn fix_bindings_after_deletion(
    elements: &mut [Element],
    deleted_ids: &[String],
    next_nonce: &mut dyn FnMut() -> i64,
    now_ms: i64,
) {
    for el in elements.iter_mut() {
        if let Some(list) = el.bound_elements.as_mut() {
            list.retain(|b| !deleted_ids.iter().any(|d| d == &b.id));
            if list.is_empty() {
                el.bound_elements = None;
            }
        }
        if let Some(sb) = &el.start_binding {
            if deleted_ids.iter().any(|d| d == &sb.element_id) {
                el.start_binding = None;
                el.bump_version(next_nonce(), now_ms);
            }
        }
        if let Some(eb) = &el.end_binding {
            if deleted_ids.iter().any(|d| d == &eb.element_id) {
                el.end_binding = None;
                el.bump_version(next_nonce(), now_ms);
            }
        }
    }
}
