<p align="center">
  <img src="crates/drawcraft-app/assets/app_icon_128.png" alt="DrawCraft Logo" width="112" height="112" />
</p>

<h1 align="center">DrawCraft</h1>

<p align="center">
  Pure-Rust hand-drawn whiteboard and diagramming desktop application rendered with <code>tiny-skia</code> and procedural sketchy geometry.
</p>

DrawCraft is based on Excalidraw and keeps compatibility with `.excalidraw` and
`.excalidrawlib` files alongside DrawCraft's `.drawcraft` and `.drawcraftlib` formats.

## Workspace Crates

- `drawcraft-math` — 2D vector, segment, curve, polygon, and rotation math
- `drawcraft-rough` — procedural hand-drawn stroke, hachure fill, and freehand generator
- `drawcraft-core` — scene model, elements, bindings, snapping, history, libraries, and `.drawcraft` I/O
- `drawcraft-render` — `tiny-skia` cached static renderer, interactive overlays, PNG/SVG export
- `drawcraft-app` — desktop application (`drawcraft` binary)

## Building & Testing

```bash
cargo build --workspace
cargo test --workspace
cargo run -p drawcraft-app --bin drawcraft
```

## License

MIT — see [LICENSE](LICENSE).
