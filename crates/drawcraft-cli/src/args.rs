//! Clap CLI argument definitions for `drawcraft-cli`.

use clap::{Args, Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "drawcraft-cli",
    bin_name = "drawcraft-cli",
    version,
    propagate_version = true,
    arg_required_else_help = true,
    after_help = "Exit status:\n  0  success\n  1  command failed\n  2  usage error"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    Info(InfoArgs),
    Diff(DiffArgs),
    Export(ExportArgs),
    Convert(ConvertArgs),
    Render(RenderArgs),
    Run(RunArgs),
    Commands(CommandsArgs),
    Mcp(McpArgs),
}

#[derive(Args)]
pub struct RootArgs {
    /// Confine file access: folder that may be read (repeatable; must exist)
    #[arg(long, value_name = "DIR")]
    pub automation_read_root: Vec<String>,
    /// Confine file access: folder that may be read and written (repeatable; must exist)
    #[arg(long, value_name = "DIR")]
    pub automation_write_root: Vec<String>,
}

/// Print scene summary (element counts by type, bounds, embedded files)
#[derive(Args)]
pub struct InfoArgs {
    #[arg(value_name = "FILE")]
    pub file: String,
    #[arg(long)]
    pub json: bool,
    #[command(flatten)]
    pub roots: RootArgs,
}

/// Compare two DrawCraft/Excalidraw files by element counts
#[derive(Args)]
pub struct DiffArgs {
    #[arg(value_name = "A")]
    pub a: String,
    #[arg(value_name = "B")]
    pub b: String,
    #[arg(long)]
    pub json: bool,
    #[command(flatten)]
    pub roots: RootArgs,
}

/// Export a scene to PNG, SVG, .drawcraft, or .excalidraw
#[derive(Args)]
pub struct ExportArgs {
    #[arg(value_name = "FILE")]
    pub file: String,
    #[arg(short = 'o', long = "out", value_name = "OUT")]
    pub out: String,
    #[arg(long, value_name = "png|svg|drawcraft|excalidraw", value_parser = format_parser)]
    pub format: Option<String>,
    #[arg(long, value_name = "N", value_parser = scale_parser, default_value = "1", allow_negative_numbers = true)]
    pub scale: f64,
    #[arg(long)]
    pub dark: bool,
    #[arg(long)]
    pub no_background: bool,
    #[arg(long)]
    pub embed_scene: bool,
    #[arg(long, value_name = "PX", default_value = "10")]
    pub padding: f64,
    #[command(flatten)]
    pub roots: RootArgs,
}

/// Convert between .drawcraft, .excalidraw, .png (embedded), and .svg
#[derive(Args)]
pub struct ConvertArgs {
    #[arg(value_name = "IN")]
    pub input: String,
    #[arg(value_name = "OUT")]
    pub output: String,
    #[arg(long)]
    pub in_place: bool,
    #[command(flatten)]
    pub roots: RootArgs,
}

/// Render a scene to PNG
#[derive(Args)]
pub struct RenderArgs {
    #[arg(value_name = "FILE")]
    pub file: String,
    #[arg(short = 'o', long = "out", value_name = "OUT")]
    pub out: String,
    #[arg(long, value_name = "N", value_parser = scale_parser, default_value = "1", allow_negative_numbers = true)]
    pub scale: f64,
    #[arg(long)]
    pub dark: bool,
    #[command(flatten)]
    pub roots: RootArgs,
}

/// Run a command script (JSON array, {"commands":[...]}, or JSONL) headlessly
#[derive(Args)]
pub struct RunArgs {
    #[arg(value_name = "SCRIPT")]
    pub script: String,
    #[arg(long = "in", value_name = "FILE")]
    pub input: Option<String>,
    #[arg(long = "out", value_name = "FILE")]
    pub out: Option<String>,
    #[arg(long)]
    pub in_place: bool,
    #[command(flatten)]
    pub roots: RootArgs,
}

/// List all registered engine commands
#[derive(Args)]
pub struct CommandsArgs {
    #[arg(long)]
    pub json: bool,
    #[arg(long, value_name = "TEXT")]
    pub filter: Option<String>,
}

/// Serve the Model Context Protocol (MCP) over stdio
#[derive(Args)]
pub struct McpArgs {
    /// Connect to a running DrawCraft desktop window (`drawcraft --control PORT`)
    #[arg(long, value_name = "PORT|HOST:PORT", conflicts_with = "headless")]
    pub attach: Option<String>,
    /// Run in headless mode (default when --attach is not passed)
    #[arg(long)]
    pub headless: bool,
    /// Per-request timeout in seconds when attached (1..=600)
    #[arg(long, value_name = "SECONDS", value_parser = timeout_parser)]
    pub timeout: Option<u64>,
    #[command(flatten)]
    pub roots: RootArgs,
}

fn format_parser(s: &str) -> Result<String, String> {
    let f = s.to_ascii_lowercase();
    if matches!(f.as_str(), "png" | "svg" | "drawcraft" | "excalidraw") {
        Ok(f)
    } else {
        Err(format!(
            "unsupported format `{s}` (png|svg|drawcraft|excalidraw)"
        ))
    }
}

fn scale_parser(s: &str) -> Result<f64, String> {
    let trimmed = s.strip_suffix('x').unwrap_or(s);
    let n: f64 = trimmed
        .parse()
        .map_err(|_| format!("invalid scale `{s}`"))?;
    if !n.is_finite() || n <= 0.0 || n > 16.0 {
        return Err("scale must be in (0, 16]".into());
    }
    Ok(n)
}

fn timeout_parser(s: &str) -> Result<u64, String> {
    let n: u64 = s.parse().map_err(|_| format!("invalid timeout `{s}`"))?;
    if !(1..=600).contains(&n) {
        return Err("timeout must be 1..=600 seconds".into());
    }
    Ok(n)
}
