//! JSON-RPC 2.0 framing and MCP lifecycle / tools / resources / prompts dispatch.

use std::io::{BufRead, Read, Write};
use std::sync::Arc;

use drawcraft_engine::file_access::{confined, Roots};
use serde_json::{json, Value};

use crate::backend::Backend;
use crate::prompts;
use crate::resources;
use crate::tools::{call_tool, tool_definitions, TOOL_NAMES};

pub const PROTOCOL_VERSION: &str = "2025-06-18";
pub const SUPPORTED_VERSIONS: &[&str] = &[PROTOCOL_VERSION, "2025-03-26", "2024-11-05"];

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const INTERNAL_ERROR: i64 = -32603;
pub const RESOURCE_NOT_FOUND: i64 = -32002;

const MAX_LINE: usize = 32 * 1024 * 1024;

pub const INSTRUCTIONS: &str = "DrawCraft is a hand-drawn whiteboard and diagramming application (Excalidraw-compatible). \
Coordinates are scene units (1 unit = 1 px at 100% zoom), x right and y DOWN. \
Shapes (rectangle, diamond, ellipse, stickynote, frame) use top-left (x, y) and (width, height). \
Arrows and lines use (x, y) as origin plus relative `points: [[0,0], [dx,dy], ...]`. \
To connect two shapes with a bound arrow and optional label, prefer `connect_elements` (or `arrow.connect` in a `batch` using {\"$ref\": \"boxA\"}). \
To place text inside a shape, pass `containerId` when calling `create_element` (or `text.create`). \
Every editor action is a command: discover ids and params with `list_commands`, run one with `run_command`, or run many atomically as ONE undo step with `batch` (supporting `as` + `$ref` / `$step` step references). \
Verify every diagram visually with `screenshot` (returns a PNG) and structurally with `inspect_scene` or `get_element`. \
Resources: drawcraft://scene, drawcraft://commands, drawcraft://element/{id}, drawcraft://command/{id}.";

pub struct Server {
    backend: Box<dyn Backend>,
    initialized: bool,
    roots: Option<Arc<Roots>>,
}

fn response(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message.into()}})
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(ToString::to_string)
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic".into())
}

impl Server {
    pub fn new(backend: Box<dyn Backend>) -> Self {
        Self {
            backend,
            initialized: false,
            roots: None,
        }
    }

    pub fn with_roots(mut self, roots: Option<Roots>) -> Self {
        self.roots = roots.map(Arc::new);
        self
    }

    pub fn headless() -> Self {
        Self::new(Box::new(crate::Headless::new()))
    }

    pub fn backend(&mut self) -> &mut dyn Backend {
        self.backend.as_mut()
    }

    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    pub fn serve(
        &mut self,
        mut input: impl BufRead,
        mut output: impl Write,
    ) -> std::io::Result<()> {
        let mut line = Vec::new();
        loop {
            line.clear();
            if (&mut input)
                .take((MAX_LINE + 1) as u64)
                .read_until(b'\n', &mut line)?
                == 0
            {
                break;
            }
            if line.last() == Some(&b'\n') {
                line.pop();
            }
            if line.len() > MAX_LINE {
                writeln!(
                    output,
                    "{}",
                    error(Value::Null, INVALID_REQUEST, "message too large")
                )?;
                output.flush()?;
                break;
            }
            let text = String::from_utf8_lossy(&line);
            if let Some(reply) = self.handle_line(&text) {
                output.write_all(reply.as_bytes())?;
                output.write_all(b"\n")?;
                output.flush()?;
            }
        }
        Ok(())
    }

    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        if line.len() > MAX_LINE {
            return Some(error(Value::Null, INVALID_REQUEST, "message too large").to_string());
        }
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        let reply = match serde_json::from_str::<Value>(line) {
            Ok(Value::Array(batch)) => {
                if batch.is_empty() {
                    Some(error(Value::Null, INVALID_REQUEST, "empty batch"))
                } else {
                    let replies: Vec<Value> = batch
                        .into_iter()
                        .take(1000)
                        .filter_map(|m| self.handle(m))
                        .collect();
                    (!replies.is_empty()).then_some(Value::Array(replies))
                }
            }
            Ok(msg) => self.handle(msg),
            Err(e) => Some(error(Value::Null, PARSE_ERROR, format!("parse error: {e}"))),
        };
        reply.map(|r| r.to_string())
    }

    pub fn handle(&mut self, msg: Value) -> Option<Value> {
        let Value::Object(o) = &msg else {
            return Some(error(
                Value::Null,
                INVALID_REQUEST,
                "message must be a JSON object",
            ));
        };
        let id = o.get("id").cloned();
        let Some(method) = o.get("method").and_then(Value::as_str) else {
            if o.contains_key("result") || o.contains_key("error") {
                return None;
            }
            return Some(error(
                id.filter(|i| i.is_string() || i.is_number())
                    .unwrap_or(Value::Null),
                INVALID_REQUEST,
                "missing `method` (a string)",
            ));
        };
        let params = o.get("params").cloned().unwrap_or(Value::Null);
        let Some(id) = id else {
            self.notification(method);
            return None;
        };
        if !(id.is_string() || id.is_number()) {
            return Some(error(
                Value::Null,
                INVALID_REQUEST,
                "`id` must be a string or number",
            ));
        }
        if !(params.is_object() || params.is_null()) {
            return Some(error(id, INVALID_PARAMS, "`params` must be an object"));
        }
        let roots = self.roots.clone();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            confined(roots.as_ref(), || self.request(method, &params))
        }))
        .unwrap_or_else(|p| {
            Err((
                INTERNAL_ERROR,
                format!(
                    "internal error in `{method}`: {}",
                    panic_message(p.as_ref())
                ),
            ))
        });
        Some(match r {
            Ok(r) => response(id, r),
            Err((code, m)) => error(id, code, m),
        })
    }

    fn roots_note(&self) -> String {
        let Some(r) = &self.roots else {
            return String::new();
        };
        let j = r.to_json();
        format!(
            " Files: only these folders may be read: {}; written: {} (any other path is refused).",
            j["read"], j["write"]
        )
    }

    fn notification(&mut self, method: &str) {
        match method {
            "notifications/initialized" => self.initialized = true,
            "notifications/cancelled"
            | "notifications/progress"
            | "notifications/roots/list_changed" => {}
            other => log::debug!("ignoring notification {other}"),
        }
    }

    fn request(&mut self, method: &str, params: &Value) -> Result<Value, (i64, String)> {
        match method {
            "initialize" => {
                let asked = params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or(PROTOCOL_VERSION);
                let version = if SUPPORTED_VERSIONS.contains(&asked) {
                    asked
                } else {
                    PROTOCOL_VERSION
                };
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": {
                        "tools": {"listChanged": false},
                        "resources": {"subscribe": false, "listChanged": false},
                        "prompts": {"listChanged": false},
                    },
                    "serverInfo": {
                        "name": "drawcraft",
                        "title": "DrawCraft",
                        "version": env!("CARGO_PKG_VERSION"),
                    },
                    "instructions": format!("{INSTRUCTIONS} Backend: {}.{}", self.backend.describe(), self.roots_note()),
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tool_definitions()})),
            "tools/call" => {
                let name = params
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or((INVALID_PARAMS, "missing tool `name` (a string)".to_string()))?;
                let args = params.get("arguments").cloned().unwrap_or(Value::Null);
                if !(args.is_object() || args.is_null()) {
                    return Err((INVALID_PARAMS, "`arguments` must be an object".into()));
                }
                if !TOOL_NAMES.contains(&name) {
                    return Err((INVALID_PARAMS, format!("unknown tool `{name}`")));
                }
                Ok(call_tool(self.backend.as_mut(), name, &args).to_value())
            }
            "resources/list" => Ok(resources::list()),
            "resources/templates/list" => Ok(resources::templates()),
            "resources/read" => {
                let uri = params
                    .get("uri")
                    .and_then(Value::as_str)
                    .ok_or((INVALID_PARAMS, "missing `uri` (a string)".to_string()))?;
                let v = resources::read(self.backend.as_mut(), uri).map_err(|e| match e {
                    resources::ReadError::NotFound(u) => {
                        (RESOURCE_NOT_FOUND, format!("resource not found: {u}"))
                    }
                    resources::ReadError::Backend(why) => (INTERNAL_ERROR, why),
                })?;
                Ok(json!({
                    "contents": [{
                        "uri": uri,
                        "mimeType": "application/json",
                        "text": serde_json::to_string(&v).unwrap_or_default(),
                    }]
                }))
            }
            "prompts/list" => Ok(prompts::list()),
            "prompts/get" => {
                let name = params.get("name").and_then(Value::as_str).ok_or((
                    INVALID_PARAMS,
                    "missing prompt `name` (a string)".to_string(),
                ))?;
                let args = params.get("arguments").cloned().unwrap_or(Value::Null);
                prompts::get(name, &args).map_err(|e| (INVALID_PARAMS, e))
            }
            "logging/setLevel" => Ok(json!({})),
            other => Err((METHOD_NOT_FOUND, format!("method not found: {other}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct PanickingBackend;
    impl Backend for PanickingBackend {
        fn call(&mut self, method: &str, _params: Value) -> Result<Value, String> {
            if method == "document.inspect" {
                panic!("{}", "formatted backend panic".to_string());
            }
            panic!("backend boom string");
        }

        fn has_ui(&self) -> bool {
            false
        }

        fn describe(&self) -> String {
            "panic-mock".to_string()
        }
    }

    #[test]
    fn server_handles_batches_bounds_responses_and_panics() {
        let dir = std::env::temp_dir();
        let roots = Roots::new(&[dir.to_string_lossy().into_owned()], &[]).unwrap();
        let mut srv = Server::headless().with_roots(Some(roots));

        // MAX_LINE enforcement in both handle_line and serve
        let oversized = "x".repeat(MAX_LINE + 1);
        let reply_str = srv
            .handle_line(&oversized)
            .expect("oversized returns error");
        let reply: Value = serde_json::from_str(&reply_str).unwrap();
        assert_eq!(reply["error"]["code"], INVALID_REQUEST);

        let mut out = Vec::new();
        let input = format!("{oversized}\n");
        srv.serve(input.as_bytes(), &mut out).unwrap();
        let served: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(served["error"]["code"], INVALID_REQUEST);

        // Empty batch, notification-only batch, mixed batch, response object, invalid id
        let empty_batch: Value = serde_json::from_str(&srv.handle_line("[]").unwrap()).unwrap();
        assert_eq!(empty_batch["error"]["code"], INVALID_REQUEST);

        assert!(srv
            .handle_line(r#"[{"jsonrpc":"2.0","method":"notifications/initialized"}]"#)
            .is_none());
        assert!(srv.is_initialized());

        let mixed = srv
            .handle_line(
                r#"[{"jsonrpc":"2.0","method":"notifications/cancelled"},{"jsonrpc":"2.0","id":7,"method":"ping"}]"#,
            )
            .unwrap();
        let mixed_v: Value = serde_json::from_str(&mixed).unwrap();
        assert_eq!(mixed_v.as_array().unwrap().len(), 1);
        assert_eq!(mixed_v[0]["id"], 7);

        // Response objects from peer are ignored
        assert!(srv
            .handle(json!({"jsonrpc": "2.0", "id": 1, "result": {}}))
            .is_none());

        // Missing method preserves string id and rejects non-string/num id to Null
        let missing_str = srv.handle(json!({"jsonrpc": "2.0", "id": "abc"})).unwrap();
        assert_eq!(missing_str["id"], "abc");
        let missing_bad_id = srv.handle(json!({"jsonrpc": "2.0", "id": true})).unwrap();
        assert_eq!(missing_bad_id["id"], Value::Null);

        // Non-string/number id on request rejected
        let bad_id = srv
            .handle(json!({"jsonrpc": "2.0", "id": true, "method": "ping"}))
            .unwrap();
        assert_eq!(bad_id["error"]["code"], INVALID_REQUEST);

        // roots_note included in initialize instructions
        let init = srv
            .handle(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}))
            .unwrap();
        let instr = init["result"]["instructions"].as_str().unwrap();
        assert!(instr.contains("only these folders may be read"), "{instr}");

        // Panicking backend isolated & message preserved
        let mut panic_srv = Server::new(Box::new(PanickingBackend));
        let panic_res = panic_srv
            .handle(json!({
                "jsonrpc": "2.0",
                "id": 9,
                "method": "resources/read",
                "params": {"uri": "drawcraft://scene"}
            }))
            .unwrap();
        assert_eq!(panic_res["error"]["code"], INTERNAL_ERROR);
        assert!(panic_res["error"]["message"]
            .as_str()
            .unwrap()
            .contains("formatted backend panic"));

        let panic_str_res = panic_srv
            .handle(json!({
                "jsonrpc": "2.0",
                "id": 10,
                "method": "resources/read",
                "params": {"uri": "drawcraft://commands"}
            }))
            .unwrap();
        assert_eq!(panic_str_res["error"]["code"], INTERNAL_ERROR);
        assert!(panic_str_res["error"]["message"]
            .as_str()
            .unwrap()
            .contains("backend boom string"));
    }
}
