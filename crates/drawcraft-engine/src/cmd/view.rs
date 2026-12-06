//! View, camera, dark mode, grid, and snapping commands.

use drawcraft_core::{MAX_ZOOM, MIN_ZOOM};
use serde_json::{json, Value};

use crate::cmd::CommandSpec;
use crate::params::{boolean, int, normalize_color, num, str_opt};
use crate::session::Session;
use crate::spec;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "view.zoom",
            "Zoom camera",
            "{zoom? (number) | in? (bool) | out? (bool) | reset? (bool) | fit? (bool)}",
            false,
            zoom
        ),
        spec!(
            "view.pan",
            "Pan camera by dx, dy",
            "{dx?, dy?}",
            false,
            pan
        ),
        spec!(
            "view.scroll",
            "Set camera scrollX, scrollY",
            "{x?, y?}",
            false,
            scroll
        ),
        spec!(
            "view.darkMode",
            "Set or toggle dark mode",
            "{on? (bool)}",
            false,
            dark_mode
        ),
        spec!(
            "view.grid",
            "Set or toggle grid mode",
            "{on? (bool), size?, step?}",
            false,
            grid
        ),
        spec!(
            "view.snap",
            "Set or toggle object snapping",
            "{on? (bool)}",
            false,
            snap
        ),
        spec!(
            "view.background",
            "Set canvas background color",
            "{color}",
            false,
            background
        ),
    ]
}

fn zoom(session: &mut Session, p: &Value) -> Result<Value, String> {
    let (vw, vh) = session.viewport_size;
    if boolean(p, "fit") == Some(true) {
        if let Some(bounds) = session.ctrl.scene.content_bounds() {
            session.ctrl.scene.camera.zoom_to_rect(bounds, vw, vh);
        }
    } else if boolean(p, "reset") == Some(true) {
        session.ctrl.scene.camera.zoom = 1.0;
    } else if boolean(p, "in") == Some(true) {
        session
            .ctrl
            .scene
            .camera
            .zoom_at(1.2, (vw / 2.0, vh / 2.0));
    } else if boolean(p, "out") == Some(true) {
        session
            .ctrl
            .scene
            .camera
            .zoom_at(1.0 / 1.2, (vw / 2.0, vh / 2.0));
    } else if let Some(z) = num(p, "zoom") {
        session.ctrl.scene.camera.zoom = z.clamp(MIN_ZOOM, MAX_ZOOM);
    }
    Ok(json!({
        "zoom": session.ctrl.scene.camera.zoom,
        "scrollX": session.ctrl.scene.camera.scroll_x,
        "scrollY": session.ctrl.scene.camera.scroll_y,
    }))
}

fn pan(session: &mut Session, p: &Value) -> Result<Value, String> {
    let dx = num(p, "dx").unwrap_or(0.0);
    let dy = num(p, "dy").unwrap_or(0.0);
    session.ctrl.scene.camera.scroll_x += dx;
    session.ctrl.scene.camera.scroll_y += dy;
    Ok(json!({
        "scrollX": session.ctrl.scene.camera.scroll_x,
        "scrollY": session.ctrl.scene.camera.scroll_y,
    }))
}

fn scroll(session: &mut Session, p: &Value) -> Result<Value, String> {
    if let Some(x) = num(p, "x") {
        session.ctrl.scene.camera.scroll_x = x;
    }
    if let Some(y) = num(p, "y") {
        session.ctrl.scene.camera.scroll_y = y;
    }
    Ok(json!({
        "scrollX": session.ctrl.scene.camera.scroll_x,
        "scrollY": session.ctrl.scene.camera.scroll_y,
    }))
}

fn dark_mode(session: &mut Session, p: &Value) -> Result<Value, String> {
    let next = boolean(p, "on").unwrap_or(!session.ctrl.scene.dark_mode);
    session.ctrl.scene.dark_mode = next;
    session.ctrl.scene.bump_static_revision();
    Ok(json!({ "darkMode": next }))
}

fn grid(session: &mut Session, p: &Value) -> Result<Value, String> {
    if let Some(on) = boolean(p, "on") {
        if session.ctrl.scene.grid_mode_enabled != on {
            session.ctrl.scene.toggle_grid_mode();
        }
    } else {
        session.ctrl.scene.toggle_grid_mode();
    }
    if let Some(sz) = int(p, "size") {
        session.ctrl.scene.grid_size = sz.max(2);
        session.ctrl.scene.bump_static_revision();
    }
    if let Some(st) = int(p, "step") {
        session.ctrl.scene.grid_step = st.max(1);
        session.ctrl.scene.bump_static_revision();
    }
    Ok(json!({
        "gridModeEnabled": session.ctrl.scene.grid_mode_enabled,
        "gridSize": session.ctrl.scene.grid_size,
        "gridStep": session.ctrl.scene.grid_step,
    }))
}

fn snap(session: &mut Session, p: &Value) -> Result<Value, String> {
    if let Some(on) = boolean(p, "on") {
        if session.ctrl.scene.objects_snap_mode_enabled != on {
            session.ctrl.scene.toggle_objects_snap_mode();
        }
    } else {
        session.ctrl.scene.toggle_objects_snap_mode();
    }
    Ok(json!({ "objectsSnapModeEnabled": session.ctrl.scene.objects_snap_mode_enabled }))
}

fn background(session: &mut Session, p: &Value) -> Result<Value, String> {
    let c = str_opt(p, "color").ok_or("view.background: `color` is required")?;
    session.ctrl.scene.view_background_color = normalize_color(c);
    session.ctrl.scene.bump_static_revision();
    Ok(json!({ "viewBackgroundColor": session.ctrl.scene.view_background_color }))
}
