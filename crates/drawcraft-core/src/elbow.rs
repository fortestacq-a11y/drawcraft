use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use drawcraft_math::{
    clamp, is_point_within_bounds, point_distance, point_scale_from_origin,
    rectangle_intersect_rectangle, vector_cross, vector_from_point, Point,
};

use crate::binding::{
    bind_point_to_snap_to_element_outline, find_bindable_target, get_binding_gap,
    get_global_fixed_point_for_bindable_element, get_heading_for_elbow_arrow_snap,
    is_bindable_element, normalize_linear_points, BASE_BINDING_GAP,
};
use crate::bounds::{aabb_for_element, Bounds};
use crate::element::Element;
use crate::heading::{
    compare_heading, flip_heading, heading_is_horizontal, vector_to_heading, Heading, HEADING_DOWN,
    HEADING_LEFT, HEADING_RIGHT, HEADING_UP,
};
use crate::shape::{get_arrowhead_size, ELBOW_ARROW_CORNER_RADIUS};

pub const BASE_PADDING: f64 = 40.0;
const DEDUP_THRESHOLD: f64 = 1.0;

#[derive(Clone)]
struct GridNode {
    col: usize,
    row: usize,
    pos: Point,
    g: f64,
    h: f64,
    f: f64,
    closed: bool,
    visited: bool,
    parent: Option<usize>,
}

struct Grid {
    cols: usize,
    rows: usize,
    nodes: Vec<GridNode>,
}

impl Grid {
    fn index(&self, col: usize, row: usize) -> usize {
        row * self.cols + col
    }

    fn point_to_index(&self, pt: Point) -> Option<usize> {
        self.nodes
            .iter()
            .position(|n| (n.pos[0] - pt[0]).abs() < 1e-6 && (n.pos[1] - pt[1]).abs() < 1e-6)
    }
}

fn common_aabb(aabbs: &[Bounds]) -> Bounds {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for a in aabbs {
        b[0] = b[0].min(a[0]);
        b[1] = b[1].min(a[1]);
        b[2] = b[2].max(a[2]);
        b[3] = b[3].max(a[3]);
    }
    b
}

fn offset_from_heading(heading: Heading, head: f64, side: f64) -> [f64; 4] {
    match heading {
        HEADING_UP => [head, side, side, side],
        HEADING_RIGHT => [side, head, side, side],
        HEADING_DOWN => [side, side, head, side],
        _ => [side, side, side, head],
    }
}

#[inline]
fn m_dist(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs()
}

#[inline]
fn point_inside_bounds_strict(p: Point, b: Bounds) -> bool {
    p[0] > b[0] && p[0] < b[2] && p[1] > b[1] && p[1] < b[3]
}

fn segment_crosses_bounds(a: Point, b: Point, bounds: Bounds) -> bool {
    rectangle_intersect_rectangle(
        [
            [a[0].min(b[0]), a[1].min(b[1])],
            [a[0].max(b[0]), a[1].max(b[1])],
        ],
        [[bounds[0], bounds[1]], [bounds[2], bounds[3]]],
    )
}

fn generate_dynamic_aabbs(
    a: Bounds,
    b: Bounds,
    common: Bounds,
    start_diff: [f64; 4],
    end_diff: [f64; 4],
    disable_side_hack: bool,
    start_el_bounds: Option<Bounds>,
    end_el_bounds: Option<Bounds>,
) -> [Bounds; 2] {
    let start_el = start_el_bounds.unwrap_or(a);
    let end_el = end_el_bounds.unwrap_or(b);
    let [su, sr, sd, sl] = start_diff;
    let [eu, er, ed, el] = end_diff;

    let first = [
        if a[0] > b[2] {
            if a[1] > b[3] || a[3] < b[1] {
                ((start_el[0] + end_el[2]) / 2.0).min(a[0] - sl)
            } else {
                (start_el[0] + end_el[2]) / 2.0
            }
        } else if a[0] > b[0] {
            a[0] - sl
        } else {
            common[0] - sl
        },
        if a[1] > b[3] {
            if a[0] > b[2] || a[2] < b[0] {
                ((start_el[1] + end_el[3]) / 2.0).min(a[1] - su)
            } else {
                (start_el[1] + end_el[3]) / 2.0
            }
        } else if a[1] > b[1] {
            a[1] - su
        } else {
            common[1] - su
        },
        if a[2] < b[0] {
            if a[1] > b[3] || a[3] < b[1] {
                ((start_el[2] + end_el[0]) / 2.0).max(a[2] + sr)
            } else {
                (start_el[2] + end_el[0]) / 2.0
            }
        } else if a[2] < b[2] {
            a[2] + sr
        } else {
            common[2] + sr
        },
        if a[3] < b[1] {
            if a[0] > b[2] || a[2] < b[0] {
                ((start_el[3] + end_el[1]) / 2.0).max(a[3] + sd)
            } else {
                (start_el[3] + end_el[1]) / 2.0
            }
        } else if a[3] < b[3] {
            a[3] + sd
        } else {
            common[3] + sd
        },
    ];

    let second = [
        if b[0] > a[2] {
            if b[1] > a[3] || b[3] < a[1] {
                ((end_el[0] + start_el[2]) / 2.0).min(b[0] - el)
            } else {
                (end_el[0] + start_el[2]) / 2.0
            }
        } else if b[0] > a[0] {
            b[0] - el
        } else {
            common[0] - el
        },
        if b[1] > a[3] {
            if b[0] > a[2] || b[2] < a[0] {
                ((end_el[1] + start_el[3]) / 2.0).min(b[1] - eu)
            } else {
                (end_el[1] + start_el[3]) / 2.0
            }
        } else if b[1] > a[1] {
            b[1] - eu
        } else {
            common[1] - eu
        },
        if b[2] < a[0] {
            if b[1] > a[3] || b[3] < a[1] {
                ((end_el[2] + start_el[0]) / 2.0).max(b[2] + er)
            } else {
                (end_el[2] + start_el[0]) / 2.0
            }
        } else if b[2] < a[2] {
            b[2] + er
        } else {
            common[2] + er
        },
        if b[3] < a[1] {
            if b[0] > a[2] || b[2] < a[0] {
                ((end_el[3] + start_el[1]) / 2.0).max(b[3] + ed)
            } else {
                (end_el[3] + start_el[1]) / 2.0
            }
        } else if b[3] < a[3] {
            b[3] + ed
        } else {
            common[3] + ed
        },
    ];

    let c = common_aabb(&[first, second]);
    if !disable_side_hack
        && (first[2] - first[0]) + (second[2] - second[0]) > (c[2] - c[0]) + 1e-11
        && (first[3] - first[1]) + (second[3] - second[1]) > (c[3] - c[1]) + 1e-11
    {
        let end_cx = (second[0] + second[2]) / 2.0;
        let end_cy = (second[1] + second[3]) / 2.0;
        if b[0] > a[2] && a[1] > b[3] {
            let cx = first[2] + (second[0] - first[2]) / 2.0;
            let cy = second[3] + (first[1] - second[3]) / 2.0;
            if vector_cross(
                [a[2] - end_cx, a[1] - end_cy],
                [a[0] - end_cx, a[3] - end_cy],
            ) > 0.0
            {
                return [
                    [first[0], first[1], cx, first[3]],
                    [cx, second[1], second[2], second[3]],
                ];
            }
            return [
                [first[0], cy, first[2], first[3]],
                [second[0], second[1], second[2], cy],
            ];
        } else if a[2] < b[0] && a[3] < b[1] {
            let cx = first[2] + (second[0] - first[2]) / 2.0;
            let cy = first[3] + (second[1] - first[3]) / 2.0;
            if vector_cross(
                [a[0] - end_cx, a[1] - end_cy],
                [a[2] - end_cx, a[3] - end_cy],
            ) > 0.0
            {
                return [
                    [first[0], first[1], first[2], cy],
                    [second[0], cy, second[2], second[3]],
                ];
            }
            return [
                [first[0], first[1], cx, first[3]],
                [cx, second[1], second[2], second[3]],
            ];
        } else if a[0] > b[2] && a[3] < b[1] {
            let cx = second[2] + (first[0] - second[2]) / 2.0;
            let cy = first[3] + (second[1] - first[3]) / 2.0;
            if vector_cross(
                [a[2] - end_cx, a[1] - end_cy],
                [a[0] - end_cx, a[3] - end_cy],
            ) > 0.0
            {
                return [
                    [cx, first[1], first[2], first[3]],
                    [second[0], second[1], cx, second[3]],
                ];
            }
            return [
                [first[0], first[1], first[2], cy],
                [second[0], cy, second[2], second[3]],
            ];
        } else if a[0] > b[2] && a[1] > b[3] {
            let cx = second[2] + (first[0] - second[2]) / 2.0;
            let cy = second[3] + (first[1] - second[3]) / 2.0;
            if vector_cross(
                [a[0] - end_cx, a[1] - end_cy],
                [a[2] - end_cx, a[3] - end_cy],
            ) > 0.0
            {
                return [
                    [cx, first[1], first[2], first[3]],
                    [second[0], second[1], cx, second[3]],
                ];
            }
            return [
                [first[0], cy, first[2], first[3]],
                [second[0], second[1], second[2], cy],
            ];
        }
    }

    [first, second]
}

fn get_dongle_position(bounds: Bounds, heading: Heading, p: Point) -> Point {
    match heading {
        HEADING_UP => [p[0], bounds[1]],
        HEADING_RIGHT => [bounds[2], p[1]],
        HEADING_DOWN => [p[0], bounds[3]],
        _ => [bounds[0], p[1]],
    }
}

fn calculate_grid(
    aabbs: &[Bounds],
    start: Point,
    start_heading: Heading,
    end: Point,
    end_heading: Heading,
    common: Bounds,
) -> Grid {
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    if start_heading == HEADING_LEFT || start_heading == HEADING_RIGHT {
        ys.push(start[1]);
    } else {
        xs.push(start[0]);
    }
    if end_heading == HEADING_LEFT || end_heading == HEADING_RIGHT {
        ys.push(end[1]);
    } else {
        xs.push(end[0]);
    }
    for aabb in aabbs {
        xs.push(aabb[0]);
        xs.push(aabb[2]);
        ys.push(aabb[1]);
        ys.push(aabb[3]);
    }
    xs.push(common[0]);
    xs.push(common[2]);
    ys.push(common[1]);
    ys.push(common[3]);

    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1e-9);

    let cols = xs.len();
    let rows = ys.len();
    let mut nodes = Vec::with_capacity(cols * rows);
    for (row, &y) in ys.iter().enumerate() {
        for (col, &x) in xs.iter().enumerate() {
            nodes.push(GridNode {
                col,
                row,
                pos: [x, y],
                g: 0.0,
                h: 0.0,
                f: 0.0,
                closed: false,
                visited: false,
                parent: None,
            });
        }
    }
    Grid { cols, rows, nodes }
}

fn estimate_segment_count(
    start: Point,
    end: Point,
    start_heading: Heading,
    end_heading: Heading,
) -> f64 {
    match end_heading {
        HEADING_RIGHT => match start_heading {
            HEADING_RIGHT => {
                if start[0] >= end[0] {
                    4.0
                } else if start[1] == end[1] {
                    0.0
                } else {
                    2.0
                }
            }
            HEADING_UP => {
                if start[1] > end[1] && start[0] < end[0] {
                    1.0
                } else {
                    3.0
                }
            }
            HEADING_DOWN => {
                if start[1] < end[1] && start[0] < end[0] {
                    1.0
                } else {
                    3.0
                }
            }
            _ => {
                if start[1] == end[1] {
                    4.0
                } else {
                    2.0
                }
            }
        },
        HEADING_LEFT => match start_heading {
            HEADING_RIGHT => {
                if start[1] == end[1] {
                    4.0
                } else {
                    2.0
                }
            }
            HEADING_UP => {
                if start[1] > end[1] && start[0] > end[0] {
                    1.0
                } else {
                    3.0
                }
            }
            HEADING_DOWN => {
                if start[1] < end[1] && start[0] > end[0] {
                    1.0
                } else {
                    3.0
                }
            }
            _ => {
                if start[0] <= end[0] {
                    4.0
                } else if start[1] == end[1] {
                    0.0
                } else {
                    2.0
                }
            }
        },
        HEADING_UP => match start_heading {
            HEADING_RIGHT => {
                if start[1] > end[1] && start[0] < end[0] {
                    1.0
                } else {
                    3.0
                }
            }
            HEADING_UP => {
                if start[1] >= end[1] {
                    4.0
                } else if start[0] == end[0] {
                    0.0
                } else {
                    2.0
                }
            }
            HEADING_DOWN => {
                if start[0] == end[0] {
                    4.0
                } else {
                    2.0
                }
            }
            _ => {
                if start[1] > end[1] && start[0] > end[0] {
                    1.0
                } else {
                    3.0
                }
            }
        },
        HEADING_DOWN => match start_heading {
            HEADING_RIGHT => {
                if start[1] < end[1] && start[0] < end[0] {
                    1.0
                } else {
                    3.0
                }
            }
            HEADING_UP => {
                if start[0] == end[0] {
                    4.0
                } else {
                    2.0
                }
            }
            HEADING_DOWN => {
                if start[1] <= end[1] {
                    4.0
                } else if start[0] == end[0] {
                    0.0
                } else {
                    2.0
                }
            }
            _ => {
                if start[1] < end[1] && start[0] > end[0] {
                    1.0
                } else {
                    3.0
                }
            }
        },
        _ => 0.0,
    }
}

#[derive(Copy, Clone, PartialEq)]
struct HeapItem {
    f: f64,
    idx: usize,
}

impl Eq for HeapItem {}

impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> Ordering {
        other.f.partial_cmp(&self.f).unwrap_or(Ordering::Equal)
    }
}

fn astar(
    start_idx: usize,
    end_idx: usize,
    grid: &mut Grid,
    start_heading: Heading,
    end_heading: Heading,
    aabbs: &[Bounds],
) -> Option<Vec<Point>> {
    let bend_multiplier = m_dist(grid.nodes[start_idx].pos, grid.nodes[end_idx].pos);
    let mut open = BinaryHeap::new();
    open.push(HeapItem {
        f: 0.0,
        idx: start_idx,
    });

    let dir_headings = [HEADING_UP, HEADING_RIGHT, HEADING_DOWN, HEADING_LEFT];

    while let Some(HeapItem { idx: curr_idx, .. }) = open.pop() {
        if grid.nodes[curr_idx].closed {
            continue;
        }
        if curr_idx == end_idx {
            let mut path = Vec::new();
            let mut cur = Some(curr_idx);
            while let Some(i) = cur {
                path.push(grid.nodes[i].pos);
                cur = grid.nodes[i].parent;
            }
            path.reverse();
            return Some(path);
        }

        grid.nodes[curr_idx].closed = true;
        let col = grid.nodes[curr_idx].col;
        let row = grid.nodes[curr_idx].row;
        let curr_pos = grid.nodes[curr_idx].pos;
        let curr_g = grid.nodes[curr_idx].g;
        let prev_dir = match grid.nodes[curr_idx].parent {
            Some(pidx) => vector_to_heading(vector_from_point(curr_pos, grid.nodes[pidx].pos)),
            None => start_heading,
        };
        let rev_dir = flip_heading(prev_dir);

        let neighbors = [
            if row > 0 {
                Some(grid.index(col, row - 1))
            } else {
                None
            },
            if col + 1 < grid.cols {
                Some(grid.index(col + 1, row))
            } else {
                None
            },
            if row + 1 < grid.rows {
                Some(grid.index(col, row + 1))
            } else {
                None
            },
            if col > 0 {
                Some(grid.index(col - 1, row))
            } else {
                None
            },
        ];

        for (dir_i, n_opt) in neighbors.into_iter().enumerate() {
            let Some(n_idx) = n_opt else { continue };
            if grid.nodes[n_idx].closed {
                continue;
            }
            let n_pos = grid.nodes[n_idx].pos;
            let half_pt = point_scale_from_origin(n_pos, curr_pos, 0.5);
            if aabbs
                .iter()
                .any(|b| point_inside_bounds_strict(half_pt, *b))
            {
                continue;
            }

            let n_heading = dir_headings[dir_i];
            let is_reverse = compare_heading(rev_dir, n_heading)
                || (n_idx == start_idx && compare_heading(n_heading, start_heading))
                || (n_idx == end_idx && compare_heading(n_heading, end_heading));
            if is_reverse {
                continue;
            }

            let dir_changed = !compare_heading(prev_dir, n_heading);
            let g_score = curr_g
                + m_dist(n_pos, curr_pos)
                + if dir_changed {
                    bend_multiplier.powi(3)
                } else {
                    0.0
                };

            let visited = grid.nodes[n_idx].visited;
            if !visited || g_score < grid.nodes[n_idx].g {
                let est_bends =
                    estimate_segment_count(n_pos, grid.nodes[end_idx].pos, n_heading, end_heading);
                let h =
                    m_dist(grid.nodes[end_idx].pos, n_pos) + est_bends * bend_multiplier.powi(2);
                grid.nodes[n_idx].visited = true;
                grid.nodes[n_idx].parent = Some(curr_idx);
                grid.nodes[n_idx].h = h;
                grid.nodes[n_idx].g = g_score;
                grid.nodes[n_idx].f = g_score + h;
                open.push(HeapItem {
                    f: grid.nodes[n_idx].f,
                    idx: n_idx,
                });
            }
        }
    }

    None
}

fn filter_short_segments(points: &[Point]) -> Vec<Point> {
    if points.len() < 4 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(points.len());
    for (i, &p) in points.iter().enumerate() {
        if i == 0 || i == points.len() - 1 || point_distance(points[i - 1], p) > DEDUP_THRESHOLD {
            out.push(p);
        }
    }
    out
}

fn get_elbow_corner_points(points: &[Point]) -> Vec<Point> {
    if points.len() <= 1 {
        return points.to_vec();
    }
    let mut prev_h = (points[0][1] - points[1][1]).abs() < (points[0][0] - points[1][0]).abs();
    let mut out = Vec::with_capacity(points.len());
    for (idx, &p) in points.iter().enumerate() {
        if idx == 0 || idx == points.len() - 1 {
            out.push(p);
            continue;
        }
        let next = points[idx + 1];
        let next_h = (p[1] - next[1]).abs() < (p[0] - next[0]).abs();
        if prev_h == next_h {
            prev_h = next_h;
            continue;
        }
        prev_h = next_h;
        out.push(p);
    }
    out
}

/// Computes an orthogonal elbow route between global start/end points (and optional bound shapes)
/// and updates `arrow.x`, `arrow.y`, `arrow.points`, `arrow.width`, `arrow.height`.
pub fn update_elbow_arrow_route(
    arrow: &mut Element,
    all_elements: &[Element],
    is_dragging: bool,
    zoom: f64,
) {
    let pts = arrow.points.as_deref().unwrap_or(&[]);
    if pts.len() < 2 {
        return;
    }

    let orig_start = [arrow.x + pts[0][0], arrow.y + pts[0][1]];
    let orig_end = [
        arrow.x + pts[pts.len() - 1][0],
        arrow.y + pts[pts.len() - 1][1],
    ];

    let by_id: HashMap<&str, &Element> = all_elements
        .iter()
        .filter(|e| !e.is_deleted)
        .map(|e| (e.id.as_str(), e))
        .collect();

    let start_target = if is_dragging {
        find_bindable_target(all_elements, orig_start, zoom, Some(&arrow.id))
            .map(|i| &all_elements[i])
    } else {
        arrow
            .start_binding
            .as_ref()
            .and_then(|b| by_id.get(b.element_id.as_str()).copied())
            .filter(|e| is_bindable_element(e))
    };

    let end_target = if is_dragging {
        find_bindable_target(all_elements, orig_end, zoom, Some(&arrow.id))
            .map(|i| &all_elements[i])
    } else {
        arrow
            .end_binding
            .as_ref()
            .and_then(|b| by_id.get(b.element_id.as_str()).copied())
            .filter(|e| is_bindable_element(e))
    };

    let start_global = if is_dragging {
        start_target
            .map(|el| bind_point_to_snap_to_element_outline(arrow, el, true, zoom, None, true))
            .unwrap_or(orig_start)
    } else {
        match (start_target, arrow.start_binding.as_ref()) {
            (Some(el), Some(b)) => get_global_fixed_point_for_bindable_element(b.fixed_point, el),
            _ => orig_start,
        }
    };

    let end_global = if is_dragging {
        end_target
            .map(|el| bind_point_to_snap_to_element_outline(arrow, el, false, zoom, None, true))
            .unwrap_or(orig_end)
    } else {
        match (end_target, arrow.end_binding.as_ref()) {
            (Some(el), Some(b)) => get_global_fixed_point_for_bindable_element(b.fixed_point, el),
            _ => orig_end,
        }
    };

    let start_aabb = start_target.map(|e| aabb_for_element(e, None));
    let end_aabb = end_target.map(|e| aabb_for_element(e, None));
    let start_heading = get_heading_for_elbow_arrow_snap(
        start_global,
        end_global,
        start_target,
        start_aabb,
        orig_start,
        zoom,
    );
    let end_heading = get_heading_for_elbow_arrow_snap(
        end_global,
        start_global,
        end_target,
        end_aabb,
        orig_end,
        zoom,
    );

    // Try 1-corner / 2-corner simple route first when both ends are bound to different shapes
    let mut routed: Option<Vec<Point>> = None;
    if let (Some(st), Some(et)) = (start_target, end_target) {
        let one_corner = heading_is_horizontal(start_heading) != heading_is_horizontal(end_heading);
        if st.id != et.id
            && (one_corner || compare_heading(start_heading, flip_heading(end_heading)))
        {
            let ahead = (end_global[0] - start_global[0]) * start_heading[0] as f64
                + (end_global[1] - start_global[1]) * start_heading[1] as f64;
            let (first_leg, last_leg) = if one_corner {
                (
                    ahead,
                    (start_global[0] - end_global[0]) * end_heading[0] as f64
                        + (start_global[1] - end_global[1]) * end_heading[1] as f64,
                )
            } else {
                let mut fl = ahead / 2.0;
                if arrow.start_arrowhead.is_some() != arrow.end_arrowhead.is_some() {
                    let head_leg = (ahead / 2.0)
                        .max(BASE_PADDING.min(ahead - ELBOW_ARROW_CORNER_RADIUS * 2.0));
                    fl = if arrow.start_arrowhead.is_some() {
                        head_leg
                    } else {
                        ahead - head_leg
                    };
                }
                (fl, ahead - fl)
            };

            let min_first = (ELBOW_ARROW_CORNER_RADIUS / 2.0).max(
                arrow
                    .start_arrowhead
                    .as_deref()
                    .map(get_arrowhead_size)
                    .unwrap_or(0.0),
            );
            let min_last = (ELBOW_ARROW_CORNER_RADIUS / 2.0).max(
                arrow
                    .end_arrowhead
                    .as_deref()
                    .map(get_arrowhead_size)
                    .unwrap_or(0.0),
            );
            if first_leg > min_first && last_leg > min_last {
                let first_turn = [
                    start_global[0] + start_heading[0] as f64 * first_leg,
                    start_global[1] + start_heading[1] as f64 * first_leg,
                ];
                let last_turn = [
                    end_global[0] + end_heading[0] as f64 * last_leg,
                    end_global[1] + end_heading[1] as f64 * last_leg,
                ];
                let sg = get_binding_gap(st);
                let eg = get_binding_gap(et);
                let sb = aabb_for_element(st, Some([sg, sg, sg, sg]));
                let eb = aabb_for_element(et, Some([eg, eg, eg, eg]));
                if !segment_crosses_bounds(start_global, first_turn, eb)
                    && !segment_crosses_bounds(first_turn, last_turn, sb)
                    && !segment_crosses_bounds(first_turn, last_turn, eb)
                    && !segment_crosses_bounds(last_turn, end_global, sb)
                {
                    routed = Some(vec![start_global, first_turn, last_turn, end_global]);
                }
            }
        }
    }

    if routed.is_none() {
        let spb = [
            start_global[0] - 2.0,
            start_global[1] - 2.0,
            start_global[0] + 2.0,
            start_global[1] + 2.0,
        ];
        let epb = [
            end_global[0] - 2.0,
            end_global[1] - 2.0,
            end_global[0] + 2.0,
            end_global[1] + 2.0,
        ];
        let seb = start_target.map_or(spb, |st| {
            let head = get_binding_gap(st)
                * if arrow.start_arrowhead.is_some() {
                    6.0
                } else {
                    2.0
                };
            aabb_for_element(st, Some(offset_from_heading(start_heading, head, 1.0)))
        });
        let eeb = end_target.map_or(epb, |et| {
            let head = get_binding_gap(et)
                * if arrow.end_arrowhead.is_some() {
                    6.0
                } else {
                    2.0
                };
            aabb_for_element(et, Some(offset_from_heading(end_heading, head, 1.0)))
        });
        let bounds_overlap = point_inside_bounds_strict(
            start_global,
            end_target.map_or(epb, |et| {
                aabb_for_element(
                    et,
                    Some(offset_from_heading(end_heading, BASE_PADDING, BASE_PADDING)),
                )
            }),
        ) || point_inside_bounds_strict(
            end_global,
            start_target.map_or(spb, |st| {
                aabb_for_element(
                    st,
                    Some(offset_from_heading(
                        start_heading,
                        BASE_PADDING,
                        BASE_PADDING,
                    )),
                )
            }),
        );
        let common_pair = if bounds_overlap {
            [spb, epb]
        } else {
            [seb, eeb]
        };
        let common = common_aabb(&common_pair);
        let no_targets = start_target.is_none() && end_target.is_none();
        let dyn_aabbs = generate_dynamic_aabbs(
            if bounds_overlap { spb } else { seb },
            if bounds_overlap { epb } else { eeb },
            common,
            if bounds_overlap {
                offset_from_heading(
                    start_heading,
                    if no_targets { 0.0 } else { BASE_PADDING },
                    0.0,
                )
            } else {
                let h = if no_targets {
                    0.0
                } else {
                    BASE_PADDING
                        - BASE_BINDING_GAP
                            * if arrow.start_arrowhead.is_some() {
                                6.0
                            } else {
                                2.0
                            }
                };
                offset_from_heading(start_heading, h, BASE_PADDING)
            },
            if bounds_overlap {
                offset_from_heading(
                    end_heading,
                    if no_targets { 0.0 } else { BASE_PADDING },
                    0.0,
                )
            } else {
                let h = if no_targets {
                    0.0
                } else {
                    BASE_PADDING
                        - BASE_BINDING_GAP
                            * if arrow.end_arrowhead.is_some() {
                                6.0
                            } else {
                                2.0
                            }
                };
                offset_from_heading(end_heading, h, BASE_PADDING)
            },
            bounds_overlap,
            start_aabb,
            end_aabb,
        );

        let start_dongle = get_dongle_position(dyn_aabbs[0], start_heading, start_global);
        let end_dongle = get_dongle_position(dyn_aabbs[1], end_heading, end_global);
        let mut grid = calculate_grid(
            &dyn_aabbs,
            start_dongle,
            start_heading,
            end_dongle,
            end_heading,
            common,
        );
        let sd_idx = grid.point_to_index(start_dongle);
        let ed_idx = grid.point_to_index(end_dongle);
        if end_target.is_some() {
            if let Some(en) = grid.point_to_index(end_global) {
                if Some(en) != ed_idx {
                    grid.nodes[en].closed = true;
                }
            }
        }
        if arrow.start_binding.is_some() {
            if let Some(sn) = grid.point_to_index(start_global) {
                if Some(sn) != sd_idx {
                    grid.nodes[sn].closed = true;
                }
            }
        }

        let dongle_overlap = is_point_within_bounds(
            [dyn_aabbs[1][0] + 1e-6, dyn_aabbs[1][1] + 1e-6],
            start_dongle,
            [dyn_aabbs[1][2] - 1e-6, dyn_aabbs[1][3] - 1e-6],
        ) || is_point_within_bounds(
            [dyn_aabbs[0][0] + 1e-6, dyn_aabbs[0][1] + 1e-6],
            end_dongle,
            [dyn_aabbs[0][2] - 1e-6, dyn_aabbs[0][3] - 1e-6],
        );

        if let (Some(si), Some(ei)) = (sd_idx, ed_idx) {
            let obs: &[Bounds] = if dongle_overlap { &[] } else { &dyn_aabbs };
            if let Some(mut pts_path) = astar(si, ei, &mut grid, start_heading, end_heading, obs) {
                if !is_exact_same(pts_path[0], start_global) {
                    pts_path.insert(0, start_global);
                }
                if pts_path
                    .last()
                    .is_some_and(|p| !is_exact_same(*p, end_global))
                {
                    pts_path.push(end_global);
                }
                routed = Some(pts_path);
            }
        }
    }

    let final_global = match routed {
        Some(raw) if raw.len() >= 2 => get_elbow_corner_points(&filter_short_segments(&raw)),
        _ => vec![start_global, end_global],
    };

    let ox = clamp(final_global[0][0], -1e6, 1e6);
    let oy = clamp(final_global[0][1], -1e6, 1e6);
    let local_pts: Vec<[f64; 2]> = final_global
        .iter()
        .map(|p| [clamp(p[0] - ox, -1e6, 1e6), clamp(p[1] - oy, -1e6, 1e6)])
        .collect();
    arrow.x = ox;
    arrow.y = oy;
    arrow.points = Some(local_pts);
    normalize_linear_points(arrow);
}

#[inline]
fn is_exact_same(a: Point, b: Point) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}
