//! MCP tool schemas and execution on top of `Backend`.

use base64::Engine as _;
use drawcraft_engine::inspect::ELEMENT_KEYS;
use drawcraft_engine::params::{boolean, f64_of, id_of};
use serde_json::{json, Map, Value};

use crate::backend::{decode_data, Backend};

#[derive(Clone, Debug, PartialEq)]
pub struct ToolResult {
    pub content: Vec<Value>,
    pub is_error: bool,
}

impl ToolResult {
    pub fn text(t: impl Into<String>) -> Self {
        Self {
            content: vec![json!({"type": "text", "text": t.into()})],
            is_error: false,
        }
    }
    pub fn json(v: &Value) -> Self {
        Self::text(serde_json::to_string(v).unwrap_or_default())
    }
    pub fn error(t: impl Into<String>) -> Self {
        Self {
            content: vec![json!({"type": "text", "text": t.into()})],
            is_error: true,
        }
    }
    pub fn image(bytes: &[u8], mime: &str, info: &Value) -> Self {
        Self {
            content: vec![
                json!({
                    "type": "image",
                    "data": base64::engine::general_purpose::STANDARD.encode(bytes),
                    "mimeType": mime,
                }),
                json!({"type": "text", "text": info.to_string()}),
            ],
            is_error: false,
        }
    }
    pub fn to_value(&self) -> Value {
        json!({"content": self.content, "isError": self.is_error})
    }
    pub fn first_text(&self) -> &str {
        self.content
            .iter()
            .find_map(|c| c.get("text").and_then(Value::as_str))
            .unwrap_or("")
    }
}

fn num_schema(desc: &str) -> Value {
    json!({"type": "number", "description": desc})
}
fn int_schema(desc: &str) -> Value {
    json!({"type": "integer", "minimum": 0, "description": desc})
}
fn string_schema(desc: &str) -> Value {
    json!({"type": "string", "description": desc})
}
fn bool_schema(desc: &str) -> Value {
    json!({"type": "boolean", "description": desc})
}
fn ids_schema(desc: &str) -> Value {
    json!({"type": "array", "description": desc, "items": {"type": "string"}})
}
fn fields_schema() -> Value {
    json!({
        "type": "array",
        "items": {"type": "string", "enum": ELEMENT_KEYS},
        "description": "Exact top-level element keys to include (e.g. id, type, x, y, width, height, text, strokeColor, backgroundColor). Omit for all; [] keeps only id.",
    })
}
fn outline_schema() -> Value {
    bool_schema("Compact summary: id, type, x, y, width, height, name, truncated text, frameId, containerId, groupIds. Cannot combine true with fields.")
}
fn obj(props: Value, required: &[&str]) -> Value {
    let mut o = json!({"type": "object", "properties": props});
    if !required.is_empty() {
        o["required"] = json!(required);
    }
    o
}
fn tool(name: &str, title: &str, desc: &str, schema: Value, read_only: bool) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": desc,
        "inputSchema": schema,
        "annotations": {
            "title": title,
            "readOnlyHint": read_only,
            "destructiveHint": false,
            "openWorldHint": false,
        },
    })
}

pub const TOOL_NAMES: &[&str] = &[
    "list_commands",
    "run_command",
    "batch",
    "create_element",
    "set_properties",
    "connect_elements",
    "inspect_scene",
    "get_element",
    "select",
    "export",
    "screenshot",
    "open_file",
    "save_file",
    "undo",
    "redo",
    "pointer",
    "key",
    "type_text",
    "inspect_ui",
    "agent_folders",
];

pub fn tool_definitions() -> Vec<Value> {
    let empty = || obj(json!({}), &[]);
    vec![
        tool(
            "list_commands",
            "List commands",
            "List DrawCraft commands: id, label, undoable flag (*), and parameter docs. Use `filter` to narrow (e.g. \"element\", \"align\", \"view\", \"file\").",
            obj(
                json!({
                    "filter": string_schema("Case-insensitive substring matched against id, label, and params"),
                    "brief": bool_schema("One line per command without parameter docs"),
                }),
                &[],
            ),
            true,
        ),
        tool(
            "run_command",
            "Run command",
            "Execute one DrawCraft command by id with JSON params. Mutating commands are one undo step each; failing commands roll back.",
            obj(
                json!({
                    "command": string_schema("Command id (e.g. element.create, align.left, view.darkMode)"),
                    "params": {"type": "object", "description": "Command parameters (see list_commands)"},
                }),
                &["command"],
            ),
            false,
        ),
        tool(
            "batch",
            "Run commands as one undo step",
            "Run multiple commands in order as ONE undo step (`command.batch`). Supports `\"as\": \"name\"` and `{\"$ref\": \"name\", \"field\"?: \"...\"}` or `{\"$step\": n}` in later steps. Default `onError: \"abort\"` rolls back the entire batch on error.",
            obj(
                json!({
                    "commands": {
                        "type": "array",
                        "minItems": 1,
                        "items": obj(
                            json!({
                                "command": string_schema("Command id"),
                                "params": {"type": "object"},
                                "as": string_schema("Optional step name for $ref in later steps"),
                            }),
                            &["command"],
                        ),
                    },
                    "onError": {"type": "string", "enum": ["abort", "continue"]},
                }),
                &["commands"],
            ),
            false,
        ),
        tool(
            "create_element",
            "Create element",
            "Create a DrawCraft element (`element.create`) and return its id and inspected properties.",
            obj(
                json!({
                    "type": {
                        "type": "string",
                        "enum": ["rectangle", "triangle", "diamond", "ellipse", "arrow", "line", "freedraw", "text", "frame", "stickynote"],
                    },
                    "x": num_schema("Left scene coordinate (default 0)"),
                    "y": num_schema("Top scene coordinate (default 0)"),
                    "width": num_schema("Width (default 160 for shapes, auto for text)"),
                    "height": num_schema("Height (default 100 for shapes, auto for text)"),
                    "text": string_schema("Text content for type `text`"),
                    "points": {"type": "array", "items": {"type": "array", "items": {"type": "number"}}},
                    "frameId": string_schema("Optional frame id to place the element inside"),
                    "containerId": string_schema("For text: parent shape or arrow id to bind label to"),
                    "name": string_schema("Optional frame name"),
                    "select": bool_schema("Select the new element (default true)"),
                    "props": {"type": "object", "description": "Any set_properties keys applied at creation"},
                    "fields": fields_schema(),
                    "outline": outline_schema(),
                }),
                &["type"],
            ),
            false,
        ),
        tool(
            "set_properties",
            "Set properties",
            "Update properties on one or more elements as one undo step (`element.set`).",
            obj(
                json!({
                    "ids": ids_schema("Element ids (default: current selection)"),
                    "props": {"type": "object", "description": "Property values (x, y, width, height, angle, strokeColor, backgroundColor, fillStyle, strokeWidth, strokeStyle, roughness, opacity, roundness, locked, text, fontSize, fontFamily, textAlign, verticalAlign, name, frameId, startArrowhead, endArrowhead, elbowed, points, link, customData)"},
                    "fields": fields_schema(),
                    "outline": outline_schema(),
                }),
                &["props"],
            ),
            false,
        ),
        tool(
            "connect_elements",
            "Connect two elements with arrow",
            "Create a bound arrow between `from` and `to` elements (`arrow.connect`), optionally with a centered bound label and elbow routing.",
            obj(
                json!({
                    "from": string_schema("Source element id"),
                    "to": string_schema("Target element id"),
                    "label": string_schema("Optional text label bound to the arrow"),
                    "elbowed": bool_schema("Use orthogonal elbow routing"),
                    "startArrowhead": string_schema("Optional start arrowhead (arrow|bar|dot|triangle|none)"),
                    "endArrowhead": string_schema("End arrowhead (default arrow)"),
                    "strokeColor": string_schema("Stroke hex color"),
                    "strokeWidth": num_schema("Stroke width"),
                    "strokeStyle": {"type": "string", "enum": ["solid", "dashed", "dotted"]},
                    "select": bool_schema("Select the arrow (default true)"),
                }),
                &["from", "to"],
            ),
            false,
        ),
        tool(
            "inspect_scene",
            "Inspect scene",
            "Return the active DrawCraft scene as JSON: elements, selection, camera, dark mode, background, bounds, and undo/redo counts. Supports `offset`/`limit` and `maxBytes` windowing for large scenes.",
            obj(
                json!({
                    "offset": int_schema("First element index to include (default 0)"),
                    "limit": int_schema("Maximum elements to include"),
                    "maxBytes": int_schema("Maximum response size in bytes (default 8 MiB)"),
                    "fields": fields_schema(),
                    "outline": outline_schema(),
                }),
                &[],
            ),
            true,
        ),
        tool(
            "get_element",
            "Get element",
            "Return one element's JSON by id.",
            obj(
                json!({
                    "id": string_schema("Element id"),
                    "fields": fields_schema(),
                    "outline": outline_schema(),
                }),
                &["id"],
            ),
            true,
        ),
        tool(
            "select",
            "Select elements",
            "Set the selection to `ids` (empty array deselects all).",
            obj(json!({"ids": ids_schema("Element ids to select")}), &["ids"]),
            false,
        ),
        tool(
            "export",
            "Export scene",
            "Export the scene as png, svg, drawcraft, or excalidraw. With `path`, writes to disk; without `path`, returns PNG inline or SVG/JSON text.",
            obj(
                json!({
                    "path": string_schema("Output file path (format inferred from extension if omitted)"),
                    "format": {"type": "string", "enum": ["png", "svg", "drawcraft", "excalidraw"]},
                    "scale": num_schema("Raster/SVG scale (default 1)"),
                    "background": bool_schema("Include canvas background (default true)"),
                    "darkMode": bool_schema("Export with dark mode filter"),
                    "embedScene": bool_schema("Embed scene metadata in PNG/SVG"),
                    "padding": num_schema("Padding around bounds in px (default 10)"),
                }),
                &[],
            ),
            false,
        ),
        tool(
            "screenshot",
            "Screenshot",
            "Render a PNG of the scene (or capture the live window when attached with `window: true`).",
            obj(
                json!({
                    "maxSize": num_schema("Cap longest side in px (default 1600)"),
                    "scale": num_schema("Render scale (default 1)"),
                    "background": bool_schema("Include canvas background (default true)"),
                    "darkMode": bool_schema("Override dark mode"),
                    "window": bool_schema("When attached to the GUI app, capture the full window"),
                }),
                &[],
            ),
            true,
        ),
        tool(
            "open_file",
            "Open file",
            "Open a .drawcraft, .excalidraw, .png (with embedded scene), or .svg file.",
            obj(json!({"path": string_schema("File path to open")}), &["path"]),
            false,
        ),
        tool(
            "save_file",
            "Save file",
            "Save the active scene to disk (to `path` or the current file path).",
            obj(json!({"path": string_schema("Destination file path")}), &[]),
            false,
        ),
        tool("undo", "Undo", "Undo the last edit.", empty(), false),
        tool("redo", "Redo", "Redo the last undone edit.", empty(), false),
        tool(
            "pointer",
            "Pointer gesture",
            "Send a pointer event or drag in scene coordinates (`down|move|up|click|double|hover|drag`).",
            obj(
                json!({
                    "kind": {"type": "string", "enum": ["down", "move", "up", "click", "double", "hover", "drag"]},
                    "x": num_schema("Scene x"),
                    "y": num_schema("Scene y"),
                    "to": {"type": "array", "items": {"type": "number"}, "description": "Drag target [x, y]"},
                    "steps": int_schema("Intermediate drag steps (default 8)"),
                    "tool": string_schema("Optional tool to select first"),
                    "shift": bool_schema("Shift modifier"),
                    "alt": bool_schema("Alt modifier"),
                    "cmd": bool_schema("Cmd/Ctrl modifier"),
                }),
                &["x", "y"],
            ),
            false,
        ),
        tool(
            "key",
            "Press key",
            "Send a canvas shortcut or key (e.g. Escape, Delete, ArrowLeft, 1..8, Cmd+Z).",
            obj(
                json!({
                    "key": string_schema("Key name"),
                    "shift": bool_schema("Shift modifier"),
                    "alt": bool_schema("Alt modifier"),
                    "cmd": bool_schema("Cmd/Ctrl modifier"),
                }),
                &["key"],
            ),
            false,
        ),
        tool(
            "type_text",
            "Type text",
            "Type text while editing an active text buffer.",
            obj(json!({"text": string_schema("Text to insert")}), &["text"]),
            false,
        ),
        tool(
            "inspect_ui",
            "Inspect UI",
            "Inspect active tool, camera, flags, and backend status.",
            empty(),
            true,
        ),
        tool(
            "agent_folders",
            "Agent folders",
            "Return whether file access is confined and which read/write folders are permitted.",
            empty(),
            true,
        ),
    ]
}

fn args_obj(args: &Value) -> Result<Map<String, Value>, String> {
    match args {
        Value::Null => Ok(Map::new()),
        Value::Object(m) => Ok(m.clone()),
        _ => Err("`arguments` must be an object".into()),
    }
}

fn refuse_unknown_args(schema: &Value, args: &Value, path: &str) -> Result<(), String> {
    if let (Some(props), Some(given)) = (
        schema.get("properties").and_then(Value::as_object),
        args.as_object(),
    ) {
        let unknown: Vec<String> = given
            .keys()
            .filter(|k| !props.contains_key(*k))
            .map(|k| format!("`{path}{k}`"))
            .collect();
        if !unknown.is_empty() {
            let s = if unknown.len() == 1 { "" } else { "s" };
            let takes: Vec<&str> = props.keys().map(String::as_str).collect();
            return Err(format!(
                "unknown argument{s} {} (it takes {})",
                unknown.join(", "),
                if takes.is_empty() {
                    "none".into()
                } else {
                    takes.join(", ")
                }
            ));
        }
        for (k, v) in given {
            if let Some(inner) = props.get(k) {
                refuse_unknown_args(inner, v, &format!("{path}{k}."))?;
            }
        }
    }
    if let (Some(items), Some(list)) = (schema.get("items"), args.as_array()) {
        for (i, v) in list.iter().enumerate() {
            refuse_unknown_args(items, v, &format!("{}[{i}].", path.trim_end_matches('.')))?;
        }
    }
    Ok(())
}

pub fn call_tool(b: &mut dyn Backend, name: &str, args: &Value) -> ToolResult {
    let a = match args_obj(args) {
        Ok(a) => a,
        Err(e) => return ToolResult::error(e),
    };
    static TOOLS: std::sync::LazyLock<Vec<Value>> = std::sync::LazyLock::new(tool_definitions);
    if let Some(schema) = TOOLS
        .iter()
        .find(|t| t.get("name").and_then(Value::as_str) == Some(name))
        .and_then(|t| t.get("inputSchema"))
    {
        if let Err(e) = refuse_unknown_args(schema, &Value::Object(a.clone()), "") {
            return ToolResult::error(e);
        }
    }

    let r = match name {
        "list_commands" => list_commands(b, &a),
        "run_command" => run_command(b, &a),
        "batch" => batch(b, &a),
        "create_element" => create_element(b, &a),
        "set_properties" => set_properties(b, &a),
        "connect_elements" => connect_elements(b, &a),
        "inspect_scene" => inspect_scene(b, &a),
        "get_element" => get_element(b, &a),
        "select" => select(b, &a),
        "export" => export(b, &a),
        "screenshot" => screenshot(b, &a),
        "open_file" => open_file(b, &a),
        "save_file" => save_file(b, &a),
        "undo" => exec(b, "edit.undo", json!({})).map(|v| ToolResult::json(&v)),
        "redo" => exec(b, "edit.redo", json!({})).map(|v| ToolResult::json(&v)),
        "pointer" => pointer(b, &a),
        "key" => key(b, &a),
        "type_text" => type_text(b, &a),
        "inspect_ui" => b
            .call("ui.inspect", json!({}))
            .map(|v| ToolResult::json(&v)),
        "agent_folders" => b.agent_folders().map(|v| ToolResult::json(&v)),
        other => Err(format!("unknown tool `{other}`")),
    };
    r.unwrap_or_else(ToolResult::error)
}

fn exec(b: &mut dyn Backend, command: &str, params: Value) -> Result<Value, String> {
    b.call(
        "engine.execute",
        json!({"command": command, "params": params}),
    )
}

fn s_arg<'a>(a: &'a Map<String, Value>, k: &str) -> Result<Option<&'a str>, String> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(format!("`{k}` must be a string")),
    }
}

fn req_s<'a>(a: &'a Map<String, Value>, k: &str) -> Result<&'a str, String> {
    s_arg(a, k)?.ok_or_else(|| format!("`{k}` is required"))
}

fn n_arg(a: &Map<String, Value>, k: &str) -> Result<Option<f64>, String> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => f64_of(v)
            .map(Some)
            .ok_or_else(|| format!("`{k}` must be a finite number")),
    }
}

fn inspect_opts(a: &Map<String, Value>) -> Result<Value, String> {
    let mut o = Map::new();
    for k in ["fields", "outline"] {
        if let Some(v) = a.get(k) {
            o.insert(k.into(), v.clone());
        }
    }
    let val = Value::Object(o);
    drawcraft_engine::inspect::InspectOptions::parse(&val)?;
    Ok(val)
}

fn list_commands(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    let filter = s_arg(a, "filter")?
        .map(str::to_lowercase)
        .unwrap_or_default();
    let brief = matches!(a.get("brief"), Some(Value::Bool(true)));
    let all = b.call("engine.commands", json!({}))?;
    let list: Vec<Value> = all
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter(|c| {
                    filter.is_empty()
                        || ["id", "label", "params"]
                            .iter()
                            .filter(|k| !brief || **k != "params")
                            .any(|k| {
                                c.get(*k)
                                    .and_then(Value::as_str)
                                    .is_some_and(|s| s.to_lowercase().contains(&filter))
                            })
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    if list.is_empty() {
        return Ok(ToolResult::text(format!("no command matches `{filter}`")));
    }
    let mut out = format!("{} commands (* = undoable):\n", list.len());
    for c in &list {
        let g = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or("");
        out.push_str(g("id"));
        if c.get("undoable").and_then(Value::as_bool) == Some(true) {
            out.push('*');
        }
        out.push_str(" — ");
        out.push_str(g("label"));
        if !brief {
            out.push(' ');
            out.push_str(g("params"));
        }
        out.push('\n');
    }
    Ok(ToolResult::text(out))
}

fn run_command(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    let cmd = req_s(a, "command")?;
    let params = match a.get("params") {
        None | Some(Value::Null) => json!({}),
        Some(v @ Value::Object(_)) => v.clone(),
        Some(_) => return Err("`params` must be an object".into()),
    };
    exec(b, cmd, params).map(|v| ToolResult::json(&v))
}

fn batch(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    let cmds = a
        .get("commands")
        .and_then(Value::as_array)
        .ok_or("`commands` must be an array")?;
    let mut p = json!({ "commands": cmds });
    if let Some(m) = a.get("onError") {
        p["onError"] = m.clone();
    }
    exec(b, "command.batch", p).map(|v| ToolResult::json(&v))
}

fn create_element(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    req_s(a, "type")?;
    let opts = inspect_opts(a)?;
    let mut params = Map::new();
    for k in [
        "type",
        "x",
        "y",
        "width",
        "height",
        "text",
        "points",
        "frameId",
        "containerId",
        "name",
        "select",
        "props",
    ] {
        if let Some(v) = a.get(k).filter(|v| !v.is_null()) {
            params.insert(k.into(), v.clone());
        }
    }
    let res = exec(b, "element.create", Value::Object(params))?;
    let id = res
        .get("id")
        .and_then(Value::as_str)
        .ok_or("element.create returned no id")?
        .to_string();
    let mut get_p = opts;
    get_p["id"] = json!(id);
    let el = b.call("node.get", get_p)?;
    Ok(ToolResult::json(&json!({"id": id, "element": el})))
}

fn set_properties(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    let props = a
        .get("props")
        .filter(|v| v.is_object())
        .ok_or("`props` must be an object")?;
    let opts = inspect_opts(a)?;
    let mut params = json!({"props": props});
    if let Some(ids) = a.get("ids") {
        params["ids"] = ids.clone();
    }
    let res = exec(b, "element.set", params)?;
    let ids = res
        .get("ids")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut elements = Vec::new();
    for v in ids.iter().take(20) {
        if let Some(id) = v.as_str() {
            let mut gp = opts.clone();
            gp["id"] = json!(id);
            if let Ok(el) = b.call("node.get", gp) {
                elements.push(el);
            }
        }
    }
    Ok(ToolResult::json(&json!({"ok": true, "elements": elements})))
}

fn connect_elements(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    req_s(a, "from")?;
    req_s(a, "to")?;
    let mut params = Map::new();
    for k in [
        "from",
        "to",
        "label",
        "elbowed",
        "startArrowhead",
        "endArrowhead",
        "strokeColor",
        "strokeWidth",
        "strokeStyle",
        "select",
    ] {
        if let Some(v) = a.get(k).filter(|v| !v.is_null()) {
            params.insert(k.into(), v.clone());
        }
    }
    let res = exec(b, "arrow.connect", Value::Object(params))?;
    Ok(ToolResult::json(&res))
}

const MAX_RESPONSE: usize = 8 << 20;
const ENVELOPE_RESERVE: usize = 1024;

fn wire_size(v: &Value) -> usize {
    let text = serde_json::to_string(v).unwrap_or_default();
    serde_json::to_string(&text).map_or(text.len(), |s| s.len())
}

fn inspect_scene(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    let opts = inspect_opts(a)?;
    let max_bytes = match n_arg(a, "maxBytes")? {
        Some(v) if v < 1024.0 => return Err("`maxBytes` must be at least 1024".into()),
        Some(v) => v.min(usize::MAX as f64) as usize,
        None => MAX_RESPONSE,
    };
    let budget = max_bytes.saturating_sub(ENVELOPE_RESERVE);
    let offset = n_arg(a, "offset")?.unwrap_or(0.0).max(0.0) as usize;
    let limit = n_arg(a, "limit")?.map(|v| v.max(0.0) as usize);

    let mut doc = b.call("document.inspect", opts)?;
    let all = doc
        .get("elements")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let total = all.len();
    let end = limit.map_or(total, |l| offset.saturating_add(l).min(total));
    let slice: Vec<Value> = all
        .into_iter()
        .skip(offset)
        .take(end.saturating_sub(offset))
        .collect();
    if let Some(obj) = doc.as_object_mut() {
        obj.insert("elements".into(), Value::Array(slice.clone()));
    }
    if wire_size(&doc) <= budget && offset == 0 && end == total {
        return Ok(ToolResult::json(&doc));
    }

    // Bisect slice length to fit inside budget.
    let (mut lo, mut hi) = (0usize, slice.len());
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if let Some(obj) = doc.as_object_mut() {
            obj.insert("elements".into(), Value::Array(slice[..mid].to_vec()));
        }
        if wire_size(&doc) + 512 <= budget {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if let Some(obj) = doc.as_object_mut() {
        obj.insert("elements".into(), Value::Array(slice[..lo].to_vec()));
        let shown = lo;
        let next = if offset + shown.max(1) < total {
            Some(offset + shown.max(1))
        } else {
            None
        };
        if offset > 0 || shown < total {
            obj.insert(
                "truncated".into(),
                json!({
                    "from": offset,
                    "shown": shown,
                    "total": total,
                    "nextOffset": next,
                }),
            );
        }
    }
    Ok(ToolResult::json(&doc))
}

fn get_element(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    let raw = req_s(a, "id")?;
    let id = id_of(&Value::String(raw.to_string())).ok_or("invalid `id`")?;
    let mut p = inspect_opts(a)?;
    p["id"] = json!(id);
    b.call("node.get", p).map(|v| ToolResult::json(&v))
}

fn select(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    let ids = a
        .get("ids")
        .and_then(Value::as_array)
        .ok_or("`ids` (array) is required")?;
    exec(b, "select.set", json!({"ids": ids})).map(|v| ToolResult::json(&v))
}

fn export(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    let mut params = Map::new();
    for k in [
        "path",
        "format",
        "scale",
        "background",
        "darkMode",
        "embedScene",
        "padding",
    ] {
        if let Some(v) = a.get(k).filter(|v| !v.is_null()) {
            params.insert(k.into(), v.clone());
        }
    }
    if s_arg(a, "path")?.is_some() {
        return exec(b, "file.export", Value::Object(params)).map(|v| ToolResult::json(&v));
    }
    let res = exec(b, "file.export", Value::Object(params))?;
    let fmt = res.get("format").and_then(Value::as_str).unwrap_or("png");
    let bytes = decode_data(&res)?;
    match fmt {
        "png" => {
            let (w, h) = crate::png_size(&bytes).unwrap_or((0, 0));
            Ok(ToolResult::image(
                &bytes,
                "image/png",
                &json!({"format": "png", "width": w, "height": h, "bytes": bytes.len()}),
            ))
        }
        "svg" | "drawcraft" | "excalidraw" | "json" => Ok(ToolResult::text(
            String::from_utf8_lossy(&bytes).into_owned(),
        )),
        other => Ok(ToolResult::json(&json!({
            "format": other,
            "bytes": bytes.len(),
            "data": base64::engine::general_purpose::STANDARD.encode(&bytes),
        }))),
    }
}

fn screenshot(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    if boolean(&Value::Object(a.clone()), "window") == Some(true) && b.has_ui() {
        let bytes = b.screenshot_png()?;
        let (w, h) = crate::png_size(&bytes).unwrap_or((0, 0));
        return Ok(ToolResult::image(
            &bytes,
            "image/png",
            &json!({"source": "window", "width": w, "height": h}),
        ));
    }
    let max_size = n_arg(a, "maxSize")?.unwrap_or(1600.0).clamp(64.0, 8192.0);
    let mut scale = n_arg(a, "scale")?.unwrap_or(1.0).clamp(0.1, 16.0);
    let background = boolean(&Value::Object(a.clone()), "background").unwrap_or(true);
    let dark_mode = boolean(&Value::Object(a.clone()), "darkMode");

    let mut bytes = b.render_png(scale, background, dark_mode)?;
    let (mut w, mut h) = crate::png_size(&bytes).unwrap_or((0, 0));
    for _ in 0..3 {
        let side = f64::from(w.max(h));
        if side <= max_size {
            break;
        }
        scale = (scale * (max_size / side)).max(0.1);
        bytes = b.render_png(scale, background, dark_mode)?;
        (w, h) = crate::png_size(&bytes).unwrap_or((0, 0));
    }
    Ok(ToolResult::image(
        &bytes,
        "image/png",
        &json!({"source": "scene", "scale": scale, "width": w, "height": h}),
    ))
}

fn open_file(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    let path = req_s(a, "path")?;
    let opened = exec(b, "file.open", json!({"path": path}))?;
    let scene = b.call("document.inspect", json!({"outline": true}))?;
    Ok(ToolResult::json(&json!({"opened": opened, "scene": scene})))
}

fn save_file(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    let p = match s_arg(a, "path")? {
        Some(path) => json!({"path": path}),
        None => json!({}),
    };
    exec(b, "file.save", p).map(|v| ToolResult::json(&v))
}

fn pointer(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    let x = n_arg(a, "x")?.ok_or("`x` is required")?;
    let y = n_arg(a, "y")?.ok_or("`y` is required")?;
    if let Some(t) = s_arg(a, "tool")? {
        exec(b, "tool.set", json!({"tool": t}))?;
    }
    let mut p = Map::new();
    p.insert("kind".into(), json!(s_arg(a, "kind")?.unwrap_or("click")));
    p.insert("x".into(), json!(x));
    p.insert("y".into(), json!(y));
    for k in ["to", "steps", "shift", "alt", "cmd"] {
        if let Some(v) = a.get(k).filter(|v| !v.is_null()) {
            p.insert(k.into(), v.clone());
        }
    }
    b.call("ui.pointer", Value::Object(p))
        .map(|v| ToolResult::json(&v))
}

fn key(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    let k = req_s(a, "key")?;
    let mut p = Map::new();
    p.insert("key".into(), json!(k));
    for m in ["shift", "alt", "cmd"] {
        if let Some(v) = a.get(m).filter(|v| !v.is_null()) {
            p.insert(m.into(), v.clone());
        }
    }
    b.call("ui.key", Value::Object(p))
        .map(|v| ToolResult::json(&v))
}

fn type_text(b: &mut dyn Backend, a: &Map<String, Value>) -> Result<ToolResult, String> {
    let text = req_s(a, "text")?;
    b.call("ui.type", json!({"text": text}))
        .map(|v| ToolResult::json(&v))
}
