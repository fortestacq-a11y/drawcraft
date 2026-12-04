# DrawCraft

DrawCraft is a pure-Rust hand-drawn whiteboard and diagramming desktop application
rendered with `tiny-skia` and procedural sketchy geometry.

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
