#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use drawcraft_core::{
    measure_text, parse_scene, BinaryFileData, BoundElement, Element, ImageCrop, Roundness,
    RoundnessType, Scene, SnapDirection, SnapLine, DEFAULT_FONT_FAMILY,
};
use drawcraft_render::{
    encode_data_url, export_to_png_bytes, export_to_svg_string, extract_png_scene_metadata,
    extract_svg_scene_metadata, ExportConfig, InteractiveOverlay, Renderer,
};
use tiny_skia::{Color, Pixmap};

#[test]
fn static_cache_hits_on_interactive_changes_and_renders_sample_scene() {
    let json = include_str!("../../drawcraft-core/tests/sample_scene.drawcraft");
    let loaded = parse_scene(json).unwrap();
    let mut scene = Scene::new();
    scene.elements = loaded.elements;
    scene.view_background_color = loaded.view_background_color;

    let mut renderer = Renderer::new();
    let overlay = InteractiveOverlay::default();

    let non_white = {
        let pm1 = renderer
            .render(&scene, &overlay, 800.0, 600.0, 1.0)
            .unwrap();
        assert_eq!(pm1.width(), 800);
        assert_eq!(pm1.height(), 600);
        pm1.pixels()
            .iter()
            .filter(|p| p.red() != 255 || p.green() != 255 || p.blue() != 255)
            .count()
    };
    assert_eq!(renderer.static_render_count, 1);
    assert_eq!(renderer.static_cache_hits, 0);
    assert!(
        non_white > 1000,
        "expected shapes to render, got {non_white} non-white pixels"
    );

    // Selecting an element and drawing a marquee MUST hit the static cache
    scene
        .selected_element_ids
        .insert(scene.elements[0].id.clone());
    let overlay_sel = InteractiveOverlay {
        marquee: Some([10.0, 10.0, 150.0, 150.0]),
        ..Default::default()
    };
    let _pm2 = renderer
        .render(&scene, &overlay_sel, 800.0, 600.0, 1.0)
        .unwrap();
    assert_eq!(renderer.static_render_count, 1);
    assert_eq!(renderer.static_cache_hits, 1);

    // Panning camera invalidates static cache
    scene.camera.scroll_x += 25.0;
    let _pm3 = renderer
        .render(&scene, &overlay_sel, 800.0, 600.0, 1.0)
        .unwrap();
    assert_eq!(renderer.static_render_count, 2);
    assert_eq!(renderer.static_cache_hits, 1);

    // Static revision bump invalidates static cache
    scene.bump_static_revision();
    let _pm4 = renderer
        .render(&scene, &overlay_sel, 800.0, 600.0, 1.0)
        .unwrap();
    assert_eq!(renderer.static_render_count, 3);
}

#[test]
fn renders_phase2_elements_linear_freedraw_text_and_image() {
    // Build a 16x16 red+blue PNG in memory
    let mut img_pm = Pixmap::new(16, 16).unwrap();
    for y in 0..16 {
        for x in 0..16 {
            let color = if x < 8 {
                Color::from_rgba8(220, 40, 40, 255)
            } else {
                Color::from_rgba8(40, 90, 220, 255)
            };
            img_pm.pixels_mut()[y * 16 + x] = color.premultiply().to_color_u8();
        }
    }
    let png_bytes = img_pm.encode_png().unwrap();
    let data_url = encode_data_url("image/png", &png_bytes);

    let mut scene = Scene::new();
    scene.files.insert(
        "file-1".into(),
        BinaryFileData {
            mime_type: "image/png".into(),
            id: "file-1".into(),
            data_url,
            created: 1,
            last_retrieved: None,
        },
    );

    // 1. Line
    scene.elements.push(Element {
        id: "l1".into(),
        kind: "line".into(),
        x: 40.0,
        y: 40.0,
        width: 120.0,
        height: 40.0,
        stroke_color: "#1971c2".into(),
        points: Some(vec![[0.0, 0.0], [60.0, 40.0], [120.0, 0.0]]),
        roundness: Some(Roundness {
            kind: RoundnessType::ProportionalRadius,
            value: None,
        }),
        ..Default::default()
    });

    // 2. Arrow
    scene.elements.push(Element {
        id: "a1".into(),
        kind: "arrow".into(),
        x: 40.0,
        y: 120.0,
        width: 140.0,
        height: 30.0,
        stroke_color: "#e03131".into(),
        points: Some(vec![[0.0, 0.0], [140.0, 30.0]]),
        end_arrowhead: Some("triangle".into()),
        ..Default::default()
    });

    // 3. Freedraw
    scene.elements.push(Element {
        id: "f1".into(),
        kind: "freedraw".into(),
        x: 220.0,
        y: 40.0,
        width: 80.0,
        height: 60.0,
        stroke_color: "#2f9e44".into(),
        points: Some(vec![
            [0.0, 0.0],
            [20.0, 15.0],
            [45.0, 10.0],
            [70.0, 45.0],
            [80.0, 60.0],
        ]),
        simulate_pressure: Some(true),
        ..Default::default()
    });

    // 4. Text
    let (tw, th) = measure_text("Phase 2 Text!", DEFAULT_FONT_FAMILY, 24.0, 1.25);
    scene.elements.push(Element {
        id: "t1".into(),
        kind: "text".into(),
        x: 40.0,
        y: 200.0,
        width: tw,
        height: th,
        stroke_color: "#1e1e1e".into(),
        text: Some("Phase 2 Text!".into()),
        font_family: Some(DEFAULT_FONT_FAMILY),
        font_size: Some(24.0),
        line_height: Some(1.25),
        text_align: Some("left".into()),
        ..Default::default()
    });

    // 5. Image with horizontal flip + crop right half (blue side) + roundness
    scene.elements.push(Element {
        id: "i1".into(),
        kind: "image".into(),
        x: 240.0,
        y: 160.0,
        width: 80.0,
        height: 80.0,
        file_id: Some("file-1".into()),
        status: Some("saved".into()),
        scale: Some([-1.0, 1.0]),
        crop: Some(ImageCrop {
            x: 8.0,
            y: 0.0,
            width: 8.0,
            height: 16.0,
            natural_width: 16.0,
            natural_height: 16.0,
        }),
        roundness: Some(Roundness {
            kind: RoundnessType::AdaptiveRadius,
            value: None,
        }),
        ..Default::default()
    });

    // 6. Image placeholder
    scene.elements.push(Element {
        id: "i2".into(),
        kind: "image".into(),
        x: 360.0,
        y: 160.0,
        width: 80.0,
        height: 80.0,
        file_id: Some("missing-file".into()),
        status: Some("pending".into()),
        ..Default::default()
    });

    let mut renderer = Renderer::new();
    let pm = renderer
        .render(&scene, &InteractiveOverlay::default(), 520.0, 320.0, 1.0)
        .unwrap();

    // Sample center of cropped blue image (x=280, y=200): must be bluish (B > 180, R < 80)
    let center_px = pm.pixels()[200 * 520 + 280];
    assert!(
        center_px.blue() > 180 && center_px.red() < 80,
        "expected cropped blue pixel at (280,200), got {center_px:?}"
    );

    // Sample center of placeholder image (x=400, y=200): non-white gray/icon
    let ph_px = pm.pixels()[200 * 520 + 400];
    assert!(
        ph_px.red() < 245 && ph_px.green() < 245 && ph_px.blue() < 245,
        "expected placeholder pixel at (400,200), got {ph_px:?}"
    );
}

#[test]
fn arrow_label_cuts_even_odd_gap_through_arrow_shaft() {
    let mut scene = Scene::new();
    // Horizontal red arrow from (20, 100) -> (260, 100) with a bound blank-middle label ("   ")
    // or spaced text so center pixel (140, 100) is inside the padded label hole!
    scene.elements.push(Element {
        id: "arr".into(),
        kind: "arrow".into(),
        x: 20.0,
        y: 100.0,
        width: 240.0,
        height: 0.0,
        stroke_color: "#e03131".into(),
        stroke_width: 4.0,
        roughness: 0,
        points: Some(vec![[0.0, 0.0], [240.0, 0.0]]),
        end_arrowhead: Some("arrow".into()),
        bound_elements: Some(vec![BoundElement {
            id: "lbl".into(),
            kind: "text".into(),
        }]),
        ..Default::default()
    });
    scene.elements.push(Element {
        id: "lbl".into(),
        kind: "text".into(),
        x: 0.0,
        y: 0.0,
        width: 60.0,
        height: 24.0,
        text: Some("     ".into()),
        container_id: Some("arr".into()),
        font_family: Some(DEFAULT_FONT_FAMILY),
        font_size: Some(20.0),
        line_height: Some(1.25),
        label_position: Some(0.5),
        ..Default::default()
    });

    let mut renderer = Renderer::new();
    let pm = renderer
        .render(&scene, &InteractiveOverlay::default(), 300.0, 200.0, 1.0)
        .unwrap();

    // At x=40, y=100 (left of label), arrow shaft should be red
    let left_px = pm.pixels()[100 * 300 + 40];
    assert!(
        left_px.red() > 180 && left_px.green() < 100,
        "expected red arrow shaft at (40,100), got {left_px:?}"
    );

    // At x=140, y=100 (midpoint inside label hole), shaft is clipped -> background white!
    let hole_px = pm.pixels()[100 * 300 + 140];
    assert_eq!(
        (hole_px.red(), hole_px.green(), hole_px.blue()),
        (255, 255, 255),
        "expected white background inside even-odd arrow label gap at (140,100), got {hole_px:?}"
    );
}

#[test]
fn renders_grid_and_snap_alignment_guides() {
    let mut scene = Scene::new();
    scene.grid_mode_enabled = true;
    scene.grid_size = 20;
    scene.grid_step = 5;

    let mut renderer = Renderer::new();
    let overlay = InteractiveOverlay {
        snap_lines: vec![
            SnapLine::Points {
                points: vec![[50.0, 20.0], [50.0, 180.0]],
            },
            SnapLine::Gap {
                direction: SnapDirection::Horizontal,
                points: [[120.0, 100.0], [220.0, 100.0]],
            },
        ],
        ..Default::default()
    };

    let pm = renderer
        .render(&scene, &overlay, 300.0, 220.0, 1.0)
        .unwrap();

    // Grid bold line at x=100 (multiple of grid_size*step = 100) should be #dddddd (221)
    let grid_px = pm.pixels()[15 * 300 + 100];
    assert_eq!(
        (grid_px.red(), grid_px.green(), grid_px.blue()),
        (0xdd, 0xdd, 0xdd),
        "expected bold grid pixel at (100,15), got {grid_px:?}"
    );

    // Alignment snap line (#ff6b6b = 255, 107, 107) at x=50, y=90
    let snap_px = pm.pixels()[90 * 300 + 50];
    assert_eq!(
        (snap_px.red(), snap_px.green(), snap_px.blue()),
        (0xff, 0x6b, 0x6b),
        "expected snap alignment guide pixel at (50,90), got {snap_px:?}"
    );

    // Horizontal gap guide at x=170, y=100
    let gap_px = pm.pixels()[100 * 300 + 170];
    assert_eq!(
        (gap_px.red(), gap_px.green(), gap_px.blue()),
        (0xff, 0x6b, 0x6b),
        "expected gap guide pixel at (170,100), got {gap_px:?}"
    );
}

#[test]
fn exports_png_and_svg_with_embedded_scene_and_roundtrips() {
    let json = include_str!("../../drawcraft-core/tests/sample_phase3_4.drawcraft");
    let loaded = parse_scene(json).unwrap();
    let mut scene = Scene::new();
    scene.elements = loaded.elements;
    scene.view_background_color = loaded.view_background_color;
    scene.files = loaded.files;

    // 1. Transparent 2x PNG export with embedded scene
    let png_cfg = ExportConfig {
        export_background: false,
        export_with_dark_mode: false,
        export_embed_scene: true,
        export_scale: 2.0,
        padding: 10.0,
    };
    let png_bytes = export_to_png_bytes(&scene, &png_cfg).unwrap();
    let decoded_img = image::load_from_memory(&png_bytes).unwrap().to_rgba8();
    assert!(
        decoded_img.width() > 1600,
        "2x scale should double width: {}",
        decoded_img.width()
    );
    assert_eq!(
        decoded_img.get_pixel(0, 0).0[3],
        0,
        "corner pixel must be transparent"
    );

    let meta_from_png = extract_png_scene_metadata(&png_bytes).unwrap();
    let reparsed_png = parse_scene(&meta_from_png).unwrap();
    assert_eq!(reparsed_png.elements.len(), scene.elements.len());
    assert_eq!(reparsed_png.elements[0].id, scene.elements[0].id);

    // 2. Dark-mode SVG export with embedded scene, font faces & arrow label mask
    let svg_cfg = ExportConfig {
        export_background: true,
        export_with_dark_mode: true,
        export_embed_scene: true,
        export_scale: 1.0,
        padding: 10.0,
    };
    let svg = export_to_svg_string(&scene, &svg_cfg).unwrap();
    assert!(svg.starts_with("<svg version=\"1.1\" xmlns=\"http://www.w3.org/2000/svg\""));
    assert!(svg.contains("<!-- svg-source:drawcraft -->"));
    assert!(svg.contains("<style class=\"style-fonts\">"));
    assert!(svg.contains("@font-face { font-family: \"Excalifont\";"));
    assert!(svg.contains("mask=\"url(#mask-arr-elbow-flow)\""));
    assert!(svg.contains("fill=\"#121212\""));

    let meta_from_svg = extract_svg_scene_metadata(&svg).unwrap();
    let reparsed_svg = parse_scene(&meta_from_svg).unwrap();
    assert_eq!(reparsed_svg.elements.len(), scene.elements.len());
    assert_eq!(reparsed_svg.elements[10].id, scene.elements[10].id);
}

#[test]
fn renders_frames_clipped_trails_erasure_and_frame_export() {
    use drawcraft_core::{Element, FillStyle, LaserPointerConfig, LaserPointerTrail};

    let mut scene = Scene::new();
    let mut frame = Element {
        id: "f1".to_string(),
        kind: "frame".to_string(),
        x: 40.0,
        y: 50.0,
        width: 120.0,
        height: 100.0,
        name: Some("Card Frame".to_string()),
        roughness: 0,
        ..Default::default()
    };
    frame.stroke_color = "#bbb".to_string();

    // Child box extends outside right edge of frame (x=100..220); pixels beyond x=160 must clip
    let child_box = Element {
        id: "c1".to_string(),
        kind: "rectangle".to_string(),
        x: 100.0,
        y: 70.0,
        width: 120.0,
        height: 50.0,
        background_color: "#e03131".to_string(),
        stroke_color: "#e03131".to_string(),
        fill_style: FillStyle::Solid,
        roughness: 0,
        frame_id: Some("f1".to_string()),
        ..Default::default()
    };

    // Child arrow extending beyond right edge must NOT be clipped
    let child_arrow = Element {
        id: "a1".to_string(),
        kind: "arrow".to_string(),
        x: 100.0,
        y: 100.0,
        width: 100.0,
        height: 0.0,
        stroke_color: "#1971c2".to_string(),
        roughness: 0,
        stroke_width: 4.0,
        points: Some(vec![[0.0, 0.0], [100.0, 0.0]]),
        end_arrowhead: Some("arrow".to_string()),
        frame_id: Some("f1".to_string()),
        ..Default::default()
    };

    scene.elements = vec![child_box, child_arrow, frame];

    let mut renderer = Renderer::new();
    let mut overlay = InteractiveOverlay::default();
    let pm = renderer
        .render(&scene, &overlay, 300.0, 220.0, 1.0)
        .unwrap();

    // Inside frame + child_box at (130, 80): red fill present (not white background)
    let in_px = pm.pixels()[80 * 300 + 130];
    assert!(
        in_px.red() > 200 && in_px.blue() < 80,
        "expected red inside frame at (130,80), got {in_px:?}"
    );

    // Outside frame right edge (frame stops at x=160) at (185, 80): clipped child_box must remain white
    let out_px = pm.pixels()[80 * 300 + 185];
    assert_eq!(
        (out_px.red(), out_px.green(), out_px.blue()),
        (255, 255, 255),
        "child_box outside frame must be clipped at (185,80), got {out_px:?}"
    );

    // Unclipped child_arrow at (180, 100): blue stroke must NOT be clipped
    let arr_px = pm.pixels()[100 * 300 + 180];
    assert!(
        arr_px.blue() > 150 && arr_px.red() < 80,
        "arrow extending outside frame must not be clipped, got {arr_px:?}"
    );

    // Laser trail renders on interactive overlay without invalidating static cache
    let before_static = renderer.static_render_count;
    let mut laser = LaserPointerTrail::new(LaserPointerConfig::laser(true));
    laser.add_point([20.0, 180.0, 1000.0]);
    laser.add_point([60.0, 180.0, 1010.0]);
    laser.add_point([100.0, 180.0, 1020.0]);
    overlay.laser_trails = vec![laser.stroke_outline(Some(4.0), 1020.0)];
    let pm2 = renderer
        .render(&scene, &overlay, 300.0, 220.0, 1.0)
        .unwrap();
    let laser_px = pm2.pixels()[180 * 300 + 60];
    assert_eq!(
        renderer.static_render_count, before_static,
        "laser trail must hit static cache"
    );
    assert!(
        laser_px.red() > 200 && laser_px.green() < 80,
        "expected red laser trail at (60,180), got {laser_px:?}"
    );

    // SVG export includes frame clipPath and frame label text
    let svg = export_to_svg_string(
        &scene,
        &ExportConfig {
            export_background: true,
            export_with_dark_mode: false,
            export_embed_scene: false,
            export_scale: 1.0,
            padding: 10.0,
        },
    )
    .unwrap();
    assert!(svg.contains("<clipPath id=\"frame-clip-f1\">"));
    assert!(svg.contains("clip-path=\"url(#frame-clip-f1)\""));
    assert!(svg.contains(">Card Frame</text>"));
}

#[test]
fn cpu_oracle_render_is_byte_deterministic_and_bounds_safe() {
    let json = include_str!("../../drawcraft-core/tests/sample_scene.drawcraft");
    let loaded = parse_scene(json).unwrap();
    let mut scene = Scene::new();
    scene.elements = loaded.elements;
    scene.view_background_color = loaded.view_background_color;

    let overlay = InteractiveOverlay::default();
    let mut r1 = Renderer::new();
    let mut r2 = Renderer::new();
    let pm1 = r1.render(&scene, &overlay, 640.0, 480.0, 2.0).unwrap();
    let pm2 = r2.render(&scene, &overlay, 640.0, 480.0, 2.0).unwrap();
    assert_eq!(pm1.data(), pm2.data());

    let cfg = ExportConfig::from_scene(&scene);
    let png1 = export_to_png_bytes(&scene, &cfg).unwrap();
    let png2 = export_to_png_bytes(&scene, &cfg).unwrap();
    assert_eq!(png1, png2);

    // Non-finite viewport/dpr clamps safely without panicking or OOMing.
    let mut r3 = Renderer::new();
    assert!(r3
        .render(&scene, &overlay, f32::NAN, 100.0, f32::INFINITY)
        .is_some());

    // Oversized export dimensions return a typed Err instead of panicking or allocating gigabytes.
    let mut huge_scene = Scene::new();
    huge_scene.elements.push(Element {
        id: "huge".to_string(),
        kind: "rectangle".to_string(),
        width: 100_000.0,
        height: 100_000.0,
        ..Default::default()
    });
    assert!(export_to_png_bytes(&huge_scene, &cfg).is_err());
}

#[test]
fn composite_revision_skips_redundant_recomposite_and_invalidates_on_overlay_or_selection_change() {
    let json = include_str!("../../drawcraft-core/tests/sample_scene.drawcraft");
    let loaded = parse_scene(json).unwrap();
    let mut scene = Scene::new();
    scene.elements = loaded.elements;
    scene.view_background_color = loaded.view_background_color;

    let mut renderer = Renderer::new();
    let empty = InteractiveOverlay::default();

    assert_eq!(renderer.composite_revision(), 0);
    renderer.render(&scene, &empty, 800.0, 600.0, 1.0).unwrap();
    let rev1 = renderer.composite_revision();
    assert!(rev1 > 0);
    assert_eq!(renderer.composite_cache_hits, 0);

    // Repeating an identical render must reuse the composite pixmap without bumping revision.
    renderer.render(&scene, &empty, 800.0, 600.0, 1.0).unwrap();
    assert_eq!(renderer.composite_revision(), rev1);
    assert_eq!(renderer.composite_cache_hits, 1);

    // Changing selection without changing static_revision must bump composite revision.
    scene
        .selected_element_ids
        .insert(scene.elements[0].id.clone());
    renderer.render(&scene, &empty, 800.0, 600.0, 1.0).unwrap();
    let rev2 = renderer.composite_revision();
    assert!(rev2 > rev1);

    // Idle frame with steady selection also hits composite cache.
    renderer.render(&scene, &empty, 800.0, 600.0, 1.0).unwrap();
    assert_eq!(renderer.composite_revision(), rev2);
    assert_eq!(renderer.composite_cache_hits, 2);

    // Non-empty overlay change must bump composite revision.
    let marquee = InteractiveOverlay {
        marquee: Some([10.0, 10.0, 120.0, 120.0]),
        ..Default::default()
    };
    renderer
        .render(&scene, &marquee, 800.0, 600.0, 1.0)
        .unwrap();
    let rev3 = renderer.composite_revision();
    assert!(rev3 > rev2);

    // Explicit invalidation must force recomposite on next render.
    renderer.invalidate_static_cache();
    renderer
        .render(&scene, &marquee, 800.0, 600.0, 1.0)
        .unwrap();
    assert!(renderer.composite_revision() > rev3);
}
