#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::wildcard_imports
)]

use std::f64::consts::PI;

use drawcraft_math::*;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenMath {
    rotations: Vec<[f64; 2]>,
    ellipse_distances: Vec<f64>,
    ellipse_intercepts: Vec<[f64; 2]>,
    polygon_area: f64,
    polygon_includes: Vec<bool>,
    hull: Vec<[f64; 2]>,
    curve_len: f64,
    curve_closest: [f64; 2],
    curve_intersect: Vec<[f64; 2]>,
    seg_intersect: [f64; 2],
    seg_distance: f64,
    rect_intersect: Vec<[f64; 2]>,
    dist: f64,
}

fn assert_close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-10, "expected {b}, got {a}");
}

fn assert_pt_close(a: Point, b: Point) {
    assert_close(a[0], b[0]);
    assert_close(a[1], b[1]);
}

#[test]
fn matches_ts_math_golden() {
    let g: GoldenMath = serde_json::from_str(include_str!("golden_math.json")).unwrap();

    assert_pt_close(
        point_rotate_rads([100.0, 50.0], [50.0, 50.0], PI / 4.0),
        g.rotations[0],
    );
    assert_pt_close(
        point_rotate_rads([-23.5, 41.2], [10.0, -5.0], 1.23456),
        g.rotations[1],
    );

    let ed = [
        ellipse_distance_from_point([150.0, 80.0], ellipse([100.0, 100.0], 60.0, 30.0)),
        ellipse_distance_from_point([100.0, 100.0], ellipse([100.0, 100.0], 60.0, 30.0)),
        ellipse_distance_from_point([110.0, 115.0], ellipse([100.0, 100.0], 60.0, 30.0)),
        ellipse_distance_from_point([20.0, -10.0], ellipse([0.0, 0.0], 40.0, 40.0)),
    ];
    for (got, exp) in ed.iter().zip(g.ellipse_distances.iter()) {
        assert_close(*got, *exp);
    }

    let ei = ellipse_segment_intercept_points(
        ellipse([50.0, 50.0], 40.0, 20.0),
        line_segment([0.0, 50.0], [120.0, 60.0]),
    );
    assert_eq!(ei.len(), g.ellipse_intercepts.len());
    for (got, exp) in ei.iter().zip(g.ellipse_intercepts.iter()) {
        assert_pt_close(*got, *exp);
    }

    let poly = polygon_from_points(&[[0.0, 0.0], [100.0, 0.0], [120.0, 60.0], [20.0, 80.0]]);
    assert_close(polygon_signed_area(&poly, PRECISION), g.polygon_area);
    assert_eq!(
        vec![
            polygon_includes_point([50.0, 30.0], &poly),
            polygon_includes_point([150.0, 30.0], &poly),
        ],
        g.polygon_includes
    );

    let hull = convex_hull(&[
        [0.0, 0.0],
        [10.0, 10.0],
        [20.0, 0.0],
        [10.0, 3.0],
        [15.0, 25.0],
        [5.0, 18.0],
    ]);
    assert_eq!(hull.len(), g.hull.len());
    for (got, exp) in hull.iter().zip(g.hull.iter()) {
        assert_pt_close(*got, *exp);
    }

    let c = curve([0.0, 0.0], [30.0, 80.0], [70.0, -40.0], [100.0, 20.0]);
    assert_close(curve_length(c), g.curve_len);
    assert_pt_close(curve_closest_point(c, [50.0, 20.0], 1e-3), g.curve_closest);

    let ci = curve_intersect_line_segment(c, line_segment([0.0, 30.0], [100.0, -10.0]), None, None);
    assert_eq!(ci.len(), g.curve_intersect.len());
    for (got, exp) in ci.iter().zip(g.curve_intersect.iter()) {
        assert_pt_close(*got, *exp);
    }

    let si = line_segment_intersection_points(
        line_segment([0.0, 0.0], [100.0, 100.0]),
        line_segment([0.0, 100.0], [100.0, 0.0]),
        None,
    )
    .unwrap();
    assert_pt_close(si, g.seg_intersect);
    assert_close(
        distance_to_line_segment([30.0, 10.0], line_segment([0.0, 0.0], [50.0, 0.0])),
        g.seg_distance,
    );

    let ri = rectangle_intersect_line_segment(
        rectangle_from_coords(10.0, 20.0, 110.0, 80.0),
        line_segment([0.0, 50.0], [150.0, 50.0]),
    );
    assert_eq!(ri.len(), g.rect_intersect.len());
    for (got, exp) in ri.iter().zip(g.rect_intersect.iter()) {
        assert_pt_close(*got, *exp);
    }

    assert_close(point_distance([12.5, -4.2], [-7.1, 18.9]), g.dist);
}
