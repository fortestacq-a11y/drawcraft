use crate::point::{point_from, Point};
use crate::segment::{line_segment, line_segment_intersection_points, LineSegment};

pub type Rectangle = [Point; 2];

#[inline]
pub fn rectangle(top_left: Point, bottom_right: Point) -> Rectangle {
    [top_left, bottom_right]
}

#[inline]
pub fn rectangle_from_coords(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Rectangle {
    [point_from(min_x, min_y), point_from(max_x, max_y)]
}

pub fn rectangle_intersect_line_segment(r: Rectangle, l: LineSegment) -> Vec<Point> {
    let sides = [
        line_segment(r[0], point_from(r[1][0], r[0][1])),
        line_segment(point_from(r[1][0], r[0][1]), r[1]),
        line_segment(r[1], point_from(r[0][0], r[1][1])),
        line_segment(point_from(r[0][0], r[1][1]), r[0]),
    ];
    sides
        .into_iter()
        .filter_map(|s| line_segment_intersection_points(l, s, None))
        .collect()
}

pub fn rectangle_intersect_rectangle(r1: Rectangle, r2: Rectangle) -> bool {
    let [[min_x1, min_y1], [max_x1, max_y1]] = r1;
    let [[min_x2, min_y2], [max_x2, max_y2]] = r2;
    min_x1 < max_x2 && max_x1 > min_x2 && min_y1 < max_y2 && max_y1 > min_y2
}
