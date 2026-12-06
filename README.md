<p align="center">
  <img src="crates/drawcraft-app/assets/app_icon_128.png" width="128" height="128" alt="DrawCraft icon">
</p>

<h1 align="center">DrawCraft</h1>

<p align="center">
  <b>Hand-drawn diagramming; an open-source, clean-room Rust whiteboard studio compatible with Excalidraw.</b><br>
  Procedural Rough.js shapes, arrow bindings, elbow routing, frames, bundled fonts, a headless CLI,<br>
  and an embedded MCP server — in a native app written in safe Rust. Open source, offline, and yours.
</p>

<p align="center">
  <img alt="100% Safe Rust" src="https://img.shields.io/badge/100%25-Safe%20Rust-b7410e?style=flat-square&logo=rust">
  <img alt="Windows · macOS · Linux" src="https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-native-2f7bf5?style=flat-square">
  <img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-3a3a3a?style=flat-square">
  <a href="https://github.com/fortestacq-a11y/drawcraft/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/fortestacq-a11y/drawcraft/actions/workflows/ci.yml/badge.svg?style=flat-square"></a>
  <a href="https://github.com/fortestacq-a11y/drawcraft/releases"><img alt="Releases" src="https://img.shields.io/github/v/release/fortestacq-a11y/drawcraft?include_prereleases&style=flat-square"></a>
</p>

<br>

<p align="center">
  <img src="docs/images/bindings-and-labels.png" alt="Dark-mode DrawCraft diagram showing bound text labels inside hachure-filled shapes, rotated dashed diamonds, cross-hatched ellipses, an async connector, and an orthogonal elbow arrow" width="100%">
  <br>
  <sub>Dark-mode canvas rendered directly via <code>drawcraft-cli export --dark --scale 2</code>: bound container labels, elbow routing, and multi-style connectors.</sub>
</p>

<p align="center">
  <a href="#showcase">Showcase</a> ·
  <a href="#everything-in-the-box">Everything in the box</a> ·
  <a href="#built-for-agents">Agents</a> ·
  <a href="#crash-diagnostics--recovery">Crash Logs</a> ·
  <a href="#under-the-hood">Under the hood</a> ·
  <a href="#get-started">Get started</a> ·
  <a href="#downloads">Downloads</a>
</p>

<br>

<table>
  <tr>
    <td width="25%" valign="top">
      <h3>✏️ Hand-drawn by design</h3>
      Authentic Rough.js sketchy geometry, hachure and cross-hatch fills, <code>perfect-freehand</code> ink curves, elbow arrows, and bundled Excalifont typography.
    </td>
    <td width="25%" valign="top">
      <h3>⚡ Native and crash-safe</h3>
      Pure-Rust desktop shell (<code>wgpu</code> with automatic <code>Glow</code> OpenGL fallback), zero <code>unsafe</code> code, panic-guarded frames, and emergency recovery autosave.
    </td>
    <td width="25%" valign="top">
      <h3>🗂️ Excalidraw compatible</h3>
      Opens and saves both native <code>.drawcraft</code> and legacy <code>.excalidraw</code> files, plus PNG and SVG exports with embedded scene metadata.
    </td>
    <td width="25%" valign="top">
      <h3>🤖 Agent-ready</h3>
      Every edit lives in <code>drawcraft-engine</code>, so the GUI, <code>drawcraft-cli</code>, authenticated <code>--control</code> TCP server, and MCP server stay 100% in sync.
    </td>
  </tr>
</table>

<br>

## Showcase

Every screenshot here is rendered offscreen directly by DrawCraft's pure-Rust `tiny-skia` rasterizer.

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/images/sample-scene.png" alt="Light-mode DrawCraft shapes showing hachure rectangle, cross-hatched rotated ellipse, solid diamond, and dashed outline box" width="100%">
      <br>
      <sub>Rough.js fills (hachure, cross-hatch, solid) and dashed stroke styles in light mode.</sub>
      <h3>Sketch cleanly, edit effortlessly</h3>
      Rectangles, diamonds, rotated ellipses, sharp/curved arrows, freehand strokes, and dashed outlines are generated deterministically from per-element seeds so every redraw stays sharp at any zoom level.
    </td>
    <td width="50%" valign="top">
      <img src="docs/images/hand-drawn-shapes.png" alt="DrawCraft canvas showing Excalifont bound label, Cascadia Code text block, freehand ink stroke, curved arrow binding, and clipped rounded raster image" width="100%">
      <br>
      <sub>Bundled typography (Excalifont &amp; Cascadia Code), pressure-curved freehand strokes, and rounded image crops.</sub>
      <h3>Live bindings, fonts &amp; media</h3>
      Labels bind automatically inside containers or along arrow shafts, reflowing cleanly as shapes move or resize. Bundled WOFF2 fonts ensure identical text metrics across Windows, macOS, and Linux without external font installs.
    </td>
  </tr>
</table>

<br>

## Everything in the box

<table>
  <tr>
    <td width="33%" valign="top">
      <h4>🧰 Drawing tools</h4>
      Select &amp; Marquee · Pan/Hand · Rectangle · Diamond · Ellipse · Arrow (sharp, curved, orthogonal elbow) · Line · Freedraw Ink · Text · Frame · Image · Eraser · Laser Pointer
    </td>
    <td width="33%" valign="top">
      <h4>✍️ Rough.js &amp; Freehand ink</h4>
      Deterministic <code>RoughGenerator</code> ported cleanly to Rust with hachure, cross-hatch, solid, dashed, dotted, zigzag, and <code>perfect-freehand</code> variable-width ribbon strokes.
    </td>
    <td width="33%" valign="top">
      <h4>🔗 Bindings &amp; Containers</h4>
      Fixed-point and edge arrow bindings that track moving/rotated targets, orthogonal elbow pathfinding, bound container text wrapping, and arrow label masks.
    </td>
  </tr>
  <tr>
    <td width="33%" valign="top">
      <h4>📐 Layout, Snap &amp; Frames</h4>
      Smart alignment and equal-gap snap guides, configurable grid snapping, grouping, z-index ordering, multi-element rotation/resizing, and clipped presentation frames.
    </td>
    <td width="33%" valign="top">
      <h4>🗂️ Formats &amp; Libraries</h4>
      Native <code>.drawcraft</code> and <code>.excalidraw</code> (v1/v2 with bounded hostile-input validation), <code>.drawcraftlib</code> / <code>.excalidrawlib</code> shape snippets, plus PNG &amp; SVG export with embedded lossless scenes.
    </td>
    <td width="33%" valign="top">
      <h4>⌨️ Workflow &amp; Command Palette</h4>
      Frameless light &amp; dark studio themes, Excalidraw keyboard shortcuts, property popover, quick palette (<code>Ctrl+/</code>), undo/redo history, and clipboard copy/paste JSON.
    </td>
  </tr>
</table>

<br>

## Built for agents

Every tool, shortcut, and panel action executes a named command from `drawcraft-engine`. The desktop app, CLI, TCP `--control` channel, and MCP server share the exact same command registry and scene state:

```sh
# Inspect, convert, and render headlessly via drawcraft-cli
drawcraft-cli info scene.drawcraft
drawcraft-cli export scene.drawcraft -o diagram.png --scale 2 --dark --embed-scene
drawcraft-cli convert legacy.excalidraw -o diagram.drawcraft

# Run a batch script with atomic undo grouping
drawcraft-cli run script.json --out architecture.drawcraft

# Expose the MCP server over stdio (headless or attached to a live window)
drawcraft-cli mcp
drawcraft --control 9487
drawcraft-cli mcp --control 127.0.0.1:9487
```

Automated agents can confine disk reads and writes to approved folders via `--automation-read-root` and `--automation-write-root`. See [`docs/mcp.md`](docs/mcp.md) and [`docs/control-protocol.md`](docs/control-protocol.md).

---

## Crash Diagnostics & Recovery

DrawCraft enforces strict workspace lints (`unsafe_code = "forbid"`, zero `.unwrap()`, `.expect()`, `panic!()`, or `unreachable!()` in shipped crates) alongside multi-layer runtime protection:

1. **Per-command & per-frame unwind isolation**: Engine commands (`run_guarded`) and desktop UI frames (`frame_guard`) run inside `catch_unwind`. If any widget or gesture faults, transient modals reset, unsaved canvas work is written atomically to `recovery.drawcraft`, and an in-app recovery banner points directly to the log file.
2. **Pre-window GPU startup sentinel & OpenGL fallback**: `start_guard` locks a `starting` sentinel before creating the native window and clears it once frames present cleanly. If a GPU driver crashes or `wgpu` fails to initialize, DrawCraft automatically steps down to `Glow` (OpenGL). Override manually with `DRAWCRAFT_RENDERER=glow`.
3. **Persistent logs (`crash-<day>.log` & `desktop.log`)**: Written automatically before window startup:
   - **Linux**: `$XDG_STATE_HOME/DrawCraft/logs` (default `~/.local/state/DrawCraft/logs`)
   - **macOS**: `~/Library/Application Support/DrawCraft/logs`
   - **Windows**: `%LOCALAPPDATA%\DrawCraft\logs`
   - Set `DRAWCRAFT_LOG_DIR=/custom/path` to redirect logs anywhere. See [`docs/crash-logs.md`](docs/crash-logs.md).

---

## Under the hood

Dependencies flow strictly downward across 8 crates, verified automatically in CI by `cargo xtask layers`:

| Crate | Layer | Responsibility |
| :--- | :---: | :--- |
| `drawcraft-math` | 0 | 2D points/vectors, transforms, Bezier lengths, ellipse/segment math |
| `drawcraft-rough` | 0 | Rough.js procedural geometry, hachure scanlines, `perfect-freehand` outlines |
| `drawcraft-core` | 1 | Scene schema, bounded `.drawcraft`/`.excalidraw` I/O, bindings, elbow router, bundled fonts |
| `drawcraft-render` | 2 | `tiny-skia` software oracle, static cache, PNG/SVG export with scene metadata |
| `drawcraft-engine` | 3 | Command registry, `Session`, undo/redo history, pointer tools, `run_guarded`, `Roots` |
| `drawcraft-mcp` | 4 | JSON-RPC 2.0 MCP stdio server (headless and `--control` live bridge) |
| `drawcraft-cli` | 5 | Standalone headless CLI (`drawcraft-cli`) |
| `drawcraft-app` | 5 | Native `eframe` desktop app (`drawcraft`), crash logger, `start_guard`, `frame_guard` |

- **Clean-room implementation**: Ported from public specs and documented Excalidraw/Rough.js behaviors under MIT.
- **Tested end-to-end**: Golden geometry/rough parity tests, hostile-input parser/renderer fuzzing, `panic_hunt` sweep across every engine command, and `ui.injectPanic` frame recovery tests.

---

## Get started

### Build & verify from source

```sh
git clone https://github.com/fortestacq-a11y/drawcraft
cd drawcraft
cargo xtask ci                    # fmt, strict clippy (-D warnings), all tests, layers, assets, parity
cargo run -p drawcraft-app        # launch the desktop whiteboard
cargo run -p drawcraft-cli -- -h  # inspect CLI commands
```

See [`AGENTS.md`](AGENTS.md), [`CONTRIBUTING.md`](CONTRIBUTING.md), and [`docs/development.md`](docs/development.md) for contributor setup and Linux system dependencies.

---

## Downloads

Pre-built binaries, installers, and `SHA256SUMS.txt` checksums for **Windows**, **macOS**, and **Linux** are attached to [GitHub Releases](https://github.com/fortestacq-a11y/drawcraft/releases). (`<ver>` matches the release tag without `v`, e.g. `0.1.0`.)

### Windows

| Build | Installer | Portable |
| :--- | :--- | :--- |
| x64 (64-bit Intel/AMD) | `drawcraft-<ver>-windows-x64.msi` | `drawcraft-<ver>-windows-x64-portable.zip` |
| arm64 (ARM64 PCs) | `drawcraft-<ver>-windows-arm64.msi` | `drawcraft-<ver>-windows-arm64-portable.zip` |

### macOS

| Build | File | Notes |
| :--- | :--- | :--- |
| App, universal (Apple Silicon + Intel) | `drawcraft-<ver>-macos-universal.dmg` | Contains `DrawCraft.app` + bundled `drawcraft-cli` |
| Command-line tool, universal | `drawcraft-cli-<ver>-macos-universal.zip` | Standalone CLI & MCP server |

### Linux

| Format | x86_64 | aarch64 (ARM64) | Notes |
| :--- | :--- | :--- | :--- |
| AppImage | `drawcraft-<ver>-linux-x86_64.AppImage` | `drawcraft-<ver>-linux-aarch64.AppImage` | Single-file executable (`chmod +x` and run; `--cli` launches CLI) |
| Debian / Ubuntu | `drawcraft-<ver>-linux-x86_64.deb` | `drawcraft-<ver>-linux-aarch64.deb` | `sudo apt install ./drawcraft-<ver>-linux-<arch>.deb` |
| Fedora / RHEL / openSUSE | `drawcraft-<ver>-linux-x86_64.rpm` | `drawcraft-<ver>-linux-aarch64.rpm` | `sudo dnf install ./drawcraft-<ver>-linux-<arch>.rpm` |
| Tarball | `drawcraft-<ver>-linux-x86_64.tar.gz` | `drawcraft-<ver>-linux-aarch64.tar.gz` | Contains `drawcraft` and `drawcraft-cli` |

---

## Documentation

- [Architecture](docs/architecture.md) · [Parity Checklist](docs/parity-checklist.md) · [Feature Gap Specs](docs/gaps.d)
- [Crash Logs & GPU Fallback](docs/crash-logs.md)
- [Development & `xtask` Gates](docs/development.md)
- [MCP Server](docs/mcp.md) · [Live `--control` Protocol](docs/control-protocol.md)
- [Packaging & Releases](docs/releasing.md)
- [Attribution](ATTRIBUTION.md) · [Third-Party Notices](THIRD_PARTY_NOTICES) · [Roadmap](ROADMAP.md) · [Security](SECURITY.md)

## License

Licensed under the [MIT License](LICENSE). Clean-room Rust implementation inspired by [Excalidraw](https://github.com/excalidraw/excalidraw).
