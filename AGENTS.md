# AGENTS.md — DrawCraft

This repository contains **DrawCraft**, a pure-Rust, open-source whiteboard and hand-drawn diagramming studio compatible with `.drawcraft` and `.excalidraw` files.

## Workspace Architecture (strict downward dependencies)

All dependencies flow strictly downward. Never add upward edges or UI toolkit dependencies (`eframe`, `egui`, `rfd`, `wgpu`, `glow`, `winit`) below `drawcraft-app`:

1. `drawcraft-math` — geometry, matrices, Bezier/ellipse curves, intersections
2. `drawcraft-rough` — procedural hand-drawn stroke/hachure generator (Rough.js + perfect-freehand port)
3. `drawcraft-core` — scene model, `.drawcraft`/`.excalidraw` I/O, embedded fonts, bindings, elbow routing, frames, text layout
4. `drawcraft-render` — `tiny-skia` rasterizer, offscreen/viewport compositor, PNG/SVG export with scene metadata
5. `drawcraft-engine` — headless command registry (`Session`), undo/redo history, interactive pointer controller, automation confinement (`Roots`), panic guard (`run_guarded`)
6. `drawcraft-mcp` — JSON-RPC 2.0 MCP stdio server driving headless sessions or a live `--control` app
7. `drawcraft-cli` — headless `drawcraft-cli` (`inspect`, `export`, `convert`, `diff`, `render`, `run`, `mcp`)
8. `drawcraft-app` — native desktop GUI (`eframe` / `wgpu` with `glow` OpenGL fallback), custom titlebar, command palette, crash logging, frame guard, `--control` TCP server

Run `cargo xtask layers` to verify dependency direction.

## Non-Negotiable Coding Rules

1. **Zero panics in shipped code**:
   - Workspace lints forbid `unsafe_code` and deny `unwrap_used`, `expect_used`, `panic`, `unreachable`, `todo`, `unimplemented`, and `wildcard_imports`.
   - Use `Result` / `Option` and graceful recovery in production code (`clippy.toml` permits `unwrap`/`expect`/`panic` inside unit tests).
   - Engine commands execute inside `drawcraft_engine::run_guarded` (`catch_unwind`).
   - Desktop UI frames execute inside `drawcraft_app::frame_guard::run_guarded_frame` (`catch_unwind` + `recovery.drawcraft` emergency autosave).
2. **Every user-facing operation belongs in `drawcraft-engine`**:
   - Put document mutations in commands under `drawcraft-engine` so the desktop GUI, headless CLI (`drawcraft-cli`), JSON control server (`--control`), and MCP server stay 100% in sync.
3. **Crash diagnostics must stay intact**:
   - Never strip `crash::install`, `start_guard`, or `frame_guard` from desktop startup. Logs go to `$DRAWCRAFT_LOG_DIR`, `$XDG_STATE_HOME/DrawCraft/logs` (Linux), `~/Library/Application Support/DrawCraft/logs` (macOS), or `%LOCALAPPDATA%\DrawCraft\logs` (Windows).
4. **Asset & license hygiene**:
   - Every bundled font, icon, or doc screenshot must be documented in `THIRD_PARTY_NOTICES` and `ATTRIBUTION.md`. Run `cargo xtask assets` before committing assets.
5. **Visual verification loop for UI changes**:
   - For desktop UI or canvas changes, verify visually via `drawcraft --control <port>` (`ui.inspect`, `ui.screenshot`) or `drawcraft-cli export` and inspect the rendered PNG output.
6. **Parallel worktree isolation & backlog hygiene**:
   - Isolate parallel builds using `CARGO_TARGET_DIR=target/agent-<name>` per worktree to avoid Cargo target lock contention.
   - Track new missing features as individual numbered files under `docs/gaps.d/<NNN>-<slug>.md` alongside `docs/parity-checklist.md` (verified by `cargo xtask parity`) to prevent single-file merge conflicts.

## Quality Gate

Always pass before committing or opening a PR:

```bash
cargo xtask ci
```

This runs `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo xtask layers`, `cargo xtask assets`, and `cargo xtask parity`.
