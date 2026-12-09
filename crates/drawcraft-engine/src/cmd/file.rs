//! File operations: `file.new`, `file.open`, `file.save`, `file.export`.

use base64::Engine as _;
use drawcraft_core::try_serialize_scene;
use drawcraft_render::{export_to_png_bytes, export_to_svg_string, ExportConfig};
use serde_json::{json, Value};

use crate::cmd::CommandSpec;
use crate::file_access;
use crate::interaction::EditorController;
use crate::params::{boolean, num, str_opt, str_req};
use crate::session::Session;
use crate::spec;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!("file.new", "New blank scene", "{}", false, new_file),
        spec!(
            "file.open",
            "Open .drawcraft, .excalidraw, .png, or .svg file",
            "{path}",
            false,
            open_file
        ),
        spec!(
            "file.save",
            "Save scene to disk",
            "{path?}",
            false,
            save_file
        ),
        spec!(
            "file.export",
            "Export scene as png, svg, drawcraft, or excalidraw",
            "{path?, format? (png|svg|drawcraft|excalidraw), scale?, background?, darkMode?, embedScene?, padding?}",
            false,
            export_file
        ),
    ]
}

fn new_file(session: &mut Session, _p: &Value) -> Result<Value, String> {
    session.ctrl = EditorController::new();
    session.current_file_path = None;
    session.mark_saved();
    Ok(json!({ "ok": true }))
}

fn open_file(session: &mut Session, p: &Value) -> Result<Value, String> {
    let path = str_req(p, "file.open", "path")?;
    session.open_file(path)
}

fn save_file(session: &mut Session, p: &Value) -> Result<Value, String> {
    session.save_file(str_opt(p, "path"))
}

pub fn export_file(session: &mut Session, p: &Value) -> Result<Value, String> {
    let path = str_opt(p, "path");
    let fmt = str_opt(p, "format")
        .map(str::to_ascii_lowercase)
        .or_else(|| {
            path.and_then(|s| std::path::Path::new(s).extension())
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
        })
        .unwrap_or_else(|| "png".to_string());

    let mut cfg = ExportConfig::from_scene(&session.ctrl.scene);
    if let Some(scale) = num(p, "scale") {
        if scale <= 0.0 {
            return Err("file.export: `scale` must be positive".into());
        }
        cfg.export_scale = scale.min(16.0);
    }
    if let Some(bg) = boolean(p, "background") {
        cfg.export_background = bg;
    }
    if let Some(dm) = boolean(p, "darkMode") {
        cfg.export_with_dark_mode = dm;
    }
    if let Some(em) = boolean(p, "embedScene") {
        cfg.export_embed_scene = em;
    }
    if let Some(pad) = num(p, "padding") {
        cfg.padding = pad.max(0.0);
    }

    let bytes = match fmt.as_str() {
        "png" => export_to_png_bytes(&session.ctrl.scene, &cfg)?,
        "svg" => export_to_svg_string(&session.ctrl.scene, &cfg)?.into_bytes(),
        "drawcraft" | "excalidraw" | "json" => try_serialize_scene(&session.ctrl.scene)
            .map_err(|e| format!("file.export: serialize failed: {e}"))?
            .into_bytes(),
        other => {
            return Err(format!(
                "file.export: unsupported format `{other}` (png|svg|drawcraft|excalidraw)"
            ))
        }
    };

    if let Some(out_path) = path {
        file_access::write(out_path, &bytes)?;
        Ok(json!({
            "path": out_path,
            "format": fmt,
            "bytes": bytes.len(),
        }))
    } else {
        Ok(json!({
            "format": fmt,
            "bytes": bytes.len(),
            "data": base64::engine::general_purpose::STANDARD.encode(&bytes),
        }))
    }
}
