//! MCP prompt templates for DrawCraft workflows.

use serde_json::{json, Value};

pub struct PromptArg {
    pub name: &'static str,
    pub description: &'static str,
    pub required: bool,
}

pub struct PromptDef {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub arguments: &'static [PromptArg],
}

pub const PROMPTS: &[PromptDef] = &[
    PromptDef {
        name: "create_diagram",
        title: "Create DrawCraft diagram",
        description: "Workflow for building a clean hand-drawn diagram with containers, bound labels, connected arrows, and visual verification.",
        arguments: &[PromptArg {
            name: "topic",
            description: "What the diagram should depict",
            required: true,
        }],
    },
    PromptDef {
        name: "clean_up_diagram",
        title: "Clean up diagram layout",
        description: "Inspect the active scene, align/distribute elements, fix overlaps, and verify with screenshot.",
        arguments: &[],
    },
];

pub fn list() -> Value {
    let items: Vec<Value> = PROMPTS
        .iter()
        .map(|p| {
            let args: Vec<Value> = p
                .arguments
                .iter()
                .map(|a| {
                    json!({
                        "name": a.name,
                        "description": a.description,
                        "required": a.required,
                    })
                })
                .collect();
            json!({
                "name": p.name,
                "title": p.title,
                "description": p.description,
                "arguments": args,
            })
        })
        .collect();
    json!({ "prompts": items })
}

pub fn get(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "create_diagram" => {
            let topic = args
                .get("topic")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or("missing required argument `topic`")?;
            let text = format!(
                "Create a DrawCraft diagram for: {topic}\n\n\
                Follow this workflow:\n\
                1. Plan clear spatial groups/frames (leave 40-80px gaps between nodes so arrows and labels stay legible).\n\
                2. Use `batch` with `element.create`, `text.create` (`containerId` set to the shape id), and `arrow.connect` (`from`, `to`, optional `label`, `elbowed`).\n\
                3. Use consistent harmonious colors (e.g. `#1e1e1e` strokes, `#a5d8ff` / `#b2f2bb` / `#ffec99` / `#ffd8a8` fills with `fillStyle: \"hachure\"` or `\"solid\"`).\n\
                4. Group logical sections in `frame.create` frames.\n\
                5. Call `screenshot` to visually inspect the rendered PNG and fix any text clipping, overlaps, or crossed arrows."
            );
            Ok(json!({
                "description": "Create a DrawCraft diagram",
                "messages": [{"role": "user", "content": {"type": "text", "text": text}}],
            }))
        }
        "clean_up_diagram" => {
            let text = "Inspect the active DrawCraft scene with `inspect_scene` and `screenshot`. \
                Identify misaligned shapes, overlapping labels, or uneven spacing, then use `batch` with \
                `align.*`, `distribute.*`, and `set_properties` to tidy the layout. Finish with a `screenshot` check.";
            Ok(json!({
                "description": "Clean up the active DrawCraft diagram",
                "messages": [{"role": "user", "content": {"type": "text", "text": text}}],
            }))
        }
        _ => Err(format!("unknown prompt `{name}`")),
    }
}
