# DrawCraft Roadmap

## Current Release (`v0.1.0`)

- Pure-Rust 8-crate architecture (`math`, `rough`, `core`, `render`, `engine`, `mcp`, `cli`, `app`)
- Full `.drawcraft` and legacy `.excalidraw` scene read/write + PNG/SVG scene metadata embedding
- Procedural Rough.js shapes, hachure/cross-hatch/zigzag fills, and `perfect-freehand` strokes
- Arrows with bindings, fixed points, elbow routing, and bound text labels
- Frames, grouping, snapping grid/guidelines, eraser, laser pointer, image embeds, and shape libraries
- Native desktop shell (`eframe` `wgpu` + automatic `glow` OpenGL fallback), custom chrome, command palette (`Ctrl+/`), crash logging, and recovery autosave
- Headless CLI (`drawcraft-cli`) + embedded MCP JSON-RPC 2.0 server (`drawcraft-mcp`) + `--control` TCP automation

## Next Milestones

### Phase 1: Reliability & Cross-Platform Releases
- Automated CI across Linux, Windows, and macOS (`cargo xtask ci`)
- Pre-built installers & portable archives (`.msi`, `.dmg`, `.deb`, `.rpm`, `.AppImage`, `.tar.gz`, `.zip`) with `SHA256SUMS.txt`
- Persistent crash logs (`crash-<day>.log`, `desktop.log`), pre-window GPU driver sentinel, and emergency scene recovery

### Phase 2: Expanded Editing & Export
- Multi-page / presentation slides mode & frame-by-frame PDF export
- Richer LaTeX / code block / flowchart shorthand (`mermaid` to `.drawcraft` importer via `drawcraft-engine`)
- Color palette presets and reusable style libraries

### Phase 3: Collaboration & Web
- End-to-end encrypted CRDT room sync over WebSockets (`drawcraft-sync`)
- Browser WebAssembly (`wasm32`) target compiled cleanly from `drawcraft-core` / `drawcraft-render` / `drawcraft-app`
