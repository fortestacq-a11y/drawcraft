<p align="center">
  <img src="crates/drawcraft-app/assets/app_icon_128.png" alt="DrawCraft Logo" width="112" height="112" />
</p>

<h1 align="center">DrawCraft</h1>

<p align="center">
  Pure-Rust hand-drawn whiteboard and diagramming desktop application rendered with <code>tiny-skia</code> and procedural sketchy geometry.
</p>

## Features

- Native `.drawcraft` and `.drawcraftlib` formats with full backwards compatibility for `.excalidraw`, `.excalidrawlib`, and embedded PNG/SVG metadata
- Hand-drawn sketchy geometry, arrows with elbow routing and labels, frames, eraser, laser pointer, and library drawer
- Color picker popover with custom colors, palette grid, shades, hex entry, and canvas eyedropper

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

## Acknowledgements

DrawCraft is a Rust rewrite based on [Excalidraw](https://github.com/excalidraw/excalidraw), created by the Excalidraw contributors, and is used under the MIT license.

- License: [LICENSE](LICENSE)
- Third-party libraries, fonts, and icon notices: [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES)
