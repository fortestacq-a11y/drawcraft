use std::collections::HashMap;

use drawcraft_math::{normalize_radians, point_center, point_rotate_rads};

use crate::bounds::{
    get_common_bounds, get_element_absolute_coords, Bounds, TransformHandleDirection,
};
use crate::constants::SHIFT_LOCKING_ANGLE;
use crate::element::Element;

/// Snapshot map used during resize/rotate interactions.
pub type OriginalElements = HashMap<String, Element>;

pub fn rotate_single_element(
    element: &mut Element,
    pointer_x: f64,
    pointer_y: f64,
    discrete_angle: bool,
    next_nonce: &mut dyn FnMut() -> i64,
    updated_ms: i64,
) {
    if element.is_frame_like() || element.locked {
        return;
    }
    let [x1, y1, x2, y2, _, _] = get_element_absolute_coords(element);
    let cx = (x1 + x2) / 2.0;
    let cy = (y1 + y2) / 2.0;
    let mut angle = (5.0 * std::f64::consts::PI) / 2.0 + (pointer_y - cy).atan2(pointer_x - cx);
    if discrete_angle {
        angle += SHIFT_LOCKING_ANGLE / 2.0;
        angle -= angle % SHIFT_LOCKING_ANGLE;
    }
    element.angle = normalize_radians(angle);
    element.bump_version(next_nonce(), updated_ms);
}

pub fn rotate_multiple_elements(
    elements: &mut [Element],
    original: &OriginalElements,
    selected_ids: &[String],
    pointer_x: f64,
    pointer_y: f64,
    discrete_angle: bool,
    center_x: f64,
    center_y: f64,
    next_nonce: &mut dyn FnMut() -> i64,
    updated_ms: i64,
) {
    let mut center_angle =
        (5.0 * std::f64::consts::PI) / 2.0 + (pointer_y - center_y).atan2(pointer_x - center_x);
    if discrete_angle {
        center_angle += SHIFT_LOCKING_ANGLE / 2.0;
        center_angle -= center_angle % SHIFT_LOCKING_ANGLE;
    }
    for el in elements.iter_mut() {
        if el.is_deleted || el.locked || el.is_frame_like() || !selected_ids.contains(&el.id) {
            continue;
        }
        let Some(orig) = original.get(&el.id) else {
            continue;
        };
        let [ox1, oy1, ox2, oy2, _, _] = get_element_absolute_coords(orig);
        let ocx = (ox1 + ox2) / 2.0;
        let ocy = (oy1 + oy2) / 2.0;
        let [rotated_cx, rotated_cy] =
            point_rotate_rads([ocx, ocy], [center_x, center_y], center_angle);
        el.x = orig.x + (rotated_cx - ocx);
        el.y = orig.y + (rotated_cy - ocy);
        el.angle = normalize_radians(center_angle + orig.angle);
        el.bump_version(next_nonce(), updated_ms);
    }
}

#[derive(Clone, Copy, Debug)]
enum ResizeAnchor {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    WestSide,
    NorthSide,
    EastSide,
    SouthSide,
    Center,
}

fn get_resize_anchor(
    dir: TransformHandleDirection,
    maintain_aspect_ratio: bool,
    resize_from_center: bool,
) -> ResizeAnchor {
    if resize_from_center {
        return ResizeAnchor::Center;
    }
    if maintain_aspect_ratio {
        return match dir {
            TransformHandleDirection::N => ResizeAnchor::SouthSide,
            TransformHandleDirection::E => ResizeAnchor::WestSide,
            TransformHandleDirection::S => ResizeAnchor::NorthSide,
            TransformHandleDirection::W => ResizeAnchor::EastSide,
            TransformHandleDirection::Ne => ResizeAnchor::BottomLeft,
            TransformHandleDirection::Nw => ResizeAnchor::BottomRight,
            TransformHandleDirection::Se => ResizeAnchor::TopLeft,
            TransformHandleDirection::Sw => ResizeAnchor::TopRight,
        };
    }
    match dir {
        TransformHandleDirection::E
        | TransformHandleDirection::Se
        | TransformHandleDirection::S => ResizeAnchor::TopLeft,
        TransformHandleDirection::N
        | TransformHandleDirection::Nw
        | TransformHandleDirection::W => ResizeAnchor::BottomRight,
        TransformHandleDirection::Ne => ResizeAnchor::BottomLeft,
        TransformHandleDirection::Sw => ResizeAnchor::TopRight,
    }
}

/// Port of `getResizedOrigin` from `packages/element/src/resizeElements.ts`.
#[allow(clippy::too_many_arguments)]
fn get_resized_origin(
    prev_x: f64,
    prev_y: f64,
    prev_width: f64,
    prev_height: f64,
    new_width: f64,
    new_height: f64,
    angle: f64,
    dir: TransformHandleDirection,
    maintain_aspect_ratio: bool,
    resize_from_center: bool,
) -> [f64; 2] {
    let (sin, cos) = angle.sin_cos();
    let dw = prev_width - new_width;
    let dh = prev_height - new_height;
    match get_resize_anchor(dir, maintain_aspect_ratio, resize_from_center) {
        ResizeAnchor::TopLeft => [
            prev_x + dw / 2.0 + (-dw / 2.0) * cos + (dh / 2.0) * sin,
            prev_y + dh / 2.0 + (-dw / 2.0) * sin + (-dh / 2.0) * cos,
        ],
        ResizeAnchor::TopRight => [
            prev_x + (dw / 2.0) * (cos + 1.0) + (dh / 2.0) * sin,
            prev_y + dh / 2.0 + (dw / 2.0) * sin + (-dh / 2.0) * cos,
        ],
        ResizeAnchor::BottomLeft => [
            prev_x + (dw / 2.0) * (1.0 - cos) + (-dh / 2.0) * sin,
            prev_y + (dh / 2.0) * (cos + 1.0) + (-dw / 2.0) * sin,
        ],
        ResizeAnchor::BottomRight => [
            prev_x + (dw / 2.0) * (cos + 1.0) + (-dh / 2.0) * sin,
            prev_y + (dh / 2.0) * (cos + 1.0) + (dw / 2.0) * sin,
        ],
        ResizeAnchor::Center => [prev_x - (-dw) / 2.0, prev_y - (-dh) / 2.0],
        ResizeAnchor::EastSide => [
            prev_x + (dw / 2.0) * (cos + 1.0),
            prev_y + (dw / 2.0) * sin + dh / 2.0,
        ],
        ResizeAnchor::WestSide => [
            prev_x + (dw / 2.0) * (1.0 - cos),
            prev_y + (-dw / 2.0) * sin + dh / 2.0,
        ],
        ResizeAnchor::NorthSide => [
            prev_x + dw / 2.0 + (dh / 2.0) * sin,
            prev_y + (-dh / 2.0) * (cos - 1.0),
        ],
        ResizeAnchor::SouthSide => [
            prev_x + dw / 2.0 + (-dh / 2.0) * sin,
            prev_y + (dh / 2.0) * (cos + 1.0),
        ],
    }
}

/// Port of `getNextSingleWidthAndHeightFromPointer` + `resizeSingleElement`.
#[allow(clippy::too_many_arguments)]
pub fn resize_single_element_from_pointer(
    element: &mut Element,
    orig: &Element,
    dir: TransformHandleDirection,
    pointer_x: f64,
    pointer_y: f64,
    maintain_aspect_ratio: bool,
    resize_from_center: bool,
    next_nonce: &mut dyn FnMut() -> i64,
    updated_ms: i64,
) {
    if element.locked {
        return;
    }
    let start_top_left = [orig.x, orig.y];
    let start_bottom_right = [orig.x + orig.width, orig.y + orig.height];
    let start_center = point_center(start_top_left, start_bottom_right);
    let rotated_pointer = point_rotate_rads([pointer_x, pointer_y], start_center, -orig.angle);

    let bounds_w = orig.width.max(1e-6);
    let bounds_h = orig.height.max(1e-6);
    let mut scale_x = 1.0;
    let mut scale_y = 1.0;

    if dir.includes_e() {
        scale_x = (rotated_pointer[0] - start_top_left[0]) / bounds_w;
    }
    if dir.includes_s() {
        scale_y = (rotated_pointer[1] - start_top_left[1]) / bounds_h;
    }
    if dir.includes_w() {
        scale_x = (start_bottom_right[0] - rotated_pointer[0]) / bounds_w;
    }
    if dir.includes_n() {
        scale_y = (start_bottom_right[1] - rotated_pointer[1]) / bounds_h;
    }

    let mut next_width = orig.width * scale_x;
    let mut next_height = orig.height * scale_y;
    if resize_from_center {
        next_width = 2.0 * next_width - orig.width;
        next_height = 2.0 * next_height - orig.height;
    }

    if maintain_aspect_ratio {
        let width_ratio = next_width.abs() / orig.width.max(1e-6);
        let height_ratio = next_height.abs() / orig.height.max(1e-6);
        if dir.is_side() {
            next_height *= width_ratio;
            next_width *= height_ratio;
        } else {
            let ratio = width_ratio.max(height_ratio);
            let sx = if next_width < 0.0 { -1.0 } else { 1.0 };
            let sy = if next_height < 0.0 { -1.0 } else { 1.0 };
            next_width = orig.width * ratio * sx;
            next_height = orig.height * ratio * sy;
        }
    }

    let mut origin = get_resized_origin(
        orig.x,
        orig.y,
        orig.width,
        orig.height,
        next_width,
        next_height,
        orig.angle,
        dir,
        maintain_aspect_ratio,
        resize_from_center,
    );

    if next_width < 0.0 {
        origin[0] += next_width;
    }
    if next_height < 0.0 {
        origin[1] += next_height;
    }

    let abs_w = next_width.abs().max(1.0);
    let abs_h = next_height.abs().max(1.0);
    if origin[0].is_finite() && origin[1].is_finite() {
        element.x = origin[0];
        element.y = origin[1];
        element.width = abs_w;
        element.height = abs_h;
        if let Some(pts) = &orig.points {
            let sx = abs_w / orig.width.max(1e-6);
            let sy = abs_h / orig.height.max(1e-6);
            element.points = Some(pts.iter().map(|p| [p[0] * sx, p[1] * sy]).collect());
        }
        element.bump_version(next_nonce(), updated_ms);
    }
}

/// Port of `getNextMultipleWidthAndHeightFromPointer` + `resizeMultipleElements`.
#[allow(clippy::too_many_arguments)]
pub fn resize_multiple_elements_from_pointer(
    elements: &mut [Element],
    original: &OriginalElements,
    selected_ids: &[String],
    dir: TransformHandleDirection,
    pointer_x: f64,
    pointer_y: f64,
    maintain_aspect_ratio: bool,
    resize_from_center: bool,
    next_nonce: &mut dyn FnMut() -> i64,
    updated_ms: i64,
) {
    let orig_list: Vec<&Element> = selected_ids
        .iter()
        .filter_map(|id| original.get(id))
        .collect();
    let Some(bbox) = get_common_bounds(orig_list.iter().copied()) else {
        return;
    };
    let [min_x, min_y, max_x, max_y] = bbox;
    let width = (max_x - min_x).max(1e-6);
    let height = (max_y - min_y).max(1e-6);
    let mid_x = (min_x + max_x) / 2.0;
    let mid_y = (min_y + max_y) / 2.0;

    let [anchor_x, anchor_y] = if resize_from_center {
        [mid_x, mid_y]
    } else {
        match dir {
            TransformHandleDirection::Ne => [min_x, max_y],
            TransformHandleDirection::Se => [min_x, min_y],
            TransformHandleDirection::Sw => [max_x, min_y],
            TransformHandleDirection::Nw => [max_x, max_y],
            TransformHandleDirection::E => [min_x, min_y + height / 2.0],
            TransformHandleDirection::W => [max_x, min_y + height / 2.0],
            TransformHandleDirection::N => [min_x + width / 2.0, max_y],
            TransformHandleDirection::S => [min_x + width / 2.0, min_y],
        }
    };

    let center_scale = if resize_from_center { 2.0 } else { 1.0 };
    let mut next_width = if dir.includes_e() || dir.includes_w() {
        (pointer_x - anchor_x).abs() * center_scale
    } else {
        width
    };
    let mut next_height = if dir.includes_n() || dir.includes_s() {
        (pointer_y - anchor_y).abs() * center_scale
    } else {
        height
    };

    let keep_aspect = maintain_aspect_ratio
        || orig_list
            .iter()
            .any(|e| e.angle != 0.0 || e.is_text() || !e.group_ids.is_empty());

    let mut scale_x = if dir.includes_e() || dir.includes_w() {
        next_width / width
    } else {
        1.0
    };
    let mut scale_y = if dir.includes_n() || dir.includes_s() {
        next_height / height
    } else {
        1.0
    };

    if keep_aspect {
        let scale = if dir.is_side() {
            if dir.includes_e() || dir.includes_w() {
                scale_x
            } else {
                scale_y
            }
        } else {
            (next_width / width).max(next_height / height)
        };
        scale_x = scale;
        scale_y = scale;
        next_width = width * scale;
        next_height = height * scale;
    }

    if next_width < 1.0 || next_height < 1.0 {
        return;
    }

    let (flip_x, flip_y) = match dir {
        TransformHandleDirection::Ne => (pointer_x < anchor_x, pointer_y > anchor_y),
        TransformHandleDirection::Se => (pointer_x < anchor_x, pointer_y < anchor_y),
        TransformHandleDirection::Sw => (pointer_x > anchor_x, pointer_y < anchor_y),
        TransformHandleDirection::Nw => (pointer_x > anchor_x, pointer_y > anchor_y),
        TransformHandleDirection::E => (pointer_x < anchor_x, false),
        TransformHandleDirection::W => (pointer_x > anchor_x, false),
        TransformHandleDirection::N => (false, pointer_y > anchor_y),
        TransformHandleDirection::S => (false, pointer_y < anchor_y),
    };
    let flip_factor_x = if flip_x { -1.0 } else { 1.0 };
    let flip_factor_y = if flip_y { -1.0 } else { 1.0 };

    for el in elements.iter_mut() {
        if el.is_deleted || el.locked || !selected_ids.contains(&el.id) {
            continue;
        }
        let Some(orig) = original.get(&el.id) else {
            continue;
        };
        let w = (orig.width * scale_x).max(1.0);
        let h = (orig.height * scale_y).max(1.0);
        let offset_x = orig.x - anchor_x;
        let offset_y = orig.y - anchor_y;
        let is_linear_or_freedraw = orig.is_linear() || orig.is_freedraw();
        let shift_x = if flip_x && !is_linear_or_freedraw {
            w
        } else {
            0.0
        };
        let shift_y = if flip_y && !is_linear_or_freedraw {
            h
        } else {
            0.0
        };
        el.x = anchor_x + flip_factor_x * (offset_x * scale_x + shift_x);
        el.y = anchor_y + flip_factor_y * (offset_y * scale_y + shift_y);
        el.width = w;
        el.height = h;
        el.angle = normalize_radians(orig.angle * flip_factor_x * flip_factor_y);
        if let Some(pts) = &orig.points {
            let sx = (w / orig.width.max(1e-6)) * flip_factor_x;
            let sy = (h / orig.height.max(1e-6)) * flip_factor_y;
            el.points = Some(pts.iter().map(|p| [p[0] * sx, p[1] * sy]).collect());
        }
        el.bump_version(next_nonce(), updated_ms);
    }
}

/// Square/aspect-locked creation sizing (`getPerfectElementSize` from `sizeHelpers.ts`).
pub fn get_perfect_element_size(height: f64, width: f64) -> (f64, f64) {
    let sign = |v: f64| if v < 0.0 { -1.0 } else { 1.0 };
    if height.abs() > width.abs() {
        (height, sign(width) * height.abs())
    } else {
        (sign(height) * width.abs(), width)
    }
}

pub fn selection_bounds(
    elements: &[Element],
    selected_ids: &std::collections::HashSet<String>,
) -> Option<Bounds> {
    get_common_bounds(
        elements
            .iter()
            .filter(|e| !e.is_deleted && selected_ids.contains(&e.id)),
    )
}
