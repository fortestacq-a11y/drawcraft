//! DrawCraft's MCP server: newline-delimited JSON-RPC 2.0 over stdio (no async runtime).

pub mod backend;
pub mod headless;
pub mod prompts;
pub mod resources;
pub mod server;
pub mod tools;

pub use backend::{decode_data, Attached, Backend};
pub use headless::Headless;
pub use prompts::{PromptArg, PromptDef, PROMPTS};
pub use resources::{COMMANDS_URI, COMMAND_TEMPLATE, ELEMENT_TEMPLATE, SCENE_URI};
pub use server::{Server, INSTRUCTIONS, PROTOCOL_VERSION, SUPPORTED_VERSIONS};
pub use tools::{call_tool, tool_definitions, ToolResult, TOOL_NAMES};

/// Width and height of a PNG from its IHDR chunk.
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(..8)? != b"\x89PNG\r\n\x1a\n" || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let h = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    Some((w, h))
}
