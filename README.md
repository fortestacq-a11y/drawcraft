<p align="center">
  <img src="crates/drawcraft-app/assets/app_icon_128.png" width="128" height="128" alt="DrawCraft icon">
</p>

<h1 align="center">DrawCraft</h1>

<p align="center">
  <b>Hand-drawn diagramming; an open-source, clean-room Rust studio compatible with Excalidraw scenes.</b><br>
  Procedural Rough.js shapes, arrow bindings, elbow routing, frames, bundled fonts, a headless CLI,<br>
  and an embedded MCP server — in one fast native binary. Open source, offline, and yours.
</p>

<p align="center">
  <img alt="100% Safe Rust" src="https://img.shields.io/badge/100%25-Safe%20Rust-b7410e?style=flat-square&logo=rust">
  <img alt="Windows · macOS · Linux" src="https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-native-2f7bf5?style=flat-square">
  <img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-3a3a3a?style=flat-square">
  <a href="https://github.com/fortestacq-a11y/drawcraft/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/fortestacq-a11y/drawcraft/actions/workflows/ci.yml/badge.svg?style=flat-square"></a>
</p>

<p align="center">
  <a href="#features">Features</a> ·
  <a href="#showcase">Showcase</a> ·
  <a href="#built-for-agents">CLI &amp; Agents</a> ·
  <a href="#under-the-hood">Under the hood</a> ·
  <a href="#crash-diagnostics--recovery">Crash Logs</a> ·
  <a href="#get-started">Get started</a> ·
  <a href="#downloads">Downloads</a>
</p>

<br>

<table>
  <tr>
    <td width="25%" valign="top">
      <h3>✏️ Hand-drawn by design</h3>
      Authentic Rough.js sketchy strokes, hachure/cross-hatch fills, <code>perfect-freehand</code> ink curves, elbow arrows, and bundled Excalifont typography.
    </td>
    <td width="25%" valign="top">
      <h3>⚡ Native and crash-hardened</h3>
      Pure-Rust desktop shell (<code>wgpu</code> with automatic <code>Glow</code> OpenGL fallback), zero <code>unsafe</code> code, panic-guarded frames, and recovery autosave.
    </td>
    <td width="25%" valign="top">
      <h3>🗂️ Excalidraw compatible</h3>
      Reads and writes both <code>.drawcraft</code> and legacy <code>.excalidraw</code> files, plus embedded-scene PNG and SVG exports.
    </td>
    <td width="25%" valign="top">
      <h3>🤖 Agent-ready</h3>
      Every edit lives in <code>drawcraft-engine</code>, so the GUI, <code>drawcraft-cli</code>, authenticated <code>--control</code> TCP protocol, and MCP server stay 100% in sync.
    </td>
  </tr>
</table>

<br>

## Showcase

Every image below is rendered directly by DrawCraft's pure-Rust `tiny-skia` rasterizer via `drawcraft-cli export`.

<p align="center">
  <img src="docs/images/bindings-and-labels.png" alt="Dark-mode DrawCraft diagram showing bound text labels, hachure and cross-hatch fills, dashed diamonds, async arrow, and elbow fallback connector" width="100%">
  <br>
  <sub>Dark-mode canvas rendered with <code>drawcraft-cli export --dark --scale 2</code>: bound container labels, elbow routing, and multi-style arrows.</sub>
</p>

<br>

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/images/sample-scene.png" alt="Light-mode DrawCraft hachure rectangle, cross-hatched ellipse, solid diamond, and dashed box" width="100%">
      <br>
      <sub>Rough.js fill styles (hachure, cross-hatch, solid) and dashed stroke styles in light mode.</sub>
    </td>
    <td width="50%" valign="top">
      <img src="docs/images/hand-drawn-shapes.png" alt="Excalifont and Cascadia text, curved arrow bindings, freehand stroke, and clipped rounded raster image" width="100%">
      <br>
      <sub>Bundled fonts (Excalifont + Cascadia Code), smooth freedraw ribbons, curved connectors, and rounded image crops.</sub>
    </td>
  </tr>
</table>

---

## Features

- **Shapes & Tools**: Rectangle, diamond, ellipse, line, arrow (sharp, curved, elbow-routed), freehand ink (`perfect-freehand`), text containers with live reflow, frames, laser pointer, eraser, and image embeds.
- **Snapping & Alignment**: Object gap/edge snap guides, grid snapping, grouping, z-order actions (`Ctrl+[`, `Ctrl+]`), rotation, and multi-select transforms.
- **Desktop Studio**: Frameless native chrome with light & dark themes, command palette (`Ctrl+/`), quick shape properties panel, color popover, shape libraries (`.drawcraftlib` / `.excalidrawlib`), and keyboard shortcuts matching Excalidraw conventions.
- **Headless Export & Round-Trip Metadata**: High-DPI PNG (`--scale`, `--dark`, `--no-background`) and vector SVG export with optional embedded scene JSON (`--embed-scene`) for lossless re-opening.

---

## Built for Agents

All canvas mutations execute through named commands in `drawcraft-engine`, exposed across three automation interfaces:

```bash
# 1. Inspect or convert scenes headlessly
drawcraft-cli info scene.drawcraft
drawcraft-cli export scene.drawcraft -o diagram.png --scale 2 --dark --embed-scene
drawcraft-cli convert legacy.excalidraw -o modern.drawcraft

# 2. Batch-run deterministic commands with atomic undo grouping
drawcraft-cli run commands.json --out diagram.drawcraft

# 3. Start the MCP server over stdio (headless or attached to a live window)
drawcraft-cli mcp
drawcraft --control 9487
drawcraft-cli mcp --control 127.0.0.1:9487
```

See [`docs/mcp.md`](docs/mcp.md) and [`docs/control-protocol.md`](docs/control-protocol.md) for schemas and `--automation-read-root` / `--automation-write-root` filesystem confinement.

---

## Crash Diagnostics & Recovery

DrawCraft enforces strict workspace lints (`unsafe_code = "forbid"`, no `.unwrap()`, `.expect()`, `panic!()`, or `unreachable!()` in shipped crates) and adds three layers of runtime protection:

1. **Per-command & per-frame panic guards**: Engine commands (`run_guarded`) and desktop UI frames (`frame_guard`) catch unexpected unwinds, reset transient UI modals, save an atomic backup to `recovery.drawcraft`, and surface a dismissible recovery banner.
2. **Pre-window GPU startup sentinel & OpenGL fallback**: A `starting` lockfile detects if a graphics driver crashes before the window opens; subsequent launches (or immediate `Wgpu` init errors) automatically fall back to `Glow` (OpenGL). Override manually with `DRAWCRAFT_RENDERER=glow`.
3. **Persistent crash & lifecycle logs**: Written automatically before window creation to:
   - **Linux**: `~/.local/state/DrawCraft/logs/` (`$XDG_STATE_HOME/DrawCraft/logs`)
   - **macOS**: `~/Library/Application Support/DrawCraft/logs/`
   - **Windows**: `%LOCALAPPDATA%\DrawCraft\logs\`
   - Override with `DRAWCRAFT_LOG_DIR=/custom/path`. See [`docs/crash-logs.md`](docs/crash-logs.md) for details.

---

## Under the Hood

Dependencies flow strictly downward across 8 focused crates, enforced automatically by `cargo xtask layers`:

| Crate | Layer | Responsibility |
| :--- | :---: | :--- |
| `drawcraft-math` | 0 | 2D points/vectors, transforms, Bezier lengths, ellipse/segment math |
| `drawcraft-rough` | 0 | Rough.js procedural geometry, hachure scanlines, `perfect-freehand` outlines |
| `drawcraft-core` | 1 | Scene model, `.drawcraft`/`.excalidraw` serialization, bindings, elbow router, bundled fonts |
| `drawcraft-render` | 2 | `tiny-skia` software rasterizer, static layer cache, PNG/SVG exporters |
| `drawcraft-engine` | 3 | Command registry, `Session`, undo/redo history, pointer tools, `run_guarded`, confinement |
| `drawcraft-mcp` | 4 | JSON-RPC 2.0 MCP server (headless and `--control` live bridge) |
| `drawcraft-cli` | 5 | Standalone headless binary (`drawcraft-cli`) |
| `drawcraft-app` | 5 | Native `eframe` GUI (`drawcraft`), crash logger, `start_guard`, `frame_guard` |

---

## Get Started

### Run from source

```bash
# Build & verify everything (fmt, strict clippy, workspace tests, crate layers, asset attribution)
cargo xtask ci

# Launch the desktop studio
cargo run -p drawcraft-app

# Launch the CLI
cargo run -p drawcraft-cli -- --help
```

See [`docs/development.md`](docs/development.md) and [`CONTRIBUTING.md`](CONTRIBUTING.md) for Linux system libraries and architecture rules.

---

## Downloads

Pre-built binaries and installers for **Windows**, **macOS**, and **Linux** are published on [GitHub Releases](https://github.com/fortestacq-a11y/drawcraft/releases) with `SHA256SUMS.txt` verification:

| Platform | Package / Archive | Architectures |
| :--- | :--- | :--- |
| **Windows** | `.msi` Installer & portable `.zip` | `x86_64`, `arm64` |
| **macOS** | Universal `.dmg` (`.app` bundle) & CLI `.zip` | `x86_64` + `arm64` (Universal) |
| **Linux** | `.deb`, `.rpm`, `.AppImage`, portable `.tar.gz` | `x86_64`, `aarch64` |

See [`docs/releasing.md`](docs/releasing.md) for packaging internals.

## Documentation

- [Architecture](docs/architecture.md)
- [Crash Logs & GPU Fallback](docs/crash-logs.md)
- [Development & `xtask` Gates](docs/development.md)
- [MCP Server](docs/mcp.md) · [Live `--control` Protocol](docs/control-protocol.md)
- [Packaging & Releases](docs/releasing.md)
- [Attribution](ATTRIBUTION.md) · [Third-Party Notices](THIRD_PARTY_NOTICES) · [Roadmap](ROADMAP.md) · [Security](SECURITY.md)

## License

Licensed under the [MIT License](LICENSE). Clean-room Rust implementation inspired by [Excalidraw](https://github.com/excalidraw/excalidraw).
