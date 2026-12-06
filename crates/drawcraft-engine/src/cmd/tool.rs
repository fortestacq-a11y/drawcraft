//! Tool commands: `tool.set`, `tool.lock`.

use serde_json::{json, Value};

use crate::cmd::CommandSpec;
use crate::params::{boolean, str_req};
use crate::session::Session;
use crate::spec;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "tool.set",
            "Set active drawing tool",
            "{tool (selection|hand|rectangle|diamond|ellipse|arrow|line|freedraw|text|frame|eraser|laser)}",
            false,
            set_tool
        ),
        spec!(
            "tool.lock",
            "Set or toggle tool lock",
            "{locked? (bool)}",
            false,
            lock_tool
        ),
    ]
}

fn set_tool(session: &mut Session, p: &Value) -> Result<Value, String> {
    let name = str_req(p, "tool.set", "tool")?;
    let tool = Session::parse_tool(name)?;
    session.ctrl.active_tool = tool;
    Ok(json!({ "tool": Session::tool_name(tool) }))
}

fn lock_tool(session: &mut Session, p: &Value) -> Result<Value, String> {
    let locked = boolean(p, "locked").unwrap_or(!session.ctrl.tool_locked);
    session.ctrl.tool_locked = locked;
    Ok(json!({ "locked": locked }))
}
