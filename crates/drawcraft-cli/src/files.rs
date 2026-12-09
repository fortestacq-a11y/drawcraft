//! File operations for `drawcraft-cli`: info, diff, export, convert, render, run.

use std::collections::BTreeMap;
use std::path::Path;

use drawcraft_core::{get_common_bounds, try_serialize_scene};
use drawcraft_engine::batch::{refuse_unknown_step_keys, step_name, BatchStep};
use drawcraft_engine::{file_access, Session};
use drawcraft_render::{export_to_png_bytes, export_to_svg_string, ExportConfig};
use serde_json::{json, Value};

use crate::{CliError, CliResult, Io};

fn load_session(path: &str) -> CliResult<Session> {
    let mut s = Session::new();
    s.open_file(path).map_err(CliError::Failed)?;
    Ok(s)
}

fn count_by_type(s: &Session) -> BTreeMap<String, usize> {
    let mut map = BTreeMap::new();
    for el in s.ctrl.scene.non_deleted_elements() {
        *map.entry(el.kind.clone()).or_insert(0) += 1;
    }
    map
}

pub fn info(path: &str, as_json: bool, io: &mut Io) -> CliResult<i32> {
    let s = load_session(path)?;
    let total = s.ctrl.scene.non_deleted_elements().count();
    let by_type = count_by_type(&s);
    let bounds = get_common_bounds(s.ctrl.scene.non_deleted_elements());
    let files = s.ctrl.scene.files.len();
    let frames = s
        .ctrl
        .scene
        .non_deleted_elements()
        .filter(|e| e.is_frame_like())
        .count();

    if as_json {
        let v = json!({
            "file": path,
            "elementCount": total,
            "frameCount": frames,
            "fileCount": files,
            "darkMode": s.ctrl.scene.dark_mode,
            "viewBackgroundColor": s.ctrl.scene.view_background_color,
            "bounds": bounds.map(|b| [b[0], b[1], b[2], b[3]]),
            "byType": by_type,
        });
        drop(writeln!(
            io.out,
            "{}",
            serde_json::to_string_pretty(&v).unwrap_or_default()
        ));
    } else {
        drop(writeln!(
            io.out,
            "{path} — {total} elements ({frames} frames, {files} files)"
        ));
        for (k, v) in &by_type {
            drop(writeln!(io.out, "  {k}: {v}"));
        }
        if let Some(b) = bounds {
            drop(writeln!(
                io.out,
                "  bounds: [{:.1}, {:.1}, {:.1}, {:.1}]",
                b[0], b[1], b[2], b[3]
            ));
        }
    }
    Ok(0)
}

fn file_counts(s: &Session) -> BTreeMap<String, usize> {
    let mut c = BTreeMap::new();
    c.insert(
        "elements".into(),
        s.ctrl.scene.non_deleted_elements().count(),
    );
    c.insert("files".into(), s.ctrl.scene.files.len());
    c.insert(
        "bindings".into(),
        s.ctrl
            .scene
            .non_deleted_elements()
            .filter(|e| e.start_binding.is_some() || e.end_binding.is_some())
            .count(),
    );
    for (k, v) in count_by_type(s) {
        c.insert(format!("type:{k}"), v);
    }
    c
}

pub fn diff(a_path: &str, b_path: &str, as_json: bool, io: &mut Io) -> CliResult<i32> {
    let sa = load_session(a_path)?;
    let sb = load_session(b_path)?;
    let ca = file_counts(&sa);
    let cb = file_counts(&sb);
    let mut keys: Vec<String> = ca.keys().chain(cb.keys()).cloned().collect();
    keys.sort();
    keys.dedup();
    let mut changed = serde_json::Map::new();
    for k in &keys {
        let va = ca.get(k).copied().unwrap_or(0);
        let vb = cb.get(k).copied().unwrap_or(0);
        if va != vb {
            changed.insert(k.clone(), json!({ "a": va, "b": vb }));
        }
    }
    let same = changed.is_empty();
    if as_json {
        let out = json!({
            "same": same,
            "a": ca,
            "b": cb,
            "changed": changed,
        });
        drop(writeln!(
            io.out,
            "{}",
            serde_json::to_string_pretty(&out).unwrap_or_default()
        ));
    } else if same {
        drop(writeln!(io.out, "same counts"));
    } else {
        for (k, v) in &changed {
            let va = v["a"].as_u64().unwrap_or(0);
            let vb = v["b"].as_u64().unwrap_or(0);
            let delta = vb as i64 - va as i64;
            drop(writeln!(io.out, "{k}: {va} -> {vb} ({delta:+})"));
        }
    }
    Ok(if same { 0 } else { 1 })
}

pub struct ExportOpts {
    pub format: Option<String>,
    pub scale: f64,
    pub dark: bool,
    pub background: bool,
    pub embed_scene: bool,
    pub padding: f64,
}

fn resolve_format(explicit: Option<&str>, out_path: &str) -> CliResult<String> {
    if let Some(f) = explicit {
        return Ok(f.to_ascii_lowercase());
    }
    let ext = Path::new(out_path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" | "svg" | "drawcraft" | "excalidraw" => Ok(ext),
        "json" => Ok("drawcraft".into()),
        _ => Err(CliError::Usage(format!(
            "cannot infer export format from `{out_path}` (pass --format)"
        ))),
    }
}

pub fn export(file: &str, out: &str, opts: &ExportOpts, io: &mut Io) -> CliResult<i32> {
    let s = load_session(file)?;
    let fmt = resolve_format(opts.format.as_deref(), out)?;
    let mut cfg = ExportConfig::from_scene(&s.ctrl.scene);
    cfg.export_scale = opts.scale;
    cfg.export_background = opts.background;
    if opts.dark {
        cfg.export_with_dark_mode = true;
    }
    cfg.export_embed_scene = opts.embed_scene;
    cfg.padding = opts.padding.max(0.0);

    let bytes = match fmt.as_str() {
        "png" => export_to_png_bytes(&s.ctrl.scene, &cfg).map_err(CliError::Failed)?,
        "svg" => export_to_svg_string(&s.ctrl.scene, &cfg)
            .map_err(CliError::Failed)?
            .into_bytes(),
        "drawcraft" | "excalidraw" => try_serialize_scene(&s.ctrl.scene)
            .map_err(|e| CliError::Failed(format!("serialize failed: {e}")))?
            .into_bytes(),
        other => return Err(CliError::Usage(format!("unsupported format `{other}`"))),
    };
    file_access::write(out, &bytes).map_err(CliError::Failed)?;
    drop(writeln!(
        io.out,
        "Exported {fmt} ({} bytes) -> {out}",
        bytes.len()
    ));
    Ok(0)
}

pub fn convert(input: &str, output: &str, io: &mut Io) -> CliResult<i32> {
    let opts = ExportOpts {
        format: None,
        scale: 1.0,
        dark: false,
        background: true,
        embed_scene: true,
        padding: 10.0,
    };
    export(input, output, &opts, io)
}

pub fn render(file: &str, out: &str, scale: f64, dark: bool, io: &mut Io) -> CliResult<i32> {
    let opts = ExportOpts {
        format: Some("png".into()),
        scale,
        dark,
        background: true,
        embed_scene: false,
        padding: 10.0,
    };
    export(file, out, &opts, io)
}

fn parse_script(raw: &str) -> CliResult<Vec<BatchStep>> {
    let trimmed = raw.trim();
    let items: Vec<Value> = if trimmed.starts_with('[') {
        serde_json::from_str(trimmed).map_err(|e| CliError::Failed(format!("script JSON: {e}")))?
    } else if trimmed.starts_with('{') {
        if let Ok(obj) = serde_json::from_str::<Value>(trimmed) {
            if let Some(cmds) = obj.get("commands").and_then(Value::as_array) {
                cmds.clone()
            } else {
                vec![obj]
            }
        } else {
            parse_jsonl(trimmed)?
        }
    } else {
        parse_jsonl(trimmed)?
    };

    let mut steps = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        refuse_unknown_step_keys(i, item).map_err(CliError::Failed)?;
        let cmd = item
            .get("command")
            .and_then(Value::as_str)
            .ok_or_else(|| CliError::Failed(format!("step {i}: `command` (string) is required")))?
            .to_string();
        let params = match item.get("params") {
            None | Some(Value::Null) => json!({}),
            Some(v @ Value::Object(_)) => v.clone(),
            Some(_) => {
                return Err(CliError::Failed(format!(
                    "step {i} ({cmd}): `params` must be an object"
                )))
            }
        };
        let name = step_name(i, item).map_err(CliError::Failed)?;
        steps.push(BatchStep {
            command: cmd,
            params,
            name,
        });
    }
    Ok(steps)
}

fn parse_jsonl(raw: &str) -> CliResult<Vec<Value>> {
    let mut out = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() || t.starts_with("//") {
            continue;
        }
        let v: Value = serde_json::from_str(t)
            .map_err(|e| CliError::Failed(format!("script line {}: {e}", idx + 1)))?;
        out.push(v);
    }
    Ok(out)
}

pub fn run_script(
    script_path: &str,
    input: Option<&str>,
    out: Option<&str>,
    io: &mut Io,
) -> CliResult<i32> {
    let raw = file_access::read_to_string(script_path).map_err(CliError::Failed)?;
    let steps = parse_script(&raw)?;
    let mut session = match input {
        Some(p) => load_session(p)?,
        None => Session::new(),
    };
    if steps.is_empty() {
        return Err(CliError::Failed("script has no commands".into()));
    }
    match session.execute_batch(&steps, false) {
        Ok(Value::Array(results)) => {
            for (i, (step, res)) in steps.iter().zip(results.iter()).enumerate() {
                drop(writeln!(
                    io.out,
                    "{}",
                    json!({
                        "step": i,
                        "command": step.command,
                        "ok": true,
                        "result": res,
                    })
                ));
            }
            if let Some(out_path) = out {
                session
                    .save_file(Some(out_path))
                    .map_err(CliError::Failed)?;
            }
            Ok(0)
        }
        Ok(_) => Err(CliError::Failed("unexpected batch result".into())),
        Err(err) => {
            drop(writeln!(
                io.out,
                "{}",
                json!({
                    "ok": false,
                    "error": err,
                    "rolledBack": true,
                })
            ));
            Ok(1)
        }
    }
}
