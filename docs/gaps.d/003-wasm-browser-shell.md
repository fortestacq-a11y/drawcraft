# 003 — Browser WebAssembly (`wasm32`) Shell

- **Status:** open
- **Headless:** partial
- **Target crates:** `drawcraft-core`, `drawcraft-render`, `drawcraft-engine`, `drawcraft-app`

## Goal

Compile the canvas engine (`L0–L3`) and an `eframe` web canvas shell to `wasm32-unknown-unknown` (packaged via `trunk`) while isolating desktop-only filesystem, TCP `--control`, and `start_guard` locks behind platform traits.

## Acceptance Criteria

- `cargo check --target wasm32-unknown-unknown -p drawcraft-core -p drawcraft-render -p drawcraft-engine` passes cleanly.
- Browser file open/save bridges `.drawcraft` / `.excalidraw` JSON and PNG/SVG downloads.
