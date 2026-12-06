//! Workspace automation for DrawCraft (`cargo xtask ...`).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let res = match args.first().map(String::as_str) {
        Some("ci") => cmd_ci(),
        Some("layers") => cmd_layers(),
        Some("assets") => cmd_assets(),
        Some("parity") => cmd_parity(),
        Some("fmt") => run_cargo(&["fmt", "--all"]),
        Some("fmt-check") => run_cargo(&["fmt", "--all", "--", "--check"]),
        Some("clippy") => run_cargo(&[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ]),
        Some("test") => run_cargo(&["test", "--workspace"]),
        Some("stats") => cmd_stats(),
        Some("-h") | Some("--help") | Some("help") | None => {
            print_help();
            Ok(())
        }
        Some(other) => Err(format!(
            "unknown subcommand `{other}` (run `cargo xtask help`)"
        )),
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn print_help() {
    println!("cargo xtask — DrawCraft workspace automation");
    println!("  ci        run fmt-check, clippy -D warnings, test --workspace, layers, assets, and parity");
    println!(
        "  layers    verify downward crate dependencies and absence of UI deps below drawcraft-app"
    );
    println!("  assets    verify bundled fonts and icons are accounted for in attribution files");
    println!("  parity    verify docs/parity-checklist.md and docs/gaps.d/*.md backlog entries");
    println!("  fmt       cargo fmt --all");
    println!("  fmt-check cargo fmt --all -- --check");
    println!("  clippy    cargo clippy --workspace --all-targets -- -D warnings");
    println!("  test      cargo test --workspace");
    println!("  stats     print workspace crate and LOC counts");
}

fn repo_root() -> Result<PathBuf, String> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "cannot locate workspace root".to_string())
}

fn run_cargo(args: &[&str]) -> Result<(), String> {
    let root = repo_root()?;
    let status = Command::new(env!("CARGO"))
        .current_dir(&root)
        .args(args)
        .status()
        .map_err(|e| format!("failed to run cargo {}: {e}", args.join(" ")))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("cargo {} exited with {status}", args.join(" ")))
    }
}

fn cmd_ci() -> Result<(), String> {
    run_cargo(&["fmt", "--all", "--", "--check"])?;
    run_cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ])?;
    run_cargo(&["test", "--workspace"])?;
    cmd_layers()?;
    cmd_assets()?;
    cmd_parity()?;
    println!("xtask ci: all checks passed");
    Ok(())
}

/// Ordered from lowest foundation tier (0) to highest binary shell (5).
const CRATE_LAYERS: &[(&str, u8, &[&str])] = &[
    (
        "drawcraft-math",
        0,
        &[
            "drawcraft-rough",
            "drawcraft-core",
            "drawcraft-render",
            "drawcraft-engine",
            "drawcraft-mcp",
            "drawcraft-cli",
            "drawcraft-app",
        ],
    ),
    (
        "drawcraft-rough",
        0,
        &[
            "drawcraft-math",
            "drawcraft-core",
            "drawcraft-render",
            "drawcraft-engine",
            "drawcraft-mcp",
            "drawcraft-cli",
            "drawcraft-app",
        ],
    ),
    (
        "drawcraft-core",
        1,
        &[
            "drawcraft-render",
            "drawcraft-engine",
            "drawcraft-mcp",
            "drawcraft-cli",
            "drawcraft-app",
        ],
    ),
    (
        "drawcraft-render",
        2,
        &[
            "drawcraft-engine",
            "drawcraft-mcp",
            "drawcraft-cli",
            "drawcraft-app",
        ],
    ),
    (
        "drawcraft-engine",
        3,
        &["drawcraft-mcp", "drawcraft-cli", "drawcraft-app"],
    ),
    ("drawcraft-mcp", 4, &["drawcraft-cli", "drawcraft-app"]),
    ("drawcraft-cli", 5, &["drawcraft-app"]),
    ("drawcraft-app", 5, &[]),
];

const UI_TOOLKIT_DEPS: &[&str] = &["eframe", "egui", "rfd", "wgpu", "glow", "winit"];

fn cmd_layers() -> Result<(), String> {
    let root = repo_root()?;
    let mut violations = Vec::new();

    for &(crate_name, _tier, forbidden_upward) in CRATE_LAYERS {
        let cargo_path = root.join("crates").join(crate_name).join("Cargo.toml");
        let manifest = fs::read_to_string(&cargo_path)
            .map_err(|e| format!("failed to read {}: {e}", cargo_path.display()))?;
        let deps = parse_dependencies_section(&manifest);

        for dep in &deps {
            if forbidden_upward.contains(&dep.as_str()) {
                violations.push(format!(
                    "{crate_name} depends upward/horizontally on forbidden crate `{dep}`"
                ));
            }
            if crate_name != "drawcraft-app" && UI_TOOLKIT_DEPS.contains(&dep.as_str()) {
                violations.push(format!(
                    "{crate_name} depends on UI crate `{dep}` (only drawcraft-app may depend on UI crates)"
                ));
            }
        }
    }

    if violations.is_empty() {
        println!("xtask layers: ok ({} crates verified)", CRATE_LAYERS.len());
        Ok(())
    } else {
        Err(format!(
            "layer violations ({}):\n  - {}",
            violations.len(),
            violations.join("\n  - ")
        ))
    }
}

fn parse_dependencies_section(manifest: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_dependencies = false;
    for raw in manifest.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            in_dependencies = line == "[dependencies]";
            continue;
        }
        if in_dependencies {
            if let Some((key, _)) = line.split_once('=') {
                out.push(key.trim().to_string());
            }
        }
    }
    out
}

fn cmd_assets() -> Result<(), String> {
    let root = repo_root()?;
    let notices = fs::read_to_string(root.join("THIRD_PARTY_NOTICES"))
        .map_err(|e| format!("failed to read THIRD_PARTY_NOTICES: {e}"))?;
    let attribution = fs::read_to_string(root.join("ATTRIBUTION.md")).unwrap_or_default();
    let combined = format!("{notices}\n{attribution}");

    let fonts_dir = root.join("crates/drawcraft-core/assets/fonts");
    let mut checked = 0usize;
    let mut missing = Vec::new();

    if fonts_dir.is_dir() {
        let entries = fs::read_dir(&fonts_dir)
            .map_err(|e| format!("failed to read {}: {e}", fonts_dir.display()))?;
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                if let Some(name) = entry.file_name().to_str() {
                    checked += 1;
                    if !combined.contains(name) {
                        missing.push(format!("font directory `{name}` missing from THIRD_PARTY_NOTICES / ATTRIBUTION.md"));
                    }
                }
            }
        }
    }

    let app_assets_dir = root.join("crates/drawcraft-app/assets");
    if app_assets_dir.is_dir() {
        let entries = fs::read_dir(&app_assets_dir)
            .map_err(|e| format!("failed to read {}: {e}", app_assets_dir.display()))?;
        for entry in entries.flatten() {
            if entry.path().is_file() {
                if let Some(name) = entry.file_name().to_str() {
                    checked += 1;
                    if !combined.contains("app_icon") && !combined.contains(name) {
                        missing.push(format!("app asset `{name}` missing from attribution"));
                    }
                }
            }
        }
    }

    if missing.is_empty() {
        println!("xtask assets: ok ({checked} bundled asset groups/files accounted for)");
        Ok(())
    } else {
        Err(format!(
            "asset attribution gaps ({}):\n  - {}",
            missing.len(),
            missing.join("\n  - ")
        ))
    }
}

fn cmd_parity() -> Result<(), String> {
    let root = repo_root()?;
    let checklist_path = root.join("docs/parity-checklist.md");
    let checklist = fs::read_to_string(&checklist_path)
        .map_err(|e| format!("failed to read {}: {e}", checklist_path.display()))?;

    let mut total = 0usize;
    let mut done = 0usize;
    let mut partial = 0usize;
    let mut gap = 0usize;
    let mut errors = Vec::new();

    for line in checklist.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') || trimmed.starts_with("| Area") || trimmed.starts_with("| :")
        {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('|').map(str::trim).collect();
        // Split around leading/trailing `|` gives ["", area, feature, status, headless, notes, ""]
        if cols.len() < 6 {
            continue;
        }
        total += 1;
        let feature = cols[2];
        let status = cols[3];
        let headless = cols[4];
        match status {
            "done" => done += 1,
            "partial" => partial += 1,
            "gap" => gap += 1,
            other => errors.push(format!(
                "invalid parity status `{other}` for feature `{feature}`"
            )),
        }
        if !matches!(headless, "yes" | "no" | "partial") {
            errors.push(format!(
                "invalid headless value `{headless}` for feature `{feature}`"
            ));
        }
    }

    if total == 0 {
        errors.push("docs/parity-checklist.md contains no tracked feature rows".to_string());
    }

    let gaps_dir = root.join("docs/gaps.d");
    let gap_entries = fs::read_dir(&gaps_dir)
        .map_err(|e| format!("failed to read {}: {e}", gaps_dir.display()))?;
    let mut gap_files = 0usize;
    for entry in gap_entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".md") {
            continue;
        }
        let prefix = name.split('-').next().unwrap_or("");
        if prefix.len() != 3 || !prefix.chars().all(|c| c.is_ascii_digit()) {
            errors.push(format!("gap file `{name}` must follow NNN-slug.md naming"));
        }
        let body = fs::read_to_string(&path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        if !body.lines().next().is_some_and(|l| l.starts_with("# ")) {
            errors.push(format!("gap file `{name}` missing top-level `# ` heading"));
        }
        gap_files += 1;
    }

    if !errors.is_empty() {
        return Err(format!(
            "xtask parity errors ({}):\n  - {}",
            errors.len(),
            errors.join("\n  - ")
        ));
    }

    let pct = (done * 100).checked_div(total).unwrap_or(0);
    println!(
        "xtask parity: ok ({done}/{total} done [{pct}%], {partial} partial, {gap} gaps; {gap_files} specs in docs/gaps.d)"
    );
    Ok(())
}

fn cmd_stats() -> Result<(), String> {
    let root = repo_root()?;
    let crates_dir = root.join("crates");
    let mut total_files = 0usize;
    let mut total_lines = 0usize;

    let mut crate_dirs: Vec<PathBuf> = fs::read_dir(&crates_dir)
        .map_err(|e| format!("failed to read crates/: {e}"))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    crate_dirs.sort();

    for cdir in crate_dirs {
        let name = cdir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown");
        let (files, lines) = count_rs_lines(&cdir.join("src"));
        total_files += files;
        total_lines += lines;
        println!("{name:<18} {files:>3} files  {lines:>6} lines (src/)");
    }
    println!("{:-<42}", "");
    println!(
        "{:<18} {total_files:>3} files  {total_lines:>6} lines",
        "total"
    );
    Ok(())
}

fn count_rs_lines(dir: &Path) -> (usize, usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut files = 0usize;
    let mut lines = 0usize;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let (f, l) = count_rs_lines(&p);
            files += f;
            lines += l;
        } else if p.extension().and_then(|e| e.to_str()) == Some("rs") {
            files += 1;
            if let Ok(content) = fs::read_to_string(&p) {
                lines += content.lines().count();
            }
        }
    }
    (files, lines)
}
