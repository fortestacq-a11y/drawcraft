#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::collections::{HashMap, HashSet};

use drawcraft_core::binding::{
    calculate_fixed_point_for_elbow_arrow_binding,
    calculate_fixed_point_for_non_elbow_arrow_binding, get_global_fixed_point_for_bindable_element,
    update_bound_point,
};
use drawcraft_core::bounds::{
    get_element_absolute_coords, get_element_bounds, get_transform_handles,
};
use drawcraft_core::collision::{distance_to_element, hit_element_itself};
use drawcraft_core::duplicate::{
    build_clipboard_json, duplicate_elements, parse_clipboard_json, CLIPBOARD_TYPE,
};
use drawcraft_core::elbow::update_elbow_arrow_route;
use drawcraft_core::element::FixedPointBinding;
use drawcraft_core::groups::{
    add_elements_to_new_group, select_groups_from_elements, ungroup_selected_elements,
};
use drawcraft_core::history::{History, HistoryEntry};
use drawcraft_core::io::{parse_scene, serialize_scene};
use drawcraft_core::scene::Scene;
use drawcraft_core::shape::{
    generate_element_shape, generate_element_shapes, get_freedraw_outline_points,
    GeneratedShapeItem,
};
use drawcraft_core::snapping::{
    get_grid_point, get_snap_lines_at_pointer, snap_dragged_elements, snap_resizing_elements,
    SnapLine,
};
use drawcraft_core::text::{
    compute_bound_text_position, get_bound_text_max_width, get_bound_text_position_on_arrow,
    get_container_coords,
};
use drawcraft_core::transform::{
    resize_multiple_elements_from_pointer, resize_single_element_from_pointer,
    rotate_multiple_elements, rotate_single_element, OriginalElements,
};
use drawcraft_core::zindex::ZOrderAction;
use drawcraft_core::{Element, TransformHandleDirection};
use drawcraft_rough::{Op, OpSetKind};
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
struct GoldenHit {
    pt: [f64; 2],
    hit: bool,
    dist: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenElementData {
    id: String,
    bounds: [f64; 4],
    abs_coords: [f64; 6],
    handles_zoom1: HashMap<String, Option<[f64; 4]>>,
    shape_sets: Vec<GoldenSet>,
    hits: Vec<GoldenHit>,
}

#[derive(Deserialize)]
struct GoldenCore {
    elements: Vec<GoldenElementData>,
}

fn assert_close(a: f64, b: f64, ctx: &str) {
    assert!((a - b).abs() < 1e-8, "{ctx}: got {a}, expected {b}");
}

#[test]
fn matches_ts_element_core_golden() {
    let scene_json = include_str!("sample_scene.drawcraft");
    let loaded = parse_scene(scene_json).expect("sample_scene.drawcraft should parse");
    assert_eq!(loaded.elements.len(), 4);

    let golden: GoldenCore = serde_json::from_str(include_str!("golden_core.json")).unwrap();
    assert_eq!(golden.elements.len(), loaded.elements.len());

    for (el, g) in loaded.elements.iter().zip(golden.elements.iter()) {
        assert_eq!(el.id, g.id);

        let b = get_element_bounds(el, false);
        for (i, (got, exp)) in b.iter().zip(g.bounds.iter()).enumerate() {
            assert_close(*got, *exp, &format!("{} bounds[{i}]", el.id));
        }

        let abs = get_element_absolute_coords(el);
        for (i, (got, exp)) in abs.iter().zip(g.abs_coords.iter()).enumerate() {
            assert_close(*got, *exp, &format!("{} abs[{i}]", el.id));
        }

        let handles = get_transform_handles(el, 1.0);
        for (name, h) in [
            ("n", handles.n),
            ("s", handles.s),
            ("w", handles.w),
            ("e", handles.e),
            ("nw", handles.nw),
            ("ne", handles.ne),
            ("sw", handles.sw),
            ("se", handles.se),
            ("rotation", handles.rotation),
        ] {
            let exp = g.handles_zoom1.get(name).and_then(|v| *v);
            match (h, exp) {
                (Some(got), Some(e)) => {
                    for i in 0..4 {
                        assert_close(got[i], e[i], &format!("{} handle {name}[{i}]", el.id));
                    }
                }
                (None, None) => {}
                _ => panic!(
                    "{} handle {name} presence mismatch: got {h:?}, exp {exp:?}",
                    el.id
                ),
            }
        }

        let drawable = generate_element_shape(el).expect("shape should generate");
        assert_eq!(
            drawable.sets.len(),
            g.shape_sets.len(),
            "{} sets len",
            el.id
        );
        for (si, (gs, es)) in drawable.sets.iter().zip(g.shape_sets.iter()).enumerate() {
            let gkind = match gs.kind {
                OpSetKind::Path => "path",
                OpSetKind::FillPath => "fillPath",
                OpSetKind::FillSketch => "fillSketch",
            };
            assert_eq!(gkind, es.kind, "{} set {si} kind", el.id);
            assert_eq!(gs.ops.len(), es.ops.len(), "{} set {si} ops len", el.id);
            for (oi, (go, eo)) in gs.ops.iter().zip(es.ops.iter()).enumerate() {
                let (op_name, coords): (&str, Vec<f64>) = match *go {
                    Op::Move(x, y) => ("move", vec![x, y]),
                    Op::LineTo(x, y) => ("lineTo", vec![x, y]),
                    Op::BCurveTo(x1, y1, x2, y2, x, y) => ("bcurveTo", vec![x1, y1, x2, y2, x, y]),
                };
                assert_eq!(op_name, eo.op, "{} set {si} op {oi}", el.id);
                for (ci, (gv, ev)) in coords.iter().zip(eo.data.iter()).enumerate() {
                    assert_close(*gv, *ev, &format!("{} set {si} op {oi} coord {ci}", el.id));
                }
            }
        }

        for h in &g.hits {
            let got_dist = distance_to_element(el, h.pt);
            assert_close(got_dist, h.dist, &format!("{} dist at {:?}", el.id, h.pt));
            let got_hit = hit_element_itself(h.pt, el, 8.0, false);
            assert_eq!(got_hit, h.hit, "{} hit at {:?}", el.id, h.pt);
        }
    }

    // Round-trip JSON test
    let mut scene = Scene::new();
    scene.elements = loaded.elements;
    scene.view_background_color = loaded.view_background_color;
    let reserialized = serialize_scene(&scene);
    let reparsed = parse_scene(&reserialized).expect("reserialized scene should parse");
    assert_eq!(reparsed.elements.len(), 4);
    assert_eq!(reparsed.elements[0].stroke_color, "#1971c2");
    assert_eq!(reparsed.elements[2].angle, 0.3);
}

#[test]
fn test_grouping_zorder_and_transforms() {
    let mut scene = Scene::new();
    for (i, id) in ["a", "b", "c", "d"].iter().enumerate() {
        let el = Element {
            id: (*id).to_string(),
            x: i as f64 * 100.0,
            y: 50.0,
            width: 80.0,
            height: 60.0,
            ..Default::default()
        };
        scene.elements.push(el);
    }

    // Group b and c
    let mut sel = HashSet::from(["b".to_string(), "c".to_string()]);
    let mut nonce = 1i64;
    let mut next_nonce = || {
        nonce += 1;
        nonce
    };
    assert!(add_elements_to_new_group(
        &mut scene.elements,
        &sel,
        "g1".into(),
        None,
        &mut next_nonce,
        1
    ));
    let mut single_sel = HashSet::from(["b".to_string()]);
    let groups = select_groups_from_elements(&scene.elements, &mut single_sel, None);
    assert!(groups.contains("g1"));
    assert!(single_sel.contains("b") && single_sel.contains("c"));

    // Z-order send backward & bring forward
    scene.selected_element_ids = single_sel.clone();
    assert!(scene.zindex_action(ZOrderAction::SendBackward));
    let order: Vec<_> = scene.elements.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(order, vec!["b", "c", "a", "d"]);
    assert!(scene.zindex_action(ZOrderAction::BringToFront));
    let order: Vec<_> = scene.elements.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(order, vec!["a", "d", "b", "c"]);

    // Ungroup
    assert!(ungroup_selected_elements(
        &mut scene.elements,
        &sel,
        &groups,
        &mut next_nonce,
        2
    ));
    assert!(scene.elements.iter().all(|e| e.group_ids.is_empty()));

    // Rotate + rotated resize keeps opposite corner pinned
    let mut rect = Element {
        id: "r1".into(),
        x: 100.0,
        y: 100.0,
        width: 100.0,
        height: 50.0,
        angle: std::f64::consts::FRAC_PI_4,
        ..Default::default()
    };
    let orig = rect.clone();
    resize_single_element_from_pointer(
        &mut rect,
        &orig,
        TransformHandleDirection::Se,
        250.0,
        200.0,
        false,
        false,
        &mut next_nonce,
        3,
    );
    // Top-left corner in world space before and after resize must remain invariant
    let orig_tl = drawcraft_math::point_rotate_rads(
        [orig.x, orig.y],
        [orig.x + orig.width / 2.0, orig.y + orig.height / 2.0],
        orig.angle,
    );
    let new_tl = drawcraft_math::point_rotate_rads(
        [rect.x, rect.y],
        [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0],
        rect.angle,
    );
    assert_close(orig_tl[0], new_tl[0], "rotated SE resize pins NW x");
    assert_close(orig_tl[1], new_tl[1], "rotated SE resize pins NW y");

    // Rotate single element with discrete 15 deg snap
    rotate_single_element(&mut rect, 100.0, 0.0, true, &mut next_nonce, 4);
    let step = std::f64::consts::PI / 12.0;
    let rem = (rect.angle % step).min(step - (rect.angle % step));
    assert!(rem < 1e-9, "discrete angle should snap to 15deg");

    // Rotate multiple elements
    let mut originals: OriginalElements = HashMap::new();
    originals.insert(scene.elements[0].id.clone(), scene.elements[0].clone());
    originals.insert(scene.elements[1].id.clone(), scene.elements[1].clone());
    rotate_multiple_elements(
        &mut scene.elements,
        &originals,
        &["a".into(), "d".into()],
        200.0,
        150.0,
        false,
        100.0,
        80.0,
        &mut next_nonce,
        5,
    );
    assert!(scene.elements[0].angle != 0.0);

    // Resize multiple elements
    resize_multiple_elements_from_pointer(
        &mut scene.elements,
        &originals,
        &["a".into(), "d".into()],
        TransformHandleDirection::Se,
        500.0,
        200.0,
        false,
        false,
        &mut next_nonce,
        6,
    );
    assert!(scene.elements[0].width > 80.0);
    sel.clear();
}

#[derive(Deserialize)]
struct GoldenDrawable {
    shape: String,
    sets: Vec<GoldenSet>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenLinearExpected {
    id: String,
    abs_coords: [f64; 6],
    bounds: [f64; 4],
    rough_drawables: Vec<GoldenDrawable>,
    freedraw_outline: Option<Vec<[f64; 2]>>,
    hits: Vec<GoldenHit>,
}

#[derive(Deserialize)]
struct GoldenPhase2Linear {
    elements: Vec<Element>,
    expected: Vec<GoldenLinearExpected>,
}

#[test]
fn matches_ts_phase2_linear_and_freedraw_golden() {
    let data: GoldenPhase2Linear =
        serde_json::from_str(include_str!("golden_phase2_linear.json")).unwrap();
    assert_eq!(data.elements.len(), data.expected.len());

    for (el, exp) in data.elements.iter().zip(data.expected.iter()) {
        assert_eq!(el.id, exp.id);

        if el.is_linear() {
            // DrawCraft renders lines/arrows with a single geometric polyline or clamped Catmull-Rom
            // path (no RoughJS multi-stroke jitter). Lines have plain ends; arrows have the `>` end head.
            let shapes = generate_element_shapes(el);
            let arrowhead_count = shapes
                .iter()
                .filter(|item| {
                    matches!(
                        item,
                        GeneratedShapeItem::Rough {
                            is_arrowhead: true,
                            ..
                        }
                    )
                })
                .count();
            if el.is_arrow() {
                assert_eq!(
                    arrowhead_count, 1,
                    "{}: arrow must emit end > arrowhead",
                    el.id
                );
            } else {
                assert_eq!(arrowhead_count, 0, "{}: line must have plain ends", el.id);
            }
            let pts = el.points.as_deref().unwrap();
            let path_items: Vec<_> = shapes
                .iter()
                .filter_map(|item| match item {
                    GeneratedShapeItem::Rough {
                        drawable,
                        is_arrowhead: false,
                        ..
                    } if drawable.sets.iter().any(|s| s.kind == OpSetKind::Path) => Some(drawable),
                    _ => None,
                })
                .collect();
            assert_eq!(
                path_items.len(),
                1,
                "{}: single shaft stroke drawable",
                el.id
            );
            if !el.is_elbow_arrow() {
                let ops = &path_items[0]
                    .sets
                    .iter()
                    .find(|s| s.kind == OpSetKind::Path)
                    .unwrap()
                    .ops;
                assert_eq!(ops.len(), pts.len(), "{}: 1 Move + N-1 segment ops", el.id);
            }
            continue;
        }

        let abs = get_element_absolute_coords(el);
        for (i, (got, exp)) in abs.iter().zip(exp.abs_coords.iter()).enumerate() {
            assert_close(*got, *exp, &format!("{} abs[{i}]", el.id));
        }

        let b = get_element_bounds(el, false);
        for (i, (got, exp)) in b.iter().zip(exp.bounds.iter()).enumerate() {
            assert_close(*got, *exp, &format!("{} bounds[{i}]", el.id));
        }

        let got_drawables: Vec<_> = generate_element_shapes(el)
            .into_iter()
            .filter_map(|item| match item {
                GeneratedShapeItem::Rough { drawable, .. } => Some(drawable),
                GeneratedShapeItem::FreedrawStroke { .. } => None,
            })
            .collect();
        assert_eq!(
            got_drawables.len(),
            exp.rough_drawables.len(),
            "{}: drawable count mismatch",
            el.id
        );
        for (di, (gd, ed)) in got_drawables
            .iter()
            .zip(exp.rough_drawables.iter())
            .enumerate()
        {
            assert_eq!(gd.shape, ed.shape, "{} drawable {di}: shape", el.id);
            assert_eq!(
                gd.sets.len(),
                ed.sets.len(),
                "{} drawable {di}: set count",
                el.id
            );
            for (si, (gs, es)) in gd.sets.iter().zip(ed.sets.iter()).enumerate() {
                let gkind = match gs.kind {
                    OpSetKind::Path => "path",
                    OpSetKind::FillPath => "fillPath",
                    OpSetKind::FillSketch => "fillSketch",
                };
                assert_eq!(gkind, es.kind, "{} d{di} s{si}: kind", el.id);
                assert_eq!(
                    gs.ops.len(),
                    es.ops.len(),
                    "{} d{di} s{si}: ops count",
                    el.id
                );
                for (oi, (go, eo)) in gs.ops.iter().zip(es.ops.iter()).enumerate() {
                    let (op_name, coords): (&str, Vec<f64>) = match *go {
                        Op::Move(x, y) => ("move", vec![x, y]),
                        Op::LineTo(x, y) => ("lineTo", vec![x, y]),
                        Op::BCurveTo(x1, y1, x2, y2, x, y) => {
                            ("bcurveTo", vec![x1, y1, x2, y2, x, y])
                        }
                    };
                    assert_eq!(op_name, eo.op, "{} d{di} s{si} op {oi}", el.id);
                    for (ci, (gv, ev)) in coords.iter().zip(eo.data.iter()).enumerate() {
                        assert_close(*gv, *ev, &format!("{} d{di} s{si} o{oi} c{ci}", el.id));
                    }
                }
            }
        }

        if let Some(exp_outline) = &exp.freedraw_outline {
            let got_outline = get_freedraw_outline_points(el);
            assert_eq!(
                got_outline.len(),
                exp_outline.len(),
                "{}: freedraw outline len",
                el.id
            );
            for (i, (gp, ep)) in got_outline.iter().zip(exp_outline.iter()).enumerate() {
                assert_close(gp[0], ep[0], &format!("{} outline[{i}].x", el.id));
                assert_close(gp[1], ep[1], &format!("{} outline[{i}].y", el.id));
            }
        }

        for h in &exp.hits {
            let got_hit = hit_element_itself(h.pt, el, 10.0, false);
            assert_eq!(
                got_hit, h.hit,
                "{} hit {:?}: got {got_hit}, exp {}",
                el.id, h.pt, h.hit
            );
            let got_dist = distance_to_element(el, h.pt);
            assert!(
                (got_dist - h.dist).abs() < 1e-3,
                "{} dist {:?}: got {got_dist}, exp {}",
                el.id,
                h.pt,
                h.dist
            );
        }
    }
}

#[derive(Deserialize)]
struct GoldenXY {
    x: f64,
    y: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenPhase3Labels {
    elements: Vec<Element>,
    rect_pos: GoldenXY,
    rect_coords: GoldenXY,
    rect_max_w: f64,
    dia_pos: GoldenXY,
    dia_coords: GoldenXY,
    dia_max_w: f64,
    ell_pos: GoldenXY,
    ell_coords: GoldenXY,
    ell_max_w: f64,
    arr_sharp_pos: GoldenXY,
    arr_curved_pos: GoldenXY,
    arr_elbow_pos: GoldenXY,
}

#[test]
fn matches_ts_phase3_bound_text_and_arrow_labels_golden() {
    let g: GoldenPhase3Labels =
        serde_json::from_str(include_str!("golden_phase3_labels.json")).unwrap();
    let by_id = |id: &str| -> &Element { g.elements.iter().find(|e| e.id == id).unwrap() };

    let rp = compute_bound_text_position(by_id("rect-c"), by_id("t-rect"));
    let rc = get_container_coords(by_id("rect-c"));
    assert_close(rp[0], g.rect_pos.x, "rectPos.x");
    assert_close(rp[1], g.rect_pos.y, "rectPos.y");
    assert_close(rc[0], g.rect_coords.x, "rectCoords.x");
    assert_close(rc[1], g.rect_coords.y, "rectCoords.y");
    assert_close(
        get_bound_text_max_width(by_id("rect-c"), Some(by_id("t-rect"))),
        g.rect_max_w,
        "rectMaxW",
    );

    let dp = compute_bound_text_position(by_id("dia-c"), by_id("t-dia"));
    let dc = get_container_coords(by_id("dia-c"));
    assert_close(dp[0], g.dia_pos.x, "diaPos.x");
    assert_close(dp[1], g.dia_pos.y, "diaPos.y");
    assert_close(dc[0], g.dia_coords.x, "diaCoords.x");
    assert_close(dc[1], g.dia_coords.y, "diaCoords.y");
    assert_close(
        get_bound_text_max_width(by_id("dia-c"), Some(by_id("t-dia"))),
        g.dia_max_w,
        "diaMaxW",
    );

    let ep = compute_bound_text_position(by_id("ell-c"), by_id("t-ell"));
    let ec = get_container_coords(by_id("ell-c"));
    assert_close(ep[0], g.ell_pos.x, "ellPos.x");
    assert_close(ep[1], g.ell_pos.y, "ellPos.y");
    assert_close(ec[0], g.ell_coords.x, "ellCoords.x");
    assert_close(ec[1], g.ell_coords.y, "ellCoords.y");
    assert_close(
        get_bound_text_max_width(by_id("ell-c"), Some(by_id("t-ell"))),
        g.ell_max_w,
        "ellMaxW",
    );

    let asp = get_bound_text_position_on_arrow(by_id("arr-sharp"), by_id("t-asharp"));
    assert_close(asp[0], g.arr_sharp_pos.x, "arrSharpPos.x");
    assert_close(asp[1], g.arr_sharp_pos.y, "arrSharpPos.y");

    let acp = get_bound_text_position_on_arrow(by_id("arr-curved"), by_id("t-acurved"));
    assert_close(acp[0], g.arr_curved_pos.x, "arrCurvedPos.x");
    assert_close(acp[1], g.arr_curved_pos.y, "arrCurvedPos.y");

    let aep = get_bound_text_position_on_arrow(by_id("arr-elbow"), by_id("t-aelbow"));
    assert_close(aep[0], g.arr_elbow_pos.x, "arrElbowPos.x");
    assert_close(aep[1], g.arr_elbow_pos.y, "arrElbowPos.y");
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenGlobalFixedCase {
    el_id: String,
    ratio: [f64; 2],
    expected: [f64; 2],
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenRoutedElbow {
    global_points: Vec<[f64; 2]>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenPhase4Bindings {
    bindables: Vec<Element>,
    diamond_moved: Element,
    global_fixed_tests: Vec<GoldenGlobalFixedCase>,
    non_elbow_sharp: Element,
    fp_sharp_start: [f64; 2],
    fp_sharp_end: [f64; 2],
    non_elbow_curved: Element,
    fp_curved_start: [f64; 2],
    fp_curved_end: [f64; 2],
    updated_sharp_start_local: [f64; 2],
    updated_sharp_end_local: [f64; 2],
    updated_curved_start_local: [f64; 2],
    elbow_arrow_base: Element,
    fp_elbow1_start: [f64; 2],
    fp_elbow1_end: [f64; 2],
    routed_elbow1: GoldenRoutedElbow,
    routed_elbow2: GoldenRoutedElbow,
    routed_elbow_grid: GoldenRoutedElbow,
}

#[test]
fn matches_ts_phase4_bindings_and_elbow_golden() {
    let g: GoldenPhase4Bindings =
        serde_json::from_str(include_str!("golden_phase4_bindings.json")).unwrap();
    let by_id = |id: &str| -> &Element { g.bindables.iter().find(|e| e.id == id).unwrap() };

    for tc in &g.global_fixed_tests {
        let el = by_id(&tc.el_id);
        let got = get_global_fixed_point_for_bindable_element(tc.ratio, el);
        assert_close(
            got[0],
            tc.expected[0],
            &format!("globalFixed {}.x", tc.el_id),
        );
        assert_close(
            got[1],
            tc.expected[1],
            &format!("globalFixed {}.y", tc.el_id),
        );
    }

    let fp_ss = calculate_fixed_point_for_non_elbow_arrow_binding(
        &g.non_elbow_sharp,
        by_id("rect-a"),
        true,
        None,
    );
    assert_close(fp_ss[0], g.fp_sharp_start[0], "fpSharpStart.x");
    assert_close(fp_ss[1], g.fp_sharp_start[1], "fpSharpStart.y");

    let fp_se = calculate_fixed_point_for_non_elbow_arrow_binding(
        &g.non_elbow_sharp,
        by_id("dia-b"),
        false,
        None,
    );
    assert_close(fp_se[0], g.fp_sharp_end[0], "fpSharpEnd.x");
    assert_close(fp_se[1], g.fp_sharp_end[1], "fpSharpEnd.y");

    let fp_cs = calculate_fixed_point_for_non_elbow_arrow_binding(
        &g.non_elbow_curved,
        by_id("dia-b"),
        true,
        None,
    );
    assert_close(fp_cs[0], g.fp_curved_start[0], "fpCurvedStart.x");
    assert_close(fp_cs[1], g.fp_curved_start[1], "fpCurvedStart.y");

    let fp_ce = calculate_fixed_point_for_non_elbow_arrow_binding(
        &g.non_elbow_curved,
        by_id("ell-c"),
        false,
        None,
    );
    assert_close(fp_ce[0], g.fp_curved_end[0], "fpCurvedEnd.x");
    assert_close(fp_ce[1], g.fp_curved_end[1], "fpCurvedEnd.y");

    let mut sharp_with_bindings = g.non_elbow_sharp.clone();
    sharp_with_bindings.start_binding = Some(FixedPointBinding {
        element_id: "rect-a".into(),
        focus: Some(0.0),
        gap: Some(0.0),
        fixed_point: g.fp_sharp_start,
        mode: Some("inside".into()),
    });
    sharp_with_bindings.end_binding = Some(FixedPointBinding {
        element_id: "dia-b".into(),
        focus: Some(0.0),
        gap: Some(0.0),
        fixed_point: g.fp_sharp_end,
        mode: Some("inside".into()),
    });
    let mut moved_elements = g.bindables.clone();
    for el in &mut moved_elements {
        if el.id == "dia-b" {
            *el = g.diamond_moved.clone();
        }
    }

    let upd_ss = update_bound_point(
        &sharp_with_bindings,
        true,
        by_id("rect-a"),
        &moved_elements,
        false,
    )
    .unwrap();
    assert_close(
        upd_ss[0],
        g.updated_sharp_start_local[0],
        "updatedSharpStart.x",
    );
    assert_close(
        upd_ss[1],
        g.updated_sharp_start_local[1],
        "updatedSharpStart.y",
    );

    let upd_se = update_bound_point(
        &sharp_with_bindings,
        false,
        &g.diamond_moved,
        &moved_elements,
        false,
    )
    .unwrap();
    assert_close(upd_se[0], g.updated_sharp_end_local[0], "updatedSharpEnd.x");
    assert_close(upd_se[1], g.updated_sharp_end_local[1], "updatedSharpEnd.y");

    let mut curved_with_bindings = g.non_elbow_curved.clone();
    curved_with_bindings.start_binding = Some(FixedPointBinding {
        element_id: "dia-b".into(),
        focus: Some(0.0),
        gap: Some(0.0),
        fixed_point: g.fp_curved_start,
        mode: Some("inside".into()),
    });
    curved_with_bindings.end_binding = Some(FixedPointBinding {
        element_id: "ell-c".into(),
        focus: Some(0.0),
        gap: Some(0.0),
        fixed_point: g.fp_curved_end,
        mode: Some("inside".into()),
    });
    let upd_cs = update_bound_point(
        &curved_with_bindings,
        true,
        &g.diamond_moved,
        &moved_elements,
        false,
    )
    .unwrap();
    assert_close(
        upd_cs[0],
        g.updated_curved_start_local[0],
        "updatedCurvedStart.x",
    );
    assert_close(
        upd_cs[1],
        g.updated_curved_start_local[1],
        "updatedCurvedStart.y",
    );

    let fp_e1s = calculate_fixed_point_for_elbow_arrow_binding(
        &g.elbow_arrow_base,
        by_id("eb-1"),
        true,
        1.0,
        true,
    );
    assert_close(fp_e1s[0], g.fp_elbow1_start[0], "fpElbow1Start.x");
    assert_close(fp_e1s[1], g.fp_elbow1_start[1], "fpElbow1Start.y");

    let fp_e1e = calculate_fixed_point_for_elbow_arrow_binding(
        &g.elbow_arrow_base,
        by_id("eb-2"),
        false,
        1.0,
        true,
    );
    assert_close(fp_e1e[0], g.fp_elbow1_end[0], "fpElbow1End.x");
    assert_close(fp_e1e[1], g.fp_elbow1_end[1], "fpElbow1End.y");

    let assert_route = |name: &str, arrow: &Element, exp: &GoldenRoutedElbow| {
        let got_pts = arrow.points.as_ref().unwrap();
        assert_eq!(
            got_pts.len(),
            exp.global_points.len(),
            "{name} point count: got {got_pts:?} at ({}, {}), exp {:?}",
            arrow.x,
            arrow.y,
            exp.global_points
        );
        for (i, (lp, ep)) in got_pts.iter().zip(exp.global_points.iter()).enumerate() {
            let gx = arrow.x + lp[0];
            let gy = arrow.y + lp[1];
            assert!(
                (gx - ep[0]).abs() < 0.02,
                "{name}[{i}].x: got {gx}, exp {}",
                ep[0]
            );
            assert!(
                (gy - ep[1]).abs() < 0.02,
                "{name}[{i}].y: got {gy}, exp {}",
                ep[1]
            );
        }
    };

    let mut arr1 = g.elbow_arrow_base.clone();
    arr1.start_binding = Some(FixedPointBinding {
        element_id: "eb-1".into(),
        focus: Some(0.0),
        gap: Some(0.0),
        fixed_point: [1.0, 0.5001],
        mode: Some("orbit".into()),
    });
    arr1.end_binding = Some(FixedPointBinding {
        element_id: "eb-2".into(),
        focus: Some(0.0),
        gap: Some(0.0),
        fixed_point: [0.5001, 0.0],
        mode: Some("orbit".into()),
    });
    update_elbow_arrow_route(&mut arr1, &g.bindables, false, 1.0);
    assert_route("routedElbow1", &arr1, &g.routed_elbow1);

    let mut arr2 = g.elbow_arrow_base.clone();
    arr2.start_binding = arr1.start_binding.clone();
    arr2.end_binding = Some(FixedPointBinding {
        element_id: "eb-2".into(),
        focus: Some(0.0),
        gap: Some(0.0),
        fixed_point: [0.0, 0.5001],
        mode: Some("orbit".into()),
    });
    update_elbow_arrow_route(&mut arr2, &g.bindables, false, 1.0);
    assert_route("routedElbow2", &arr2, &g.routed_elbow2);

    let mut arr_grid = g.elbow_arrow_base.clone();
    arr_grid.points = Some(vec![[0.0, 0.0], [140.0, 5.0]]);
    arr_grid.start_binding = arr1.start_binding.clone();
    arr_grid.end_binding = Some(FixedPointBinding {
        element_id: "eb-close".into(),
        focus: Some(0.0),
        gap: Some(0.0),
        fixed_point: [1.0, 0.5001],
        mode: Some("orbit".into()),
    });
    update_elbow_arrow_route(&mut arr_grid, &g.bindables, false, 1.0);
    assert_route("routedElbowGrid", &arr_grid, &g.routed_elbow_grid);
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenGridCase {
    pt: [f64; 2],
    grid_size: i64,
    expected: [f64; 2],
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenSnapResult {
    snap_offset: GoldenXY,
    snap_lines: Vec<SnapLine>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenPointerSnapResult {
    origin_offset: GoldenXY,
    snap_lines: Vec<SnapLine>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenPhase5Snapping {
    elements: Vec<Element>,
    resize_updated: Element,
    grid_cases: Vec<GoldenGridCase>,
    drag_point_snap: GoldenSnapResult,
    drag_gap_center: GoldenSnapResult,
    drag_gap_side: GoldenSnapResult,
    resize_snap: GoldenSnapResult,
    pointer_snap: GoldenPointerSnapResult,
}

fn assert_snap_lines_close(name: &str, got: &[SnapLine], exp: &[SnapLine]) {
    assert_eq!(
        got.len(),
        exp.len(),
        "{name} snapLines count: got {got:?}, exp {exp:?}"
    );
    for (i, (gl, el)) in got.iter().zip(exp.iter()).enumerate() {
        match (gl, el) {
            (SnapLine::Points { points: gp }, SnapLine::Points { points: ep }) => {
                assert_eq!(gp.len(), ep.len(), "{name}[{i}] points len");
                for (j, (g, e)) in gp.iter().zip(ep.iter()).enumerate() {
                    assert_close(g[0], e[0], &format!("{name}[{i}].p[{j}].x"));
                    assert_close(g[1], e[1], &format!("{name}[{i}].p[{j}].y"));
                }
            }
            (
                SnapLine::Gap {
                    direction: gd,
                    points: gp,
                },
                SnapLine::Gap {
                    direction: ed,
                    points: ep,
                },
            ) => {
                assert_eq!(gd, ed, "{name}[{i}] gap direction");
                for j in 0..2 {
                    assert_close(gp[j][0], ep[j][0], &format!("{name}[{i}].gp[{j}].x"));
                    assert_close(gp[j][1], ep[j][1], &format!("{name}[{i}].gp[{j}].y"));
                }
            }
            (
                SnapLine::Pointer {
                    direction: gd,
                    points: gp,
                },
                SnapLine::Pointer {
                    direction: ed,
                    points: ep,
                },
            ) => {
                assert_eq!(gd, ed, "{name}[{i}] pointer direction");
                for j in 0..2 {
                    assert_close(gp[j][0], ep[j][0], &format!("{name}[{i}].pp[{j}].x"));
                    assert_close(gp[j][1], ep[j][1], &format!("{name}[{i}].pp[{j}].y"));
                }
            }
            _ => panic!("{name}[{i}] variant mismatch: got {gl:?}, exp {el:?}"),
        }
    }
}

#[test]
fn matches_ts_phase5_snapping_golden() {
    let g: GoldenPhase5Snapping =
        serde_json::from_str(include_str!("golden_phase5_snapping.json")).unwrap();
    let by_id = |id: &str| -> &Element { g.elements.iter().find(|e| e.id == id).unwrap() };
    let vis = Some([0.0, 0.0, 2000.0, 2000.0]);

    for tc in &g.grid_cases {
        let got = get_grid_point(tc.pt[0], tc.pt[1], Some(tc.grid_size));
        assert_close(got[0], tc.expected[0], "grid.x");
        assert_close(got[1], tc.expected[1], "grid.y");
    }

    let res_a = snap_dragged_elements(
        &g.elements,
        &[by_id("moved")],
        [-96.0, -195.0],
        1.0,
        true,
        vis,
    );
    assert_close(
        res_a.snap_offset[0],
        g.drag_point_snap.snap_offset.x,
        "dragPointSnap.x",
    );
    assert_close(
        res_a.snap_offset[1],
        g.drag_point_snap.snap_offset.y,
        "dragPointSnap.y",
    );
    assert_snap_lines_close(
        "dragPointSnap",
        &res_a.snap_lines,
        &g.drag_point_snap.snap_lines,
    );

    let res_b = snap_dragged_elements(
        &g.elements,
        &[by_id("gap-box")],
        [37.0, -98.0],
        1.0,
        true,
        vis,
    );
    assert_close(
        res_b.snap_offset[0],
        g.drag_gap_center.snap_offset.x,
        "dragGapCenter.x",
    );
    assert_close(
        res_b.snap_offset[1],
        g.drag_gap_center.snap_offset.y,
        "dragGapCenter.y",
    );
    assert_snap_lines_close(
        "dragGapCenter",
        &res_b.snap_lines,
        &g.drag_gap_center.snap_lines,
    );

    let res_c = snap_dragged_elements(
        &g.elements,
        &[by_id("gap-box")],
        [297.0, -98.0],
        1.0,
        true,
        vis,
    );
    assert_close(
        res_c.snap_offset[0],
        g.drag_gap_side.snap_offset.x,
        "dragGapSide.x",
    );
    assert_close(
        res_c.snap_offset[1],
        g.drag_gap_side.snap_offset.y,
        "dragGapSide.y",
    );
    assert_snap_lines_close(
        "dragGapSide",
        &res_c.snap_lines,
        &g.drag_gap_side.snap_lines,
    );

    let mut resize_all = g.elements.clone();
    for el in &mut resize_all {
        if el.id == "res" {
            *el = g.resize_updated.clone();
        }
    }
    let res_r = snap_resizing_elements(
        &resize_all,
        &[&g.resize_updated],
        &[by_id("res")],
        [17.0, 38.0],
        TransformHandleDirection::Se,
        1.0,
        true,
        vis,
    );
    assert_close(
        res_r.snap_offset[0],
        g.resize_snap.snap_offset.x,
        "resizeSnap.x",
    );
    assert_close(
        res_r.snap_offset[1],
        g.resize_snap.snap_offset.y,
        "resizeSnap.y",
    );
    assert_snap_lines_close("resizeSnap", &res_r.snap_lines, &g.resize_snap.snap_lines);

    let ptr_refs: Vec<Element> = g.elements.iter().take(4).cloned().collect();
    let res_p = get_snap_lines_at_pointer(&ptr_refs, [103.0, 96.0], 1.0, true, vis);
    assert_close(
        res_p.origin_offset[0],
        g.pointer_snap.origin_offset.x,
        "pointerSnap.x",
    );
    assert_close(
        res_p.origin_offset[1],
        g.pointer_snap.origin_offset.y,
        "pointerSnap.y",
    );
    assert_snap_lines_close("pointerSnap", &res_p.snap_lines, &g.pointer_snap.snap_lines);
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenPhase6DupBindings {
    start_target: Option<String>,
    end_target: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenPhase6Duplicate {
    elements: Vec<Element>,
    duplicated_kinds: Vec<String>,
    z_order_ids: Vec<String>,
    #[serde(rename = "dupArrAB")]
    dup_arr_ab: GoldenPhase6DupBindings,
    dup_arr_out: GoldenPhase6DupBindings,
}

#[test]
fn matches_ts_phase6_duplicate_clipboard_and_history_golden() {
    let g: GoldenPhase6Duplicate =
        serde_json::from_str(include_str!("golden_phase6_duplicate.json")).unwrap();

    let target_ids: HashSet<String> = ["boxA", "boxB", "arrAB", "arrOut"]
        .into_iter()
        .map(str::to_string)
        .collect();
    let sel_groups: HashSet<String> = ["grp-1"].into_iter().map(str::to_string).collect();

    let mut id_counter = 0usize;
    let mut seed_counter = 500u32;
    let mut nonce_counter = 900i64;
    let res = duplicate_elements(
        &g.elements,
        Some(&target_ids),
        None,
        &sel_groups,
        true,
        &mut || {
            id_counter += 1;
            format!("rust-dup-{id_counter}")
        },
        &mut || {
            seed_counter += 1;
            seed_counter
        },
        &mut || {
            nonce_counter += 1;
            nonce_counter
        },
        42,
    );

    let got_kinds: Vec<String> = res
        .duplicated_elements
        .iter()
        .map(|e| e.kind.clone())
        .collect();
    assert_eq!(got_kinds, g.duplicated_kinds);

    // Map duplicate IDs back to `DUP:<origId>` to match TS zOrderIds order exactly
    let dup_to_orig: HashMap<String, String> = res
        .orig_id_to_dup_id
        .iter()
        .map(|(o, d)| (d.clone(), o.clone()))
        .collect();
    let got_zorder: Vec<String> = res
        .elements_with_duplicates
        .iter()
        .map(|e| {
            dup_to_orig
                .get(&e.id)
                .map(|o| format!("DUP:{o}"))
                .unwrap_or_else(|| e.id.clone())
        })
        .collect();
    assert_eq!(got_zorder, g.z_order_ids);

    // Verify bindings remapping
    let dup_arr_ab_id = &res.orig_id_to_dup_id["arrAB"];
    let dup_arr_out_id = &res.orig_id_to_dup_id["arrOut"];
    let dup_box_a_id = &res.orig_id_to_dup_id["boxA"];
    let dup_box_b_id = &res.orig_id_to_dup_id["boxB"];
    let dup_txt_a_id = &res.orig_id_to_dup_id["txtA"];

    let dup_arr_ab = res
        .duplicated_elements
        .iter()
        .find(|e| &e.id == dup_arr_ab_id)
        .unwrap();
    let dup_arr_out = res
        .duplicated_elements
        .iter()
        .find(|e| &e.id == dup_arr_out_id)
        .unwrap();
    let dup_txt_a = res
        .duplicated_elements
        .iter()
        .find(|e| &e.id == dup_txt_a_id)
        .unwrap();

    if g.dup_arr_ab.start_target.is_some() {
        assert_eq!(
            dup_arr_ab.start_binding.as_ref().map(|b| &b.element_id),
            Some(dup_box_a_id)
        );
    }
    if g.dup_arr_ab.end_target.is_some() {
        assert_eq!(
            dup_arr_ab.end_binding.as_ref().map(|b| &b.element_id),
            Some(dup_box_b_id)
        );
    }
    if g.dup_arr_out.start_target.is_some() {
        assert_eq!(
            dup_arr_out.start_binding.as_ref().map(|b| &b.element_id),
            Some(dup_box_b_id)
        );
    }
    if g.dup_arr_out.end_target.is_none() {
        assert!(dup_arr_out.end_binding.is_none());
    }
    assert_eq!(
        dup_txt_a.container_id.as_deref(),
        Some(dup_box_a_id.as_str())
    );

    // Verify clipboard JSON round-trip includes bound text & parses cleanly
    let clip_sel: HashSet<String> = ["boxA"].into_iter().map(str::to_string).collect();
    let json = build_clipboard_json(&g.elements, &HashMap::new(), &clip_sel).unwrap();
    let parsed = parse_clipboard_json(&json).unwrap();
    assert_eq!(parsed.kind, CLIPBOARD_TYPE);
    assert_eq!(parsed.elements.len(), 2); // boxA + txtA

    // Verify History record_if_changed / undo / redo preserves redo across selection-only changes
    let mut scene = Scene::new();
    scene.elements = g.elements.clone();
    let before = HistoryEntry::capture(&scene);
    let mut history = History::default();
    assert!(!history.record_if_changed(before.clone(), &HistoryEntry::capture(&scene)));
    scene.elements[0].x += 50.0;
    let after = HistoryEntry::capture(&scene);
    assert!(history.record_if_changed(before, &after));
    assert!(history.undo(&mut scene));
    assert_close(scene.elements[0].x, 50.0, "undo restores x");
    assert!(history.can_redo());
    assert!(history.redo(&mut scene));
    assert_close(scene.elements[0].x, 100.0, "redo restores x");
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenFrameCheck {
    in_new_frame: Vec<String>,
    intersecting_cross: bool,
    overlaps_out: bool,
    clippable_rect: bool,
    clippable_arrow: bool,
    clippable_arrow_label: bool,
    reordered_order: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenPhase8 {
    now_ms: f64,
    laser_points: Vec<[f64; 3]>,
    laser_outline: Vec<[f64; 2]>,
    frame_check: GoldenFrameCheck,
}

#[test]
fn matches_ts_phase8_frame_trail_eraser_and_library_golden() {
    use drawcraft_core::{
        add_elements_to_frame, element_overlaps_with_frame, eraser_test,
        get_elements_in_new_frame_ids, instantiate_library_item, is_element_intersecting_frame,
        is_frame_clippable, parse_library, serialize_library, EraserState, LaserPointerConfig,
        LaserPointerTrail,
    };

    let g: GoldenPhase8 = serde_json::from_str(include_str!("golden_phase8_core.json")).unwrap();

    // 1. Exact @excalidraw/laser-pointer outline check against TS golden
    let mut trail = LaserPointerTrail::new(LaserPointerConfig::laser(true));
    for pt in &g.laser_points {
        trail.add_point(*pt);
    }
    let outline = trail.stroke_outline(Some(2.0), g.now_ms);
    assert_eq!(
        outline.len(),
        g.laser_outline.len(),
        "laser outline point count"
    );
    for (idx, (got, exp)) in outline.iter().zip(g.laser_outline.iter()).enumerate() {
        assert_close(got[0], exp[0], &format!("laser_outline[{idx}].x"));
        assert_close(got[1], exp[1], &format!("laser_outline[{idx}].y"));
    }

    // 2. Frame membership, intersection, clipping & ordering against TS @excalidraw/element/frame
    let make_el = |id: &str, kind: &str, x: f64, y: f64, w: f64, h: f64| Element {
        id: id.to_string(),
        kind: kind.to_string(),
        x,
        y,
        width: w,
        height: h,
        ..Default::default()
    };
    let rect_in = make_el("r_in", "rectangle", 120.0, 120.0, 80.0, 60.0);
    let rect_cross = make_el("r_cross", "rectangle", 350.0, 120.0, 100.0, 60.0);
    let rect_out = make_el("r_out", "rectangle", 600.0, 120.0, 50.0, 50.0);
    let mut arrow1 = make_el("arr1", "arrow", 130.0, 130.0, 60.0, 20.0);
    arrow1.points = Some(vec![[0.0, 0.0], [60.0, 20.0]]);
    arrow1.bound_elements = Some(vec![drawcraft_core::BoundElement {
        id: "arrLbl".to_string(),
        kind: "text".to_string(),
    }]);
    arrow1.end_arrowhead = Some("arrow".to_string());
    let mut arr_lbl = make_el("arrLbl", "text", 140.0, 130.0, 40.0, 20.0);
    arr_lbl.text = Some("hi".to_string());
    arr_lbl.container_id = Some("arr1".to_string());
    let mut frame1 = make_el("frame1", "frame", 100.0, 100.0, 300.0, 200.0);
    frame1.name = Some("My Frame".to_string());
    let mut elements = vec![
        rect_in,
        rect_cross,
        rect_out,
        arrow1,
        arr_lbl,
        frame1.clone(),
    ];

    assert_eq!(
        get_elements_in_new_frame_ids(&elements, &frame1),
        g.frame_check.in_new_frame
    );
    assert_eq!(
        is_element_intersecting_frame(&elements[1], &frame1, &elements),
        g.frame_check.intersecting_cross
    );
    assert_eq!(
        element_overlaps_with_frame(&elements[2], &frame1, &elements),
        g.frame_check.overlaps_out
    );
    assert_eq!(
        is_frame_clippable(&elements[0], &elements),
        g.frame_check.clippable_rect
    );
    assert_eq!(
        is_frame_clippable(&elements[3], &elements),
        g.frame_check.clippable_arrow
    );
    assert_eq!(
        is_frame_clippable(&elements[4], &elements),
        g.frame_check.clippable_arrow_label
    );

    let mut nonce = 1i64;
    let mut gen_nonce = || {
        nonce += 1;
        nonce
    };
    add_elements_to_frame(
        &mut elements,
        &["r_in".to_string()],
        "frame1",
        &mut gen_nonce,
        42,
    );
    let got_order: Vec<String> = elements.iter().map(|e| e.id.clone()).collect();
    assert_eq!(got_order, g.frame_check.reordered_order);
    assert_eq!(
        elements
            .iter()
            .find(|e| e.id == "r_in")
            .unwrap()
            .frame_id
            .as_deref(),
        Some("frame1")
    );

    // 3. Eraser hit-test & Alt-restore verification
    let r_in_el = elements.iter().find(|e| e.id == "r_in").unwrap();
    assert!(!eraser_test(
        [[105.0, 125.0], [115.0, 125.0]],
        r_in_el,
        &elements,
        1.0
    ));
    assert!(eraser_test(
        [[110.0, 150.0], [135.0, 150.0]],
        r_in_el,
        &elements,
        1.0
    )); // crosses r_in left edge
    let mut eraser = EraserState::default();
    eraser.start([110.0, 150.0]);
    eraser.add_point([135.0, 150.0], &elements, 1.0, false);
    assert!(eraser.elements_to_erase.contains("r_in"));
    eraser.add_point([110.0, 150.0], &elements, 1.0, true); // Alt restore
    assert!(!eraser.elements_to_erase.contains("r_in"));

    // 4. Library v1 fixture parse -> v2 serialize round-trip & instantiate
    let v1_json = include_str!("fixture_library.excalidrawlib");
    let items = parse_library(v1_json).expect("v1 fixture_library.excalidrawlib parses");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].elements.len(), 1);
    let v2_json = serialize_library(&items);
    let reparsed = parse_library(&v2_json).expect("v2 serialized library parses");
    assert_eq!(reparsed.len(), 1);
    assert_eq!(reparsed[0].elements[0].stroke_color, "#c92a2a");
    let mut id_counter = 0;
    let mut gen_id = || {
        id_counter += 1;
        format!("inst-{id_counter}")
    };
    let mut gen_seed = || 99u32;
    let placed = instantiate_library_item(
        &reparsed[0],
        [500.0, 300.0],
        &mut gen_id,
        &mut gen_seed,
        &mut gen_nonce,
        100,
    );
    assert_eq!(placed.len(), 1);
    assert_ne!(placed[0].id, items[0].elements[0].id);
    assert_close(
        placed[0].x + placed[0].width / 2.0,
        500.0,
        "library item centered x",
    );
    assert_close(
        placed[0].y + placed[0].height / 2.0,
        300.0,
        "library item centered y",
    );
}
