use drawcraft_math::{
    point_from_vector, point_rotate_rads, point_scale_from_origin, triangle_includes_point,
    vector_cross, vector_from_point, vector_scale, Point,
};

use crate::bounds::{get_center_for_bounds, Bounds};
use crate::element::Element;

pub type Heading = [i32; 2];

pub const HEADING_RIGHT: Heading = [1, 0];
pub const HEADING_DOWN: Heading = [0, 1];
pub const HEADING_LEFT: Heading = [-1, 0];
pub const HEADING_UP: Heading = [0, -1];

pub fn vector_to_heading(vec: [f64; 2]) -> Heading {
    let [x, y] = vec;
    let abs_x = x.abs();
    let abs_y = y.abs();
    if x > abs_y {
        HEADING_RIGHT
    } else if x <= -abs_y {
        HEADING_LEFT
    } else if y > abs_x {
        HEADING_DOWN
    } else {
        HEADING_UP
    }
}

pub fn heading_for_point(p: Point, o: Point) -> Heading {
    vector_to_heading(vector_from_point(p, o))
}

#[inline]
pub fn compare_heading(a: Heading, b: Heading) -> bool {
    a == b
}

#[inline]
pub fn heading_is_horizontal(a: Heading) -> bool {
    a == HEADING_RIGHT || a == HEADING_LEFT
}

#[inline]
pub fn flip_heading(h: Heading) -> Heading {
    [
        if h[0] == 0 {
            0
        } else if h[0] > 0 {
            -1
        } else {
            1
        },
        if h[1] == 0 {
            0
        } else if h[1] > 0 {
            -1
        } else {
            1
        },
    ]
}

fn heading_for_point_from_diamond_element(
    element: &Element,
    aabb: Bounds,
    point: Point,
) -> Heading {
    let mid = get_center_for_bounds(aabb);
    if element.width <= 0.0 || element.height <= 0.0 {
        return heading_for_point(point, mid);
    }

    const SHRINK: f64 = 0.95;
    let vertex = |vx: f64, vy: f64| -> Point {
        let rotated = point_rotate_rads([vx, vy], mid, element.angle);
        point_from_vector(vector_scale(vector_from_point(rotated, mid), SHRINK), mid)
    };
    let top = vertex(element.x + element.width / 2.0, element.y);
    let right = vertex(element.x + element.width, element.y + element.height / 2.0);
    let bottom = vertex(element.x + element.width / 2.0, element.y + element.height);
    let left = vertex(element.x, element.y + element.height / 2.0);

    if vector_cross(vector_from_point(point, top), vector_from_point(top, right)) <= 0.0
        && vector_cross(vector_from_point(point, top), vector_from_point(top, left)) > 0.0
    {
        return heading_for_point(top, mid);
    } else if vector_cross(
        vector_from_point(point, right),
        vector_from_point(right, bottom),
    ) <= 0.0
        && vector_cross(
            vector_from_point(point, right),
            vector_from_point(right, top),
        ) > 0.0
    {
        return heading_for_point(right, mid);
    } else if vector_cross(
        vector_from_point(point, bottom),
        vector_from_point(bottom, left),
    ) <= 0.0
        && vector_cross(
            vector_from_point(point, bottom),
            vector_from_point(bottom, right),
        ) > 0.0
    {
        return heading_for_point(bottom, mid);
    } else if vector_cross(vector_from_point(point, left), vector_from_point(left, top)) <= 0.0
        && vector_cross(
            vector_from_point(point, left),
            vector_from_point(left, bottom),
        ) > 0.0
    {
        return heading_for_point(left, mid);
    }

    if vector_cross(vector_from_point(point, mid), vector_from_point(top, mid)) <= 0.0
        && vector_cross(vector_from_point(point, mid), vector_from_point(right, mid)) > 0.0
    {
        let p = if element.width > element.height {
            top
        } else {
            right
        };
        return heading_for_point(p, mid);
    } else if vector_cross(vector_from_point(point, mid), vector_from_point(right, mid)) <= 0.0
        && vector_cross(
            vector_from_point(point, mid),
            vector_from_point(bottom, mid),
        ) > 0.0
    {
        let p = if element.width > element.height {
            bottom
        } else {
            right
        };
        return heading_for_point(p, mid);
    } else if vector_cross(
        vector_from_point(point, mid),
        vector_from_point(bottom, mid),
    ) <= 0.0
        && vector_cross(vector_from_point(point, mid), vector_from_point(left, mid)) > 0.0
    {
        let p = if element.width > element.height {
            bottom
        } else {
            left
        };
        return heading_for_point(p, mid);
    }

    let p = if element.width > element.height {
        top
    } else {
        left
    };
    heading_for_point(p, mid)
}

/// Port of `headingForPointFromElement` from `packages/element/src/heading.ts`.
pub fn heading_for_point_from_element(element: &Element, aabb: Bounds, p: Point) -> Heading {
    const SEARCH_CONE_MULTIPLIER: f64 = 2.0;

    if element.kind == "diamond" {
        return heading_for_point_from_diamond_element(element, aabb, p);
    }

    let mid = get_center_for_bounds(aabb);
    let top_left = point_scale_from_origin([aabb[0], aabb[1]], mid, SEARCH_CONE_MULTIPLIER);
    let top_right = point_scale_from_origin([aabb[2], aabb[1]], mid, SEARCH_CONE_MULTIPLIER);
    let bottom_left = point_scale_from_origin([aabb[0], aabb[3]], mid, SEARCH_CONE_MULTIPLIER);
    let bottom_right = point_scale_from_origin([aabb[2], aabb[3]], mid, SEARCH_CONE_MULTIPLIER);

    if triangle_includes_point([top_left, top_right, mid], p) {
        HEADING_UP
    } else if triangle_includes_point([top_right, bottom_right, mid], p) {
        HEADING_RIGHT
    } else if triangle_includes_point([bottom_right, bottom_left, mid], p) {
        HEADING_DOWN
    } else {
        HEADING_LEFT
    }
}
