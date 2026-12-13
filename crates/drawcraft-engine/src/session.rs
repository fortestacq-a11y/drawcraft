//! Engine session wrapping `EditorController` with command dispatch, batch rollback, and file I/O.

use std::path::PathBuf;

use drawcraft_core::{try_serialize_scene, HistoryEntry};
use drawcraft_render::{
    export_to_png_bytes, export_to_svg_string, extract_png_scene_metadata,
    extract_svg_scene_metadata, ExportConfig,
};
use serde_json::{json, Value};

use crate::batch::{BatchScope, BatchStep};
use crate::cmd::{find_command, refuse_unknown_params};
use crate::file_access;
use crate::interaction::{EditorController, Tool};

pub struct Session {
    pub ctrl: EditorController,
    pub current_file_path: Option<PathBuf>,
    pub saved_static_revision: u64,
    pub message: Option<String>,
    pub viewport_size: (f32, f32),
    in_batch: bool,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        let ctrl = EditorController::new();
        let rev = ctrl.scene.static_revision;
        Self {
            ctrl,
            current_file_path: None,
            saved_static_revision: rev,
            message: None,
            viewport_size: (1280.0, 800.0),
            in_batch: false,
        }
    }

    pub fn from_controller(ctrl: EditorController) -> Self {
        let rev = ctrl.scene.static_revision;
        Self {
            ctrl,
            current_file_path: None,
            saved_static_revision: rev,
            message: None,
            viewport_size: (1280.0, 800.0),
            in_batch: false,
        }
    }

    pub fn dirty(&self) -> bool {
        self.ctrl.scene.static_revision != self.saved_static_revision
    }

    pub fn mark_saved(&mut self) {
        self.saved_static_revision = self.ctrl.scene.static_revision;
    }

    pub fn display_name(&self) -> String {
        self.current_file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled")
            .to_string()
    }

    pub fn tool_name(tool: Tool) -> &'static str {
        match tool {
            Tool::Selection => "selection",
            Tool::Hand => "hand",
            Tool::Rectangle => "rectangle",
            Tool::Triangle => "triangle",
            Tool::Diamond => "diamond",
            Tool::Ellipse => "ellipse",
            Tool::Arrow => "arrow",
            Tool::Line => "line",
            Tool::Freedraw => "freedraw",
            Tool::Text => "text",
            Tool::Frame => "frame",
            Tool::Eraser => "eraser",
            Tool::Laser => "laser",
        }
    }

    pub fn parse_tool(name: &str) -> Result<Tool, String> {
        match name.to_ascii_lowercase().as_str() {
            "selection" | "select" | "pointer" => Ok(Tool::Selection),
            "hand" | "pan" => Ok(Tool::Hand),
            "rectangle" | "rect" => Ok(Tool::Rectangle),
            "triangle" => Ok(Tool::Triangle),
            "diamond" => Ok(Tool::Diamond),
            "ellipse" | "circle" => Ok(Tool::Ellipse),
            "arrow" => Ok(Tool::Arrow),
            "line" => Ok(Tool::Line),
            "freedraw" | "draw" | "pencil" => Ok(Tool::Freedraw),
            "text" => Ok(Tool::Text),
            "frame" => Ok(Tool::Frame),
            "eraser" => Ok(Tool::Eraser),
            "laser" => Ok(Tool::Laser),
            _ => Err(format!(
                "unknown tool `{name}` (selection|hand|rectangle|triangle|diamond|ellipse|arrow|line|freedraw|text|frame|eraser|laser)"
            )),
        }
    }

    /// Execute a single registered command by id.
    /// Mutating commands (`spec.history == true`) record a single undo step and roll back if `run` errors.
    pub fn execute(&mut self, id: &str, params: &Value) -> Result<Value, String> {
        let spec = find_command(id).ok_or_else(|| format!("unknown command `{id}`"))?;
        if !params.is_null() && !params.is_object() {
            return Err(format!("{id}: `params` must be an object"));
        }
        let empty = json!({});
        let p = if params.is_null() { &empty } else { params };
        refuse_unknown_params(id, p)?;

        if !spec.history {
            return crate::guard::run_guarded(|| (spec.run)(self, p));
        }

        let before = HistoryEntry::capture(&self.ctrl.scene);
        let result = crate::guard::run_guarded(|| (spec.run)(self, p));
        match result {
            Ok(val) => {
                let after = HistoryEntry::capture(&self.ctrl.scene);
                self.ctrl.history.record_if_changed(before, &after);
                Ok(val)
            }
            Err(err) => {
                before.restore_into(&mut self.ctrl.scene);
                Err(err)
            }
        }
    }

    /// Execute a sequence of `BatchStep`s as ONE undo step (nested batches share the outer step).
    /// With `on_error_continue == false` (default), any failure rolls back the entire batch.
    /// With `on_error_continue == true`, each failing step rolls back its own state and later steps keep running.
    pub fn execute_batch(
        &mut self,
        steps: &[BatchStep],
        on_error_continue: bool,
    ) -> Result<Value, String> {
        let is_outer = !self.in_batch;
        self.in_batch = true;
        let result = self.execute_batch_inner(steps, on_error_continue, is_outer);
        if is_outer {
            self.in_batch = false;
        }
        result
    }

    fn execute_batch_inner(
        &mut self,
        steps: &[BatchStep],
        on_error_continue: bool,
        record_history: bool,
    ) -> Result<Value, String> {
        let mut scope = BatchScope::new(steps)?;
        let batch_before = HistoryEntry::capture(&self.ctrl.scene);
        let mut step_outputs = Vec::with_capacity(steps.len());

        for (idx, step) in steps.iter().enumerate() {
            let resolved = match scope.resolve(&step.params) {
                Ok(v) => v,
                Err(err) => {
                    if on_error_continue {
                        scope.push_failed();
                        step_outputs.push(json!({
                            "step": idx,
                            "command": step.command,
                            "ok": false,
                            "error": err,
                        }));
                        continue;
                    }
                    batch_before.restore_into(&mut self.ctrl.scene);
                    return Err(format!("batch step {idx} ({}): {err}", step.command));
                }
            };

            let step_before = on_error_continue.then(|| HistoryEntry::capture(&self.ctrl.scene));
            let res = self.execute_raw_step(&step.command, &resolved);
            match res {
                Ok(val) => {
                    scope.push(val.clone());
                    if on_error_continue {
                        step_outputs.push(json!({
                            "step": idx,
                            "command": step.command,
                            "ok": true,
                            "result": val,
                        }));
                    } else {
                        step_outputs.push(val);
                    }
                }
                Err(err) => {
                    if on_error_continue {
                        if let Some(before) = step_before {
                            before.restore_into(&mut self.ctrl.scene);
                        }
                        scope.push_failed();
                        step_outputs.push(json!({
                            "step": idx,
                            "command": step.command,
                            "ok": false,
                            "error": err,
                        }));
                    } else {
                        batch_before.restore_into(&mut self.ctrl.scene);
                        return Err(format!("batch step {idx} ({}): {err}", step.command));
                    }
                }
            }
        }

        if record_history {
            let batch_after = HistoryEntry::capture(&self.ctrl.scene);
            self.ctrl
                .history
                .record_if_changed(batch_before, &batch_after);
        }
        Ok(Value::Array(step_outputs))
    }

    /// Execute a command inside a batch without pushing a separate undo step onto `History`.
    fn execute_raw_step(&mut self, id: &str, params: &Value) -> Result<Value, String> {
        let spec = find_command(id).ok_or_else(|| format!("unknown command `{id}`"))?;
        if !params.is_null() && !params.is_object() {
            return Err(format!("{id}: `params` must be an object"));
        }
        let empty = json!({});
        let p = if params.is_null() { &empty } else { params };
        refuse_unknown_params(id, p)?;
        crate::guard::run_guarded(|| (spec.run)(self, p))
    }

    pub fn open_file(&mut self, path: &str) -> Result<Value, String> {
        let p = std::path::Path::new(path);
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let json_str = match ext.as_str() {
            "png" => {
                let bytes = file_access::read(p)?;
                extract_png_scene_metadata(&bytes).ok_or_else(|| {
                    format!("{path}: PNG does not contain embedded DrawCraft/Excalidraw scene")
                })?
            }
            "svg" => {
                let svg = file_access::read_to_string(p)?;
                extract_svg_scene_metadata(&svg).ok_or_else(|| {
                    format!("{path}: SVG does not contain embedded DrawCraft/Excalidraw scene")
                })?
            }
            _ => file_access::read_to_string(p)?,
        };
        let (vw, vh) = self.viewport_size;
        self.ctrl.load_scene_str(&json_str, vw, vh)?;
        self.current_file_path = Some(p.to_path_buf());
        self.mark_saved();
        Ok(json!({
            "path": path,
            "elementCount": self.ctrl.scene.non_deleted_elements().count(),
            "fileCount": self.ctrl.scene.files.len(),
        }))
    }

    pub fn save_file(&mut self, path: Option<&str>) -> Result<Value, String> {
        let target = match path {
            Some(p) => PathBuf::from(p),
            None => self
                .current_file_path
                .clone()
                .ok_or_else(|| "no current file path; pass `path`".to_string())?,
        };
        let ext = target
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "png" {
            let mut cfg = ExportConfig::from_scene(&self.ctrl.scene);
            cfg.export_embed_scene = true;
            let bytes = export_to_png_bytes(&self.ctrl.scene, &cfg)?;
            file_access::write(&target, &bytes)?;
        } else if ext == "svg" {
            let mut cfg = ExportConfig::from_scene(&self.ctrl.scene);
            cfg.export_embed_scene = true;
            let svg = export_to_svg_string(&self.ctrl.scene, &cfg)?;
            file_access::write(&target, svg.as_bytes())?;
        } else {
            let json = try_serialize_scene(&self.ctrl.scene)
                .map_err(|e| format!("serialize scene failed: {e}"))?;
            file_access::write(&target, json.as_bytes())?;
        }
        self.current_file_path = Some(target.clone());
        self.mark_saved();
        Ok(json!({
            "path": target.display().to_string(),
            "elementCount": self.ctrl.scene.non_deleted_elements().count(),
        }))
    }
}
