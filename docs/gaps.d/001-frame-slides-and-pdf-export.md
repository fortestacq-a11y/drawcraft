# 001 — Frame Slides & Multi-Page PDF Export

- **Status:** open
- **Headless:** planned
- **Target crates:** `drawcraft-core`, `drawcraft-render`, `drawcraft-engine`

## Goal

Export ordered canvas frames (`kind == "frame"`) as multi-page presentation slides and pure-Rust PDF documents (e.g. via `krilla` / vector PDF paths) with matching embedded scene metadata.

## Acceptance Criteria

- Expose `export.pdf` in `drawcraft-engine` and `--format pdf` in `drawcraft-cli`.
- Deterministic page ordering matching frame z-order or spatial grid order.
- Golden test verifying multi-frame PDF page count and non-empty vector streams.
