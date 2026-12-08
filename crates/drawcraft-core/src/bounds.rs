use drawcraft_math::{
    curve, curve_catmull_rom_cubic_approx_points, curve_offset_points, line_segment, point_from,
    point_rotate_rads, Curve, LineSegment, Point,
};
use drawcraft_rough::{points_on_bezier_curves, Op};

use crate::collision::deconstruct_linear_or_freedraw_element;
use crate::constants::{
    DEFAULT_TRANSFORM_HANDLE_SPACING, ROTATION_RESIZE_HANDLE_GAP, SIDE_RESIZING_THRESHOLD,
    TRANSFORM_HANDLE_SIZE_MOUSE,
};
use crate::element::Element;
use crate::shape::{generate_element_shape, get_curve_path_ops, get_freedraw_outline_points};
use crate::text::{get_bound_text_position_on_arrow, get_container_element};

/// `[min_x, min_y, max_x, max_y]`
pub type Bounds = [f64; 4];

/// `[x1, y1, x2, y2, cx, cy]`
pub type AbsoluteCoords = [f64; 6];

/// `[x, y, width, height]`
pub type TransformHandle = [f64; 4];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TransformHandleDirection {
    N,
    S,
    W,
    E,
    Nw,
    Ne,
    Sw,
    Se,
}

impl TransformHandleDirection {
    pub fn includes_n(self) -> bool {
        matches!(self, Self::N | Self::Nw | Self::Ne)
    }
    pub fn includes_s(self) -> bool {
        matches!(self, Self::S | Self::Sw | Self::Se)
    }
    pub fn includes_w(self) -> bool {
        matches!(self, Self::W | Self::Nw | Self::Sw)
    }
    pub fn includes_e(self) -> bool {
        matches!(self, Self::E | Self::Ne | Self::Se)
    }
    pub fn is_side(self) -> bool {
        matches!(self, Self::N | Self::S | Self::W | Self::E)
    }
    pub fn is_corner(self) -> bool {
        !self.is_side()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TransformHandleType {
    Dir(TransformHandleDirection),
    Rotation,
}

#[derive(Clone, Debug, Default)]
pub struct TransformHandles {
    pub n: Option<TransformHandle>,
    pub s: Option<TransformHandle>,
    pub w: Option<TransformHandle>,
    pub e: Option<TransformHandle>,
    pub nw: Option<TransformHandle>,
    pub ne: Option<TransformHandle>,
    pub sw: Option<TransformHandle>,
    pub se: Option<TransformHandle>,
    pub rotation: Option<TransformHandle>,
}

impl TransformHandles {
    pub fn iter(&self) -> impl Iterator<Item = (TransformHandleType, TransformHandle)> {
        [
            self.n
                .map(|h| (TransformHandleType::Dir(TransformHandleDirection::N), h)),
            self.s
                .map(|h| (TransformHandleType::Dir(TransformHandleDirection::S), h)),
            self.w
                .map(|h| (TransformHandleType::Dir(TransformHandleDirection::W), h)),
            self.e
                .map(|h| (TransformHandleType::Dir(TransformHandleDirection::E), h)),
            self.nw
                .map(|h| (TransformHandleType::Dir(TransformHandleDirection::Nw), h)),
            self.ne
                .map(|h| (TransformHandleType::Dir(TransformHandleDirection::Ne), h)),
            self.sw
                .map(|h| (TransformHandleType::Dir(TransformHandleDirection::Sw), h)),
            self.se
                .map(|h| (TransformHandleType::Dir(TransformHandleDirection::Se), h)),
            self.rotation.map(|h| (TransformHandleType::Rotation, h)),
        ]
        .into_iter()
        .flatten()
    }
}

/// Vertices of a triangle element in local coordinates `[top_x, top_y, right_x, right_y, left_x, left_y]`.
pub fn get_triangle_points(element: &Element) -> [f64; 6] {
    [
        element.width / 2.0,
        0.0,
        element.width,
        element.height,
        0.0,
        element.height,
    ]
}

/// Port of `getDiamondPoints` from `packages/element/src/bounds.ts`.
pub fn get_diamond_points(element: &Element) -> [f64; 8] {
    let top_x = (element.width / 2.0).floor() + 1.0;
    let top_y = 0.0;
    let right_x = element.width;
    let right_y = (element.height / 2.0).floor() + 1.0;
    let bottom_x = top_x;
    let bottom_y = element.height;
    let left_x = 0.0;
    let left_y = right_y;
    [
        top_x, top_y, right_x, right_y, bottom_x, bottom_y, left_x, left_y,
    ]
}

fn bezier_value_for_t(t: f64, p0: f64, p1: f64, p2: f64, p3: f64) -> f64 {
    let one_t = 1.0 - t;
    one_t * one_t * one_t * p0
        + 3.0 * one_t * one_t * t * p1
        + 3.0 * one_t * t * t * p2
        + t * t * t * p3
}

fn solve_quadratic_extrema(p0: f64, p1: f64, p2: f64, p3: f64) -> [Option<f64>; 2] {
    let i = p1 - p0;
    let j = p2 - p1;
    let k = p3 - p2;

    let a = 3.0 * i - 6.0 * j + 3.0 * k;
    let b = 6.0 * j - 6.0 * i;
    let c = 3.0 * i;

    let sqrt_part = b * b - 4.0 * a * c;
    if sqrt_part < 0.0 {
        return [None, None];
    }

    let (t1, t2) = if a == 0.0 {
        let t = if b == 0.0 { f64::INFINITY } else { -c / b };
        (t, t)
    } else {
        let s = sqrt_part.sqrt();
        ((-b + s) / (2.0 * a), (-b - s) / (2.0 * a))
    };

    let s1 = if (0.0..=1.0).contains(&t1) {
        Some(bezier_value_for_t(t1, p0, p1, p2, p3))
    } else {
        None
    };
    let s2 = if (0.0..=1.0).contains(&t2) {
        Some(bezier_value_for_t(t2, p0, p1, p2, p3))
    } else {
        None
    };
    [s1, s2]
}

pub fn get_cubic_bezier_curve_bound(p0: Point, p1: Point, p2: Point, p3: Point) -> Bounds {
    let sol_x = solve_quadratic_extrema(p0[0], p1[0], p2[0], p3[0]);
    let sol_y = solve_quadratic_extrema(p0[1], p1[1], p2[1], p3[1]);

    let mut min_x = p0[0].min(p3[0]);
    let mut max_x = p0[0].max(p3[0]);
    for x in sol_x.into_iter().flatten() {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
    }

    let mut min_y = p0[1].min(p3[1]);
    let mut max_y = p0[1].max(p3[1]);
    for y in sol_y.into_iter().flatten() {
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }

    [min_x, min_y, max_x, max_y]
}

/// Port of `getMinMaxXYFromCurvePathOps` from `packages/element/src/bounds.ts`.
pub fn get_min_max_xy_from_curve_path_ops(
    ops: &[Op],
    transform_xy: Option<&dyn Fn(Point) -> Point>,
) -> Bounds {
    let mut current_p = [0.0, 0.0];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for op in ops {
        match *op {
            Op::Move(x, y) => {
                current_p = [x, y];
            }
            Op::BCurveTo(x1, y1, x2, y2, x3, y3) => {
                let p0 = transform_xy.map_or(current_p, |f| f(current_p));
                let p1 = transform_xy.map_or([x1, y1], |f| f([x1, y1]));
                let p2 = transform_xy.map_or([x2, y2], |f| f([x2, y2]));
                let p3 = transform_xy.map_or([x3, y3], |f| f([x3, y3]));
                current_p = [x3, y3];
                let [bx1, by1, bx2, by2] = get_cubic_bezier_curve_bound(p0, p1, p2, p3);
                min_x = min_x.min(bx1);
                min_y = min_y.min(by1);
                max_x = max_x.max(bx2);
                max_y = max_y.max(by2);
            }
            Op::LineTo(x, y) => {
                let p0 = transform_xy.map_or(current_p, |f| f(current_p));
                let p1 = transform_xy.map_or([x, y], |f| f([x, y]));
                current_p = [x, y];
                min_x = min_x.min(p0[0]).min(p1[0]);
                min_y = min_y.min(p0[1]).min(p1[1]);
                max_x = max_x.max(p0[0]).max(p1[0]);
                max_y = max_y.max(p0[1]).max(p1[1]);
            }
        }
    }

    [min_x, min_y, max_x, max_y]
}

/// Port of `getElementAbsoluteCoords` (unrotated coords `[x1, y1, x2, y2, cx, cy]`).
pub fn get_element_absolute_coords(element: &Element) -> AbsoluteCoords {
    if element.is_freedraw() {
        if let Some(points) = &element.points {
            if !points.is_empty() {
                let [min_x, min_y, max_x, max_y] = bounds_of_points(points);
                let x1 = element.x + min_x;
                let y1 = element.y + min_y;
                let x2 = element.x + max_x;
                let y2 = element.y + max_y;
                return [x1, y1, x2, y2, (x1 + x2) / 2.0, (y1 + y2) / 2.0];
            }
        }
    } else if element.is_linear() {
        if let Some(points) = &element.points {
            if points.len() >= 2 {
                if let Some(shape) = generate_element_shape(element) {
                    let ops = get_curve_path_ops(&shape);
                    let [min_x, min_y, max_x, max_y] =
                        get_min_max_xy_from_curve_path_ops(ops, None);
                    if min_x.is_finite()
                        && min_y.is_finite()
                        && max_x.is_finite()
                        && max_y.is_finite()
                    {
                        let x1 = element.x + min_x;
                        let y1 = element.y + min_y;
                        let x2 = element.x + max_x;
                        let y2 = element.y + max_y;
                        return [x1, y1, x2, y2, (x1 + x2) / 2.0, (y1 + y2) / 2.0];
                    }
                }
            }
            if !points.is_empty() {
                let [min_x, min_y, max_x, max_y] = bounds_of_points(points);
                let x1 = element.x + min_x;
                let y1 = element.y + min_y;
                let x2 = element.x + max_x;
                let y2 = element.y + max_y;
                return [x1, y1, x2, y2, (x1 + x2) / 2.0, (y1 + y2) / 2.0];
            }
        }
    }
    [
        element.x,
        element.y,
        element.x + element.width,
        element.y + element.height,
        element.x + element.width / 2.0,
        element.y + element.height / 2.0,
    ]
}

#[inline]
pub fn element_center_point(element: &Element) -> Point {
    let [_, _, _, _, cx, cy] = get_element_absolute_coords(element);
    [cx, cy]
}

#[inline]
pub fn get_center_for_bounds(bounds: Bounds) -> Point {
    [(bounds[0] + bounds[2]) / 2.0, (bounds[1] + bounds[3]) / 2.0]
}

/// Port of `ElementBounds.calculateBounds` from `packages/element/src/bounds.ts`.
pub fn get_element_bounds(element: &Element, non_rotated: bool) -> Bounds {
    let [x1, y1, x2, y2, cx, cy] = get_element_absolute_coords(element);
    let angle = if non_rotated { 0.0 } else { element.angle };
    if angle == 0.0 {
        return [x1, y1, x2, y2];
    }
    let center = point_from(cx, cy);
    match element.kind.as_str() {
        "freedraw" => {
            let points = element.points.as_deref().unwrap_or(&[]);
            if points.is_empty() {
                return rotate_rect_corners_bounds(x1, y1, x2, y2, center, angle);
            }
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for p in points {
                let rp = point_rotate_rads([element.x + p[0], element.y + p[1]], center, angle);
                min_x = min_x.min(rp[0]);
                min_y = min_y.min(rp[1]);
                max_x = max_x.max(rp[0]);
                max_y = max_y.max(rp[1]);
            }
            [min_x, min_y, max_x, max_y]
        }
        "line" | "arrow" => {
            let points = element.points.as_deref().unwrap_or(&[]);
            if points.len() < 2 {
                if let Some(p0) = points.first() {
                    let rp =
                        point_rotate_rads([element.x + p0[0], element.y + p0[1]], center, angle);
                    return [rp[0], rp[1], rp[0], rp[1]];
                }
                return rotate_rect_corners_bounds(x1, y1, x2, y2, center, angle);
            }
            if let Some(shape) = generate_element_shape(element) {
                let ops = get_curve_path_ops(&shape);
                let transform = |p: Point| {
                    point_rotate_rads([element.x + p[0], element.y + p[1]], center, angle)
                };
                let [lx1, ly1, lx2, ly2] =
                    get_min_max_xy_from_curve_path_ops(ops, Some(&transform));
                if lx1.is_finite() && ly1.is_finite() && lx2.is_finite() && ly2.is_finite() {
                    return [lx1, ly1, lx2, ly2];
                }
            }
            rotate_rect_corners_bounds(x1, y1, x2, y2, center, angle)
        }
        "triangle" => {
            let [tx, ty, rx, ry, lx, ly] = get_triangle_points(element);
            let pts = [
                point_rotate_rads([element.x + tx, element.y + ty], center, angle),
                point_rotate_rads([element.x + rx, element.y + ry], center, angle),
                point_rotate_rads([element.x + lx, element.y + ly], center, angle),
            ];
            bounds_of_points(&pts)
        }
        "diamond" => {
            let pts = [
                point_rotate_rads([cx, y1], center, angle),
                point_rotate_rads([cx, y2], center, angle),
                point_rotate_rads([x1, cy], center, angle),
                point_rotate_rads([x2, cy], center, angle),
            ];
            bounds_of_points(&pts)
        }
        "ellipse" => {
            let w = (x2 - x1) / 2.0;
            let h = (y2 - y1) / 2.0;
            let (sin, cos) = angle.sin_cos();
            let ww = (w * cos).hypot(h * sin);
            let hh = (h * cos).hypot(w * sin);
            [cx - ww, cy - hh, cx + ww, cy + hh]
        }
        _ => rotate_rect_corners_bounds(x1, y1, x2, y2, center, angle),
    }
}

fn rotate_rect_corners_bounds(
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    center: Point,
    angle: f64,
) -> Bounds {
    let pts = [
        point_rotate_rads([x1, y1], center, angle),
        point_rotate_rads([x1, y2], center, angle),
        point_rotate_rads([x2, y2], center, angle),
        point_rotate_rads([x2, y1], center, angle),
    ];
    bounds_of_points(&pts)
}

/// Port of `aabbForElement` from `packages/element/src/bounds.ts` with `[top, right, down, left]` offset.
pub fn aabb_for_element(element: &Element, offset: Option<[f64; 4]>) -> Bounds {
    let center = element_center_point(element);
    let b = rotate_rect_corners_bounds(
        element.x,
        element.y,
        element.x + element.width,
        element.y + element.height,
        center,
        element.angle,
    );
    if let Some([top, right, down, left]) = offset {
        [b[0] - left, b[1] - top, b[2] + right, b[3] + down]
    } else {
        b
    }
}

fn bounds_of_points(pts: &[Point]) -> Bounds {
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
    [min_x, min_y, max_x, max_y]
}

/// Port of `getCommonBounds` from `packages/element/src/bounds.ts`.
pub fn get_common_bounds<'a>(elements: impl IntoIterator<Item = &'a Element>) -> Option<Bounds> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut any = false;
    for el in elements {
        if el.is_deleted {
            continue;
        }
        let [x1, y1, x2, y2] = get_element_bounds(el, false);
        min_x = min_x.min(x1);
        min_y = min_y.min(y1);
        max_x = max_x.max(x2);
        max_y = max_y.max(y2);
        any = true;
    }
    if any {
        Some([min_x, min_y, max_x, max_y])
    } else {
        None
    }
}

/// Port of `deconstructRectanguloidElement` from `packages/element/src/utils.ts`.
pub fn deconstruct_rectanguloid_element(
    element: &Element,
    offset: f64,
) -> (Vec<LineSegment>, Vec<Curve>) {
    let mut radius = element.corner_radius(element.width.min(element.height));
    if radius == 0.0 {
        radius = 0.01;
    }
    let r = [
        [element.x, element.y],
        [element.x + element.width, element.y + element.height],
    ];
    let top = line_segment([r[0][0] + radius, r[0][1]], [r[1][0] - radius, r[0][1]]);
    let right = line_segment([r[1][0], r[0][1] + radius], [r[1][0], r[1][1] - radius]);
    let bottom = line_segment([r[0][0] + radius, r[1][1]], [r[1][0] - radius, r[1][1]]);
    let left = line_segment([r[0][0], r[1][1] - radius], [r[0][0], r[0][1] + radius]);

    let base_corners = [
        curve(
            left[1],
            [
                left[1][0] + (2.0 / 3.0) * (r[0][0] - left[1][0]),
                left[1][1] + (2.0 / 3.0) * (r[0][1] - left[1][1]),
            ],
            [
                top[0][0] + (2.0 / 3.0) * (r[0][0] - top[0][0]),
                top[0][1] + (2.0 / 3.0) * (r[0][1] - top[0][1]),
            ],
            top[0],
        ),
        curve(
            top[1],
            [
                top[1][0] + (2.0 / 3.0) * (r[1][0] - top[1][0]),
                top[1][1] + (2.0 / 3.0) * (r[0][1] - top[1][1]),
            ],
            [
                right[0][0] + (2.0 / 3.0) * (r[1][0] - right[0][0]),
                right[0][1] + (2.0 / 3.0) * (r[0][1] - right[0][1]),
            ],
            right[0],
        ),
        curve(
            right[1],
            [
                right[1][0] + (2.0 / 3.0) * (r[1][0] - right[1][0]),
                right[1][1] + (2.0 / 3.0) * (r[1][1] - right[1][1]),
            ],
            [
                bottom[1][0] + (2.0 / 3.0) * (r[1][0] - bottom[1][0]),
                bottom[1][1] + (2.0 / 3.0) * (r[1][1] - bottom[1][1]),
            ],
            bottom[1],
        ),
        curve(
            bottom[0],
            [
                bottom[0][0] + (2.0 / 3.0) * (r[0][0] - bottom[0][0]),
                bottom[0][1] + (2.0 / 3.0) * (r[1][1] - bottom[0][1]),
            ],
            [
                left[0][0] + (2.0 / 3.0) * (r[0][0] - left[0][0]),
                left[0][1] + (2.0 / 3.0) * (r[1][1] - left[0][1]),
            ],
            left[0],
        ),
    ];

    let corners: [Vec<Curve>; 4] = if offset > 0.0 {
        [
            curve_catmull_rom_cubic_approx_points(
                &curve_offset_points(base_corners[0], offset, 50),
                0.5,
            ),
            curve_catmull_rom_cubic_approx_points(
                &curve_offset_points(base_corners[1], offset, 50),
                0.5,
            ),
            curve_catmull_rom_cubic_approx_points(
                &curve_offset_points(base_corners[2], offset, 50),
                0.5,
            ),
            curve_catmull_rom_cubic_approx_points(
                &curve_offset_points(base_corners[3], offset, 50),
                0.5,
            ),
        ]
    } else {
        [
            vec![base_corners[0]],
            vec![base_corners[1]],
            vec![base_corners[2]],
            vec![base_corners[3]],
        ]
    };

    let sides = match (
        corners[0].last().zip(corners[1].first()),
        corners[1].last().zip(corners[2].first()),
        corners[2].last().zip(corners[3].first()),
        corners[3].last().zip(corners[0].first()),
    ) {
        (Some((a0, b1)), Some((a1, b2)), Some((a2, b3)), Some((a3, b0))) => vec![
            line_segment(a0[3], b1[0]),
            line_segment(a1[3], b2[0]),
            line_segment(a2[3], b3[0]),
            line_segment(a3[3], b0[0]),
        ],
        _ => Vec::new(),
    };

    (sides, corners.into_iter().flatten().collect())
}

/// Deconstructs a triangle element into its 3 edges (with optional outward `offset` for binding).
pub fn deconstruct_triangle_element(
    element: &Element,
    offset: f64,
) -> (Vec<LineSegment>, Vec<Curve>) {
    let [tx, ty, rx, ry, lx, ly] = get_triangle_points(element);
    let centroid = [
        element.x + (tx + rx + lx) / 3.0,
        element.y + (ty + ry + ly) / 3.0,
    ];
    let expand = |p: Point| -> Point {
        if offset == 0.0 {
            return p;
        }
        let dx = p[0] - centroid[0];
        let dy = p[1] - centroid[1];
        let len = dx.hypot(dy);
        if len < 1e-6 {
            p
        } else {
            [p[0] + dx / len * offset, p[1] + dy / len * offset]
        }
    };
    let top = expand([element.x + tx, element.y + ty]);
    let right = expand([element.x + rx, element.y + ry]);
    let left = expand([element.x + lx, element.y + ly]);
    (
        vec![
            line_segment(top, right),
            line_segment(right, left),
            line_segment(left, top),
        ],
        Vec::new(),
    )
}

/// Port of `deconstructDiamondElement` from `packages/element/src/utils.ts`.
pub fn deconstruct_diamond_element(
    element: &Element,
    offset: f64,
) -> (Vec<LineSegment>, Vec<Curve>) {
    let [top_x, top_y, right_x, right_y, bottom_x, bottom_y, left_x, left_y] =
        get_diamond_points(element);
    let vertical_radius = if element.roundness.is_some() {
        element.corner_radius((top_x - left_x).abs())
    } else {
        (top_x - left_x) * 0.01
    };
    let horizontal_radius = if element.roundness.is_some() {
        element.corner_radius((right_y - top_y).abs())
    } else {
        (right_y - top_y) * 0.01
    };

    let top = [element.x + top_x, element.y + top_y];
    let right = [element.x + right_x, element.y + right_y];
    let bottom = [element.x + bottom_x, element.y + bottom_y];
    let left = [element.x + left_x, element.y + left_y];

    let base_corners = [
        curve(
            [right[0] - vertical_radius, right[1] - horizontal_radius],
            right,
            right,
            [right[0] - vertical_radius, right[1] + horizontal_radius],
        ),
        curve(
            [bottom[0] + vertical_radius, bottom[1] - horizontal_radius],
            bottom,
            bottom,
            [bottom[0] - vertical_radius, bottom[1] - horizontal_radius],
        ),
        curve(
            [left[0] + vertical_radius, left[1] + horizontal_radius],
            left,
            left,
            [left[0] + vertical_radius, left[1] - horizontal_radius],
        ),
        curve(
            [top[0] - vertical_radius, top[1] + horizontal_radius],
            top,
            top,
            [top[0] + vertical_radius, top[1] + horizontal_radius],
        ),
    ];

    let corners: [Vec<Curve>; 4] = if offset > 0.0 {
        [
            curve_catmull_rom_cubic_approx_points(
                &curve_offset_points(base_corners[0], offset, 50),
                0.5,
            ),
            curve_catmull_rom_cubic_approx_points(
                &curve_offset_points(base_corners[1], offset, 50),
                0.5,
            ),
            curve_catmull_rom_cubic_approx_points(
                &curve_offset_points(base_corners[2], offset, 50),
                0.5,
            ),
            curve_catmull_rom_cubic_approx_points(
                &curve_offset_points(base_corners[3], offset, 50),
                0.5,
            ),
        ]
    } else {
        [
            vec![base_corners[0]],
            vec![base_corners[1]],
            vec![base_corners[2]],
            vec![base_corners[3]],
        ]
    };

    let sides = match (
        corners[0].last().zip(corners[1].first()),
        corners[1].last().zip(corners[2].first()),
        corners[2].last().zip(corners[3].first()),
        corners[3].last().zip(corners[0].first()),
    ) {
        (Some((a0, b1)), Some((a1, b2)), Some((a2, b3)), Some((a3, b0))) => vec![
            line_segment(a0[3], b1[0]),
            line_segment(a1[3], b2[0]),
            line_segment(a2[3], b3[0]),
            line_segment(a3[3], b0[0]),
        ],
        _ => Vec::new(),
    };

    (sides, corners.into_iter().flatten().collect())
}

fn generate_transform_handle(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    cx: f64,
    cy: f64,
    angle: f64,
) -> TransformHandle {
    let [xx, yy] = point_rotate_rads([x + width / 2.0, y + height / 2.0], [cx, cy], angle);
    [xx - width / 2.0, yy - height / 2.0, width, height]
}

/// Port of `getTransformHandlesFromCoords` from `packages/element/src/transformHandles.ts`.
pub fn get_transform_handles_from_coords(
    coords: AbsoluteCoords,
    angle: f64,
    zoom: f64,
    omit_rotation: bool,
    omit_sides: bool,
    margin: f64,
    spacing: f64,
) -> TransformHandles {
    let [x1, y1, x2, y2, cx, cy] = coords;
    let size = TRANSFORM_HANDLE_SIZE_MOUSE;
    let handle_width = size / zoom;
    let handle_height = size / zoom;
    let handle_margin_x = size / zoom;
    let handle_margin_y = size / zoom;
    let width = x2 - x1;
    let height = y2 - y1;
    let dashed_line_margin = margin / zoom;
    let centering_offset = (size - spacing * 2.0) / (2.0 * zoom);

    let mut handles = TransformHandles {
        nw: Some(generate_transform_handle(
            x1 - dashed_line_margin - handle_margin_x + centering_offset,
            y1 - dashed_line_margin - handle_margin_y + centering_offset,
            handle_width,
            handle_height,
            cx,
            cy,
            angle,
        )),
        ne: Some(generate_transform_handle(
            x2 + dashed_line_margin - centering_offset,
            y1 - dashed_line_margin - handle_margin_y + centering_offset,
            handle_width,
            handle_height,
            cx,
            cy,
            angle,
        )),
        sw: Some(generate_transform_handle(
            x1 - dashed_line_margin - handle_margin_x + centering_offset,
            y2 + dashed_line_margin - centering_offset,
            handle_width,
            handle_height,
            cx,
            cy,
            angle,
        )),
        se: Some(generate_transform_handle(
            x2 + dashed_line_margin - centering_offset,
            y2 + dashed_line_margin - centering_offset,
            handle_width,
            handle_height,
            cx,
            cy,
            angle,
        )),
        rotation: if omit_rotation {
            None
        } else {
            Some(generate_transform_handle(
                x1 + width / 2.0 - handle_width / 2.0,
                y1 - dashed_line_margin - handle_margin_y + centering_offset
                    - ROTATION_RESIZE_HANDLE_GAP / zoom,
                handle_width,
                handle_height,
                cx,
                cy,
                angle,
            ))
        },
        ..Default::default()
    };

    let min_size_for_eight_handles = (5.0 * size) / zoom;
    if !omit_sides {
        if width.abs() > min_size_for_eight_handles {
            handles.n = Some(generate_transform_handle(
                x1 + width / 2.0 - handle_width / 2.0,
                y1 - dashed_line_margin - handle_margin_y + centering_offset,
                handle_width,
                handle_height,
                cx,
                cy,
                angle,
            ));
            handles.s = Some(generate_transform_handle(
                x1 + width / 2.0 - handle_width / 2.0,
                y2 + dashed_line_margin - centering_offset,
                handle_width,
                handle_height,
                cx,
                cy,
                angle,
            ));
        }
        if height.abs() > min_size_for_eight_handles {
            handles.w = Some(generate_transform_handle(
                x1 - dashed_line_margin - handle_margin_x + centering_offset,
                y1 + height / 2.0 - handle_height / 2.0,
                handle_width,
                handle_height,
                cx,
                cy,
                angle,
            ));
            handles.e = Some(generate_transform_handle(
                x2 + dashed_line_margin - centering_offset,
                y1 + height / 2.0 - handle_height / 2.0,
                handle_width,
                handle_height,
                cx,
                cy,
                angle,
            ));
        }
    }

    handles
}

/// Port of `getTransformHandles` for a single element (`omit_sides = true` matches `DEFAULT_OMIT_SIDES`).
pub fn get_transform_handles(element: &Element, zoom: f64) -> TransformHandles {
    if element.locked || element.elbowed == Some(true) {
        return TransformHandles::default();
    }
    let omit_rotation = element.is_frame_like();
    let margin = if element.is_linear() {
        DEFAULT_TRANSFORM_HANDLE_SPACING + 8.0
    } else if element.is_image() {
        0.0
    } else {
        DEFAULT_TRANSFORM_HANDLE_SPACING
    };
    let spacing = if element.is_image() {
        0.0
    } else {
        DEFAULT_TRANSFORM_HANDLE_SPACING
    };
    get_transform_handles_from_coords(
        get_element_absolute_coords(element),
        element.angle,
        zoom,
        omit_rotation,
        true,
        margin,
        spacing,
    )
}

#[inline]
pub fn is_inside_transform_handle(h: TransformHandle, x: f64, y: f64) -> bool {
    x >= h[0] && x <= h[0] + h[2] && y >= h[1] && y <= h[1] + h[3]
}

#[inline]
fn is_near_transform_handle(h: TransformHandle, x: f64, y: f64, pad: f64) -> bool {
    x >= h[0] - pad && x <= h[0] + h[2] + pad && y >= h[1] - pad && y <= h[1] + h[3] + pad
}

/// Port of `resizeTest` from `packages/element/src/resizeTest.ts` for arbitrary
/// `[x1, y1, x2, y2, cx, cy]` + `angle` (single element or common selection box).
pub fn hit_test_transform_handles(
    coords: AbsoluteCoords,
    angle: f64,
    zoom: f64,
    handles: &TransformHandles,
    scene_x: f64,
    scene_y: f64,
    spacing: f64,
    allow_sides: bool,
) -> Option<TransformHandleType> {
    let hit_pad = 5.0 / zoom.max(0.1);
    if let Some(rot) = handles.rotation {
        if is_near_transform_handle(rot, scene_x, scene_y, hit_pad) {
            return Some(TransformHandleType::Rotation);
        }
    }
    for (kind, h) in handles.iter() {
        if kind != TransformHandleType::Rotation
            && is_near_transform_handle(h, scene_x, scene_y, hit_pad)
        {
            return Some(kind);
        }
    }
    if allow_sides {
        let [x1, y1, x2, y2, cx, cy] = coords;
        let pad = spacing * 2.0 / zoom;
        let thresh = SIDE_RESIZING_THRESHOLD / zoom;
        let center = [cx, cy];
        let tl = point_rotate_rads([x1 - pad, y1 - pad], center, angle);
        let tr = point_rotate_rads([x2 + pad, y1 - pad], center, angle);
        let bl = point_rotate_rads([x1 - pad, y2 + pad], center, angle);
        let br = point_rotate_rads([x2 + pad, y2 + pad], center, angle);
        let pt = [scene_x, scene_y];
        for (dir, seg) in [
            (TransformHandleDirection::N, line_segment(tl, tr)),
            (TransformHandleDirection::S, line_segment(bl, br)),
            (TransformHandleDirection::W, line_segment(tl, bl)),
            (TransformHandleDirection::E, line_segment(tr, br)),
        ] {
            if drawcraft_math::point_on_line_segment(pt, seg, Some(thresh)) {
                return Some(TransformHandleType::Dir(dir));
            }
        }
    }
    None
}

#[inline]
pub fn do_bounds_intersect(a: Bounds, b: Bounds) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

#[inline]
pub fn bounds_contain_bounds(outer: Bounds, inner: Bounds) -> bool {
    inner[0] >= outer[0] && inner[2] <= outer[2] && inner[1] >= outer[1] && inner[3] <= outer[3]
}

fn rotate_segments(sides: &[LineSegment], center: Point, angle: f64) -> Vec<LineSegment> {
    if angle == 0.0 {
        sides.to_vec()
    } else {
        sides
            .iter()
            .map(|s| {
                line_segment(
                    point_rotate_rads(s[0], center, angle),
                    point_rotate_rads(s[1], center, angle),
                )
            })
            .collect()
    }
}

fn curve_segments(c: Curve, center: Point, angle: f64) -> Vec<LineSegment> {
    let pts = points_on_bezier_curves(&[c[0], c[1], c[2], c[3]], 10.0, None);
    let mut segs = Vec::with_capacity(pts.len().saturating_sub(1));
    for w in pts.windows(2) {
        let p0 = if angle == 0.0 {
            w[0]
        } else {
            point_rotate_rads(w[0], center, angle)
        };
        let p1 = if angle == 0.0 {
            w[1]
        } else {
            point_rotate_rads(w[1], center, angle)
        };
        segs.push(line_segment(p0, p1));
    }
    segs
}

/// Port of `getElementLineSegments` from `packages/element/src/bounds.ts`.
pub fn get_element_line_segments(element: &Element, all_elements: &[Element]) -> Vec<LineSegment> {
    let [x1, y1, x2, y2, cx, cy] = if element.is_text() {
        if let Some(container) = get_container_element(element, all_elements) {
            if container.is_arrow() {
                let [lx, ly] = get_bound_text_position_on_arrow(container, element);
                [
                    lx,
                    ly,
                    lx + element.width,
                    ly + element.height,
                    lx + element.width / 2.0,
                    ly + element.height / 2.0,
                ]
            } else {
                get_element_absolute_coords(element)
            }
        } else {
            get_element_absolute_coords(element)
        }
    } else {
        get_element_absolute_coords(element)
    };
    let center = [cx, cy];

    match element.kind.as_str() {
        "line" | "arrow" => {
            let (lines, curves) = deconstruct_linear_or_freedraw_element(element);
            let mut segs = lines;
            for c in curves {
                segs.extend(curve_segments(c, [0.0, 0.0], 0.0));
            }
            segs
        }
        "freedraw" => {
            let outline = get_freedraw_outline_points(element);
            if outline.len() < 2 {
                return Vec::new();
            }
            let pts: Vec<Point> = outline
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
            pts.windows(2).map(|w| line_segment(w[0], w[1])).collect()
        }
        "triangle" => {
            let (sides, _) = deconstruct_triangle_element(element, 0.0);
            rotate_segments(&sides, center, element.angle)
        }
        "diamond" => {
            let (sides, corners) = deconstruct_diamond_element(element, 0.0);
            let mut segs = rotate_segments(&sides, center, element.angle);
            for c in corners {
                segs.extend(curve_segments(c, center, element.angle));
            }
            segs
        }
        "ellipse" => {
            let a = element.width / 2.0;
            let b = element.height / 2.0;
            let n = 90usize;
            let dt = std::f64::consts::TAU / n as f64;
            let pts: Vec<Point> = (0..n)
                .map(|i| {
                    let t = i as f64 * dt;
                    let gp = [cx + a * t.cos(), cy + b * t.sin()];
                    if element.angle == 0.0 {
                        gp
                    } else {
                        point_rotate_rads(gp, center, element.angle)
                    }
                })
                .collect();
            let mut segs: Vec<LineSegment> =
                pts.windows(2).map(|w| line_segment(w[0], w[1])).collect();
            if let (Some(&first), Some(&last)) = (pts.first(), pts.last()) {
                segs.push(line_segment(last, first));
            }
            segs
        }
        _ => {
            if element.is_rectanguloid() && element.roundness.is_some() {
                let (sides, corners) = deconstruct_rectanguloid_element(element, 0.0);
                let mut segs = rotate_segments(&sides, center, element.angle);
                for c in corners {
                    segs.extend(curve_segments(c, center, element.angle));
                }
                segs
            } else {
                let rot = |p: Point| {
                    if element.angle == 0.0 {
                        p
                    } else {
                        point_rotate_rads(p, center, element.angle)
                    }
                };
                let nw = rot([x1, y1]);
                let ne = rot([x2, y1]);
                let se = rot([x2, y2]);
                let sw = rot([x1, y2]);
                vec![
                    line_segment(nw, ne),
                    line_segment(ne, se),
                    line_segment(se, sw),
                    line_segment(sw, nw),
                ]
            }
        }
    }
}
