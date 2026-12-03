use excalidraw_core::{parse_scene, Scene};
use excalidraw_render::{InteractiveOverlay, Renderer};

#[test]
fn static_cache_hits_on_interactive_changes_and_renders_sample_scene() {
    let json = include_str!("../../excalidraw-core/tests/sample_scene.excalidraw");
    let loaded = parse_scene(json).unwrap();
    let mut scene = Scene::new();
    scene.elements = loaded.elements;
    scene.view_background_color = loaded.view_background_color;

    let mut renderer = Renderer::new();
    let overlay = InteractiveOverlay::default();

    let non_white = {
        let pm1 = renderer.render(&scene, &overlay, 800.0, 600.0, 1.0).unwrap();
        assert_eq!(pm1.width(), 800);
        assert_eq!(pm1.height(), 600);
        pm1.pixels()
            .iter()
            .filter(|p| p.red() != 255 || p.green() != 255 || p.blue() != 255)
            .count()
    };
    assert_eq!(renderer.static_render_count, 1);
    assert_eq!(renderer.static_cache_hits, 0);
    assert!(non_white > 1000, "expected shapes to render, got {non_white} non-white pixels");

    // Selecting an element and drawing a marquee MUST hit the static cache
    scene.selected_element_ids.insert(scene.elements[0].id.clone());
    let overlay_sel = InteractiveOverlay {
        marquee: Some([10.0, 10.0, 150.0, 150.0]),
    };
    let _pm2 = renderer.render(&scene, &overlay_sel, 800.0, 600.0, 1.0).unwrap();
    assert_eq!(renderer.static_render_count, 1);
    assert_eq!(renderer.static_cache_hits, 1);

    // Panning camera invalidates static cache
    scene.camera.scroll_x += 25.0;
    let _pm3 = renderer.render(&scene, &overlay_sel, 800.0, 600.0, 1.0).unwrap();
    assert_eq!(renderer.static_render_count, 2);
    assert_eq!(renderer.static_cache_hits, 1);

    // Static revision bump invalidates static cache
    scene.bump_static_revision();
    let _pm4 = renderer.render(&scene, &overlay_sel, 800.0, 600.0, 1.0).unwrap();
    assert_eq!(renderer.static_render_count, 3);
}
