use std::collections::{HashMap, HashSet};

use excalidraw_core::bounds::{get_element_absolute_coords, get_element_bounds, get_transform_handles};
use excalidraw_core::collision::{distance_to_element, hit_element_itself};
use excalidraw_core::groups::{add_elements_to_new_group, select_groups_from_elements, ungroup_selected_elements};
use excalidraw_core::io::{parse_scene, serialize_scene};
use excalidraw_core::scene::Scene;
use excalidraw_core::shape::{
    generate_element_shape, generate_element_shapes, get_freedraw_outline_points,
    GeneratedShapeItem,
};
use excalidraw_core::transform::{
    resize_multiple_elements_from_pointer, resize_single_element_from_pointer,
    rotate_multiple_elements, rotate_single_element, OriginalElements,
};
use excalidraw_core::text::{
    compute_bound_text_position, get_bound_text_max_width, get_bound_text_position_on_arrow,
    get_container_coords,
};
use excalidraw_core::zindex::ZOrderAction;
use excalidraw_core::{Element, TransformHandleDirection};
use excalidraw_rough::{Op, OpSetKind};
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
    let scene_json = include_str!("sample_scene.excalidraw");
    let loaded = parse_scene(scene_json).expect("sample_scene.excalidraw should parse");
    assert_eq!(loaded.elements.len(), 4);

    let golden: GoldenCore = serde_json::from_str(include_str!("golden_core.json")).unwrap();
    assert_eq!(golden.elements.len(), loaded.elements.len());

    for (el, g) in loaded.elements.iter().zip(golden.elements.iter()) {
        assert_eq!(el.id, g.id);

        let b = get_element_bounds(el, false);
        for i in 0..4 {
            assert_close(b[i], g.bounds[i], &format!("{} bounds[{i}]", el.id));
        }

        let abs = get_element_absolute_coords(el);
        for i in 0..6 {
            assert_close(abs[i], g.abs_coords[i], &format!("{} abs[{i}]", el.id));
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
                _ => panic!("{} handle {name} presence mismatch: got {h:?}, exp {exp:?}", el.id),
            }
        }

        let drawable = generate_element_shape(el).expect("shape should generate");
        assert_eq!(drawable.sets.len(), g.shape_sets.len(), "{} sets len", el.id);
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
                    Op::BCurveTo(x1, y1, x2, y2, x, y) => {
                        ("bcurveTo", vec![x1, y1, x2, y2, x, y])
                    }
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
        let mut el = Element::default();
        el.id = (*id).to_string();
        el.x = i as f64 * 100.0;
        el.y = 50.0;
        el.width = 80.0;
        el.height = 60.0;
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
    let orig_tl = excalidraw_math::point_rotate_rads(
        [orig.x, orig.y],
        [orig.x + orig.width / 2.0, orig.y + orig.height / 2.0],
        orig.angle,
    );
    let new_tl = excalidraw_math::point_rotate_rads(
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

        let abs = get_element_absolute_coords(el);
        for i in 0..6 {
            assert_close(abs[i], exp.abs_coords[i], &format!("{} abs[{i}]", el.id));
        }

        let b = get_element_bounds(el, false);
        for i in 0..4 {
            assert_close(b[i], exp.bounds[i], &format!("{} bounds[{i}]", el.id));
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
        for (di, (gd, ed)) in got_drawables.iter().zip(exp.rough_drawables.iter()).enumerate() {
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
