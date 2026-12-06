#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;

use drawcraft_rough::{
    get_stroke, Drawable, EasingFn, FillStyle, FreehandInputPoint, Op, OpSetKind, RoughGenerator,
    RoughOptions, StrokeOptions,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct GoldenOp {
    op: String,
    data: Vec<f64>,
}

#[derive(Deserialize)]
struct GoldenSet {
    #[serde(rename = "type")]
    kind: String,
    ops: Vec<GoldenOp>,
}

#[derive(Deserialize)]
struct GoldenDrawable {
    shape: String,
    sets: Vec<GoldenSet>,
}

fn assert_drawable_matches(name: &str, got: &Drawable, exp: &GoldenDrawable) {
    assert_eq!(got.shape, exp.shape, "{name}: shape mismatch");
    assert_eq!(got.sets.len(), exp.sets.len(), "{name}: set count mismatch");
    for (si, (gs, es)) in got.sets.iter().zip(exp.sets.iter()).enumerate() {
        let gkind = match gs.kind {
            OpSetKind::Path => "path",
            OpSetKind::FillPath => "fillPath",
            OpSetKind::FillSketch => "fillSketch",
        };
        assert_eq!(gkind, es.kind, "{name} set {si}: kind mismatch");
        assert_eq!(
            gs.ops.len(),
            es.ops.len(),
            "{name} set {si}: ops count mismatch (got {}, exp {})",
            gs.ops.len(),
            es.ops.len()
        );
        for (oi, (go, eo)) in gs.ops.iter().zip(es.ops.iter()).enumerate() {
            let (op_name, coords): (&str, Vec<f64>) = match *go {
                Op::Move(x, y) => ("move", vec![x, y]),
                Op::LineTo(x, y) => ("lineTo", vec![x, y]),
                Op::BCurveTo(x1, y1, x2, y2, x, y) => ("bcurveTo", vec![x1, y1, x2, y2, x, y]),
            };
            assert_eq!(op_name, eo.op, "{name} set {si} op {oi}: op mismatch");
            assert_eq!(coords.len(), eo.data.len());
            for (ci, (gv, ev)) in coords.iter().zip(eo.data.iter()).enumerate() {
                assert!(
                    (gv - ev).abs() < 1e-9,
                    "{name} set {si} op {oi} coord {ci}: got {gv}, exp {ev}"
                );
            }
        }
    }
}

#[test]
fn matches_roughjs_4_6_4_golden() {
    let cases: HashMap<String, GoldenDrawable> =
        serde_json::from_str(include_str!("golden_rough.json")).unwrap();
    let rg = RoughGenerator::new();

    assert_drawable_matches(
        "rectSharpNoFill",
        &rg.rectangle(
            0.0,
            0.0,
            200.0,
            120.0,
            &RoughOptions {
                seed: 42,
                roughness: 1.0,
                stroke_width: 2.0,
                ..Default::default()
            },
        ),
        &cases["rectSharpNoFill"],
    );

    assert_drawable_matches(
        "rectSharpHachure",
        &rg.rectangle(
            0.0,
            0.0,
            200.0,
            120.0,
            &RoughOptions {
                seed: 12345,
                roughness: 1.0,
                stroke_width: 2.0,
                fill_weight: 1.0,
                hachure_gap: 8.0,
                has_fill: true,
                fill_style: FillStyle::Hachure,
                preserve_vertices: true,
                ..Default::default()
            },
        ),
        &cases["rectSharpHachure"],
    );

    assert_drawable_matches(
        "rectSharpCrossHatch",
        &rg.rectangle(
            0.0,
            0.0,
            180.0,
            100.0,
            &RoughOptions {
                seed: 999,
                roughness: 2.0,
                stroke_width: 2.0,
                fill_weight: 1.0,
                hachure_gap: 8.0,
                has_fill: true,
                fill_style: FillStyle::CrossHatch,
                preserve_vertices: false,
                ..Default::default()
            },
        ),
        &cases["rectSharpCrossHatch"],
    );

    assert_drawable_matches(
        "rectSharpSolid",
        &rg.rectangle(
            0.0,
            0.0,
            150.0,
            90.0,
            &RoughOptions {
                seed: 77,
                roughness: 1.0,
                stroke_width: 2.0,
                has_fill: true,
                fill_style: FillStyle::Solid,
                preserve_vertices: true,
                ..Default::default()
            },
        ),
        &cases["rectSharpSolid"],
    );

    assert_drawable_matches(
        "rectSharpZigzag",
        &rg.rectangle(
            0.0,
            0.0,
            140.0,
            80.0,
            &RoughOptions {
                seed: 555,
                roughness: 1.0,
                stroke_width: 2.0,
                fill_weight: 1.0,
                hachure_gap: 8.0,
                has_fill: true,
                fill_style: FillStyle::Zigzag,
                preserve_vertices: true,
                ..Default::default()
            },
        ),
        &cases["rectSharpZigzag"],
    );

    assert_drawable_matches(
        "rectRoundedHachure",
        &rg.path(
            "M 32 0 L 168 0 Q 200 0, 200 32 L 200 88 Q 200 120, 168 120 L 32 120 Q 0 120, 0 88 L 0 32 Q 0 0, 32 0",
            &RoughOptions {
                seed: 31415,
                roughness: 1.0,
                stroke_width: 2.0,
                fill_weight: 1.0,
                hachure_gap: 8.0,
                has_fill: true,
                fill_style: FillStyle::Hachure,
                preserve_vertices: true,
                ..Default::default()
            },
        ),
        &cases["rectRoundedHachure"],
    );

    assert_drawable_matches(
        "rectRoundedSolid",
        &rg.path(
            "M 25 0 L 175 0 Q 200 0, 200 25 L 200 75 Q 200 100, 175 100 L 25 100 Q 0 100, 0 75 L 0 25 Q 0 0, 25 0",
            &RoughOptions {
                seed: 27182,
                roughness: 1.0,
                stroke_width: 2.0,
                has_fill: true,
                fill_style: FillStyle::Solid,
                preserve_vertices: true,
                ..Default::default()
            },
        ),
        &cases["rectRoundedSolid"],
    );

    assert_drawable_matches(
        "ellipseHachure",
        &rg.ellipse(
            100.0,
            60.0,
            200.0,
            120.0,
            &RoughOptions {
                seed: 888,
                roughness: 1.0,
                stroke_width: 2.0,
                fill_weight: 1.0,
                hachure_gap: 8.0,
                curve_fitting: 1.0,
                has_fill: true,
                fill_style: FillStyle::Hachure,
                preserve_vertices: true,
                ..Default::default()
            },
        ),
        &cases["ellipseHachure"],
    );

    assert_drawable_matches(
        "ellipseSolid",
        &rg.ellipse(
            80.0,
            80.0,
            160.0,
            160.0,
            &RoughOptions {
                seed: 101,
                roughness: 0.0,
                stroke_width: 2.0,
                curve_fitting: 1.0,
                has_fill: true,
                fill_style: FillStyle::Solid,
                preserve_vertices: true,
                ..Default::default()
            },
        ),
        &cases["ellipseSolid"],
    );

    assert_drawable_matches(
        "diamondSharp",
        &rg.polygon(
            &[[101.0, 0.0], [200.0, 61.0], [101.0, 120.0], [0.0, 61.0]],
            &RoughOptions {
                seed: 404,
                roughness: 1.0,
                stroke_width: 2.0,
                fill_weight: 1.0,
                hachure_gap: 8.0,
                has_fill: true,
                fill_style: FillStyle::CrossHatch,
                preserve_vertices: true,
                ..Default::default()
            },
        ),
        &cases["diamondSharp"],
    );

    assert_drawable_matches(
        "diamondRounded",
        &rg.path(
            "M 126.25 15.25 L 174.75 45.75 C 200 61, 200 61, 174.75 76.25 L 126.25 104.75 C 101 120, 101 120, 75.75 104.75 L 25.25 76.25 C 0 61, 0 61, 25.25 45.75 L 75.75 15.25 C 101 0, 101 0, 126.25 15.25",
            &RoughOptions {
                seed: 707,
                roughness: 1.0,
                stroke_width: 2.0,
                fill_weight: 1.0,
                hachure_gap: 8.0,
                has_fill: true,
                fill_style: FillStyle::Hachure,
                preserve_vertices: true,
                ..Default::default()
            },
        ),
        &cases["diamondRounded"],
    );
}

fn assert_freehand_matches(name: &str, got: &[[f64; 2]], exp: &[[f64; 2]]) {
    assert_eq!(
        got.len(),
        exp.len(),
        "{name}: point count mismatch (got {}, exp {})",
        got.len(),
        exp.len()
    );
    for (i, (g, e)) in got.iter().zip(exp.iter()).enumerate() {
        assert!(
            (g[0] - e[0]).abs() < 1e-9 && (g[1] - e[1]).abs() < 1e-9,
            "{name} pt {i}: got {g:?}, exp {e:?}"
        );
    }
}

#[test]
fn matches_perfect_freehand_golden() {
    let cases: HashMap<String, Vec<[f64; 2]>> =
        serde_json::from_str(include_str!("golden_freehand.json")).unwrap();
    let opts = |simulate_pressure: bool| StrokeOptions {
        simulate_pressure,
        size: 2.0 * 4.25,
        thinning: 0.6,
        smoothing: 0.5,
        streamline: 0.5,
        easing: EasingFn::EaseOutSine,
        last: true,
        ..Default::default()
    };

    let sim_pts: Vec<FreehandInputPoint> = vec![
        [0.0, 0.0].into(),
        [10.0, 5.0].into(),
        [25.0, 18.0].into(),
        [50.0, 22.0].into(),
        [80.0, 12.0].into(),
        [110.0, 40.0].into(),
        [130.0, 75.0].into(),
    ];
    assert_freehand_matches(
        "simMulti",
        &get_stroke(&sim_pts, opts(true)),
        &cases["simMulti"],
    );

    let exp_pts: Vec<FreehandInputPoint> = vec![
        [0.0, 0.0, 0.2].into(),
        [15.0, 10.0, 0.5].into(),
        [35.0, 25.0, 0.8].into(),
        [60.0, 15.0, 0.9].into(),
        [90.0, 40.0, 0.3].into(),
    ];
    assert_freehand_matches(
        "explicitPressures",
        &get_stroke(&exp_pts, opts(false)),
        &cases["explicitPressures"],
    );

    assert_freehand_matches(
        "singlePoint",
        &get_stroke(&[[10.0, 20.0, 0.5].into()], opts(true)),
        &cases["singlePoint"],
    );
    assert_freehand_matches(
        "twoPoints",
        &get_stroke(&[[0.0, 0.0].into(), [40.0, 25.0].into()], opts(true)),
        &cases["twoPoints"],
    );

    let sharp_pts: Vec<FreehandInputPoint> = vec![
        [0.0, 0.0].into(),
        [40.0, 0.0].into(),
        [70.0, 0.0].into(),
        [20.0, 40.0].into(),
        [0.0, 80.0].into(),
    ];
    assert_freehand_matches(
        "sharpTurn",
        &get_stroke(&sharp_pts, opts(true)),
        &cases["sharpTurn"],
    );
}
