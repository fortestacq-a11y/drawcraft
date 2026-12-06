# DrawCraft Architecture

DrawCraft follows a strict layered architecture inspired by pure-Rust creative suites: all core geometry, scene I/O, rendering, and editing commands compile with zero GUI dependencies.

```
          ┌──────────────────────────────┐
          │        drawcraft-app         │  eframe/egui shell, wgpu + glow fallback,
          │     (native desktop GUI)     │  crash logs, frame_guard, --control server
          └──────────────┬───────────────┘
                         │
          ┌──────────────▼───────────────┐
          │        drawcraft-cli         │  CLI (`inspect`, `export`, `render`, `run`)
          │     (headless entrypoint)    │
          └──────────────┬───────────────┘
                         │
          ┌──────────────▼───────────────┐
          │        drawcraft-mcp         │  JSON-RPC 2.0 MCP stdio server
          └──────────────┬───────────────┘
                         │
          ┌──────────────▼───────────────┐
          │       drawcraft-engine       │  Command registry, Session, undo/redo,
          │    (headless orchestration)  │  pointer interaction, run_guarded, Roots
          └──────────────┬───────────────┘
                         │
          ┌──────────────▼───────────────┐
          │       drawcraft-render       │  tiny-skia rasterizer, viewport cache,
          │      (2D raster / export)    │  PNG & SVG export + embedded scene JSON
          └──────────────┬───────────────┘
                         │
          ┌──────────────▼───────────────┐
          │        drawcraft-core        │  Scene schema, .drawcraft/.excalidraw I/O,
          │       (document model)       │  bindings, elbow routing, fonts, snapping
          └────────┬────────────┬────────┘
                   │            │
     ┌─────────────▼──┐      ┌──▼───────────────┐
     │ drawcraft-math │      │ drawcraft-rough  │
     │  (2D geometry) │      │ (Rough.js strokes│
     └────────────────┘      │  & freehand)     │
                             └──────────────────┘
```

## Key Design Decisions

1. **Headless-first engine**: Every document mutation is implemented as a named command in `drawcraft-engine` (`Session::execute`), so the GUI, CLI batch runner (`drawcraft-cli run`), MCP server, and live `--control` TCP server share identical behavior.
2. **Panic & driver isolation**:
   - Workspace lints forbid `unsafe` code and deny `.unwrap()`, `.expect()`, `panic!()`, and `unreachable!()` in shipped crates.
   - `drawcraft_engine::run_guarded` wraps command execution in `catch_unwind`.
   - `drawcraft_app::frame_guard` wraps every `eframe` UI pass in `catch_unwind` with atomic `recovery.drawcraft` autosave.
   - `drawcraft_app::start_guard` places a lockfile sentinel before opening a GPU window; if native `wgpu` initialization crashes or fails, DrawCraft logs diagnostics and automatically steps down to `Glow` (OpenGL).
3. **Downward dependency enforcement**: Enforced automatically on every build by `cargo xtask layers`.
