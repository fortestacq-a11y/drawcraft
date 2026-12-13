//! `drawcraft-cli`: headless inspection, export, conversion, script runner, and MCP server.

pub mod args;
pub mod files;

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

use args::{Cli, Command, McpArgs, RootArgs};
use clap::Parser;
use drawcraft_engine::all_commands;
use drawcraft_engine::file_access::{confined, Roots};
use drawcraft_mcp::{Attached, Backend, Headless, Server};
use serde_json::{json, Value};

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("{0}")]
    Usage(String),
    #[error("{0}")]
    Failed(String),
}

pub type CliResult<T> = Result<T, CliError>;

pub struct Io<'a> {
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

pub fn run(args: impl Iterator<Item = OsString>, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut io = Io { out, err };
    let argv: Vec<OsString> = std::iter::once(OsString::from("drawcraft-cli"))
        .chain(args)
        .collect();
    let cli = match Cli::try_parse_from(argv) {
        Ok(c) => c,
        Err(e) => {
            use clap::error::ErrorKind;
            let code = match e.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
                    let _ = write!(io.out, "{e}");
                    0
                }
                _ => {
                    let _ = write!(io.err, "{e}");
                    2
                }
            };
            return code;
        }
    };
    match dispatch(cli, &mut io) {
        Ok(code) => code,
        Err(CliError::Usage(msg)) => {
            let _ = writeln!(io.err, "error: {msg}");
            2
        }
        Err(CliError::Failed(msg)) => {
            let _ = writeln!(io.err, "error: {msg}");
            1
        }
    }
}

fn roots_of(r: &RootArgs) -> CliResult<Option<Roots>> {
    if r.automation_read_root.is_empty() && r.automation_write_root.is_empty() {
        return Ok(None);
    }
    Roots::new(&r.automation_read_root, &r.automation_write_root)
        .map(Some)
        .map_err(CliError::Failed)
}

fn with_roots<R>(r: &RootArgs, f: impl FnOnce() -> CliResult<R>) -> CliResult<R> {
    let roots = roots_of(r)?.map(std::sync::Arc::new);
    confined(roots.as_ref(), f)
}

fn check_not_same_file(input: &str, output: &str, in_place: bool) -> CliResult<()> {
    let same = match (std::fs::canonicalize(input), std::fs::canonicalize(output)) {
        (Ok(a), Ok(b)) => a == b,
        _ => input == output,
    };
    if same && !in_place {
        return Err(CliError::Usage(format!(
            "output `{output}` is the same as input `{input}` (pass --in-place to overwrite)"
        )));
    }
    if !same && in_place {
        return Err(CliError::Usage(
            "--in-place requires output to be the same file as input".into(),
        ));
    }
    Ok(())
}

fn dispatch(cli: Cli, io: &mut Io) -> CliResult<i32> {
    match cli.command {
        Command::Info(a) => with_roots(&a.roots, || files::info(&a.file, a.json, io)),
        Command::Diff(a) => with_roots(&a.roots, || files::diff(&a.a, &a.b, a.json, io)),
        Command::Export(a) => {
            check_not_same_file(&a.file, &a.out, false)?;
            let opts = files::ExportOpts {
                format: a.format,
                scale: a.scale,
                dark: a.dark,
                background: !a.no_background,
                embed_scene: a.embed_scene,
                padding: a.padding,
            };
            with_roots(&a.roots, || files::export(&a.file, &a.out, &opts, io))
        }
        Command::Convert(a) => {
            check_not_same_file(&a.input, &a.output, a.in_place)?;
            with_roots(&a.roots, || files::convert(&a.input, &a.output, io))
        }
        Command::Render(a) => {
            check_not_same_file(&a.file, &a.out, false)?;
            with_roots(&a.roots, || {
                files::render(&a.file, &a.out, a.scale, a.dark, io)
            })
        }
        Command::Run(a) => {
            if let (Some(inp), Some(out)) = (a.input.as_deref(), a.out.as_deref()) {
                check_not_same_file(inp, out, a.in_place)?;
            } else if a.in_place {
                return Err(CliError::Usage(
                    "--in-place requires both --in and --out".into(),
                ));
            }
            with_roots(&a.roots, || {
                files::run_script(&a.script, a.input.as_deref(), a.out.as_deref(), io)
            })
        }
        Command::Commands(a) => {
            commands(a.json, a.filter.as_deref(), io);
            Ok(0)
        }
        Command::Mcp(a) => mcp(a, io),
    }
}

fn commands(as_json: bool, filter: Option<&str>, io: &mut Io) {
    let f = filter.map(str::to_lowercase).unwrap_or_default();
    let list: Vec<_> = all_commands()
        .iter()
        .filter(|c| {
            f.is_empty()
                || c.id.to_lowercase().contains(&f)
                || c.label.to_lowercase().contains(&f)
                || c.params.to_lowercase().contains(&f)
        })
        .collect();
    if as_json {
        let v: Vec<Value> = list
            .iter()
            .map(|c| {
                json!({
                    "id": c.id,
                    "label": c.label,
                    "params": c.params,
                    "undoable": c.history,
                })
            })
            .collect();
        let _ = writeln!(
            io.out,
            "{}",
            serde_json::to_string_pretty(&v).unwrap_or_default()
        );
    } else {
        for c in list {
            let undo = if c.history { "*" } else { "" };
            let _ = writeln!(io.out, "{}{undo}  {}\n    {}", c.id, c.label, c.params);
        }
    }
}

pub fn default_control_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("DRAWCRAFT_CONTROL_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(d));
    }
    #[cfg(target_os = "macos")]
    let base =
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base.map(|b| b.join("DrawCraft").join("control"))
}

fn is_loopback_host(host: &str) -> bool {
    let trimmed = host.trim().trim_start_matches('[').trim_end_matches(']');
    trimmed.eq_ignore_ascii_case("localhost")
        || trimmed
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

fn resolve_attach_addr(raw: &str) -> CliResult<(String, Option<u16>)> {
    if let Ok(port) = raw.parse::<u16>() {
        if port == 0 {
            return Err(CliError::Usage("port must be 1..=65535".into()));
        }
        return Ok((format!("127.0.0.1:{port}"), Some(port)));
    }
    if let Some((host, p)) = raw.rsplit_once(':') {
        if !host.is_empty() {
            if let Ok(port) = p.parse::<u16>() {
                if port == 0 {
                    return Err(CliError::Usage("port must be 1..=65535".into()));
                }
                let local_port = is_loopback_host(host).then_some(port);
                return Ok((raw.to_string(), local_port));
            }
        }
    }
    Err(CliError::Usage(format!(
        "invalid --attach target `{raw}` (expected PORT or HOST:PORT)"
    )))
}

fn read_control_token(port: Option<u16>) -> Option<String> {
    if let Ok(tok) = std::env::var("DRAWCRAFT_CONTROL_TOKEN") {
        let t = tok.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    let port = port?;
    let dir = default_control_dir()?;
    std::fs::read_to_string(dir.join(format!("{port}.token")))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn mcp(a: McpArgs, io: &mut Io) -> CliResult<i32> {
    if a.attach.is_some()
        && (!a.roots.automation_read_root.is_empty() || !a.roots.automation_write_root.is_empty())
    {
        return Err(CliError::Usage(
            "--attach cannot be combined with --automation-*-root (start the app itself with those flags)"
                .into(),
        ));
    }

    let (backend, roots): (Box<dyn Backend>, Option<Roots>) = if let Some(target) = &a.attach {
        let (addr, port) = resolve_attach_addr(target)?;
        let no_app = |e: std::io::Error| {
            CliError::Failed(format!(
                "cannot reach DrawCraft app at {addr}: {e} (start it with `drawcraft --control PORT`)"
            ))
        };
        let mut b = Attached::connect(&addr).map_err(no_app)?;
        if let Some(tok) = read_control_token(port) {
            b = b.with_token(tok);
        }
        if let Some(secs) = a.timeout {
            b = b
                .with_timeout(std::time::Duration::from_secs(secs))
                .map_err(no_app)?;
        }
        (Box::new(b), None)
    } else {
        let roots = roots_of(&a.roots)?;
        (Box::new(Headless::new()), roots)
    };

    let _ = writeln!(
        io.err,
        "drawcraft MCP server ({}) on stdio",
        backend.describe()
    );
    if let Some(r) = &roots {
        let _ = writeln!(io.err, "file access confined to {}", r.to_json());
    }
    let mut server = Server::new(backend).with_roots(roots);
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    server
        .serve(stdin.lock(), stdout.lock())
        .map_err(|e| CliError::Failed(format!("stdio: {e}")))?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_attach_addr_only_exposes_token_port_for_loopback_hosts() {
        assert_eq!(
            resolve_attach_addr("9000").unwrap(),
            ("127.0.0.1:9000".to_string(), Some(9000))
        );
        assert_eq!(
            resolve_attach_addr("127.0.0.1:9000").unwrap(),
            ("127.0.0.1:9000".to_string(), Some(9000))
        );
        assert_eq!(
            resolve_attach_addr("localhost:9000").unwrap(),
            ("localhost:9000".to_string(), Some(9000))
        );
        assert_eq!(
            resolve_attach_addr("[::1]:9000").unwrap(),
            ("[::1]:9000".to_string(), Some(9000))
        );
        assert_eq!(
            resolve_attach_addr("192.0.2.10:9000").unwrap(),
            ("192.0.2.10:9000".to_string(), None)
        );
        assert!(resolve_attach_addr("192.0.2.10:0").is_err());
    }
}
