# 002 — Mermaid Flowchart Shorthand Importer

- **Status:** open
- **Headless:** planned
- **Target crates:** `drawcraft-engine`, `drawcraft-mcp`

## Goal

Convert Mermaid flowchart text definitions (`flowchart TD/LR`, subgraphs, decision diamonds, edge labels) directly into bound `.drawcraft` elements using `drawcraft-engine` commands.

## Acceptance Criteria

- Pure-Rust parser with zero external JS runtime.
- Exposed as `import.mermaid` command in `drawcraft-engine` and tool parameter in `drawcraft-mcp`.
- Reuses `arrow.connect` and container text binding invariants.
