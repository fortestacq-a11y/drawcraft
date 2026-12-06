# Model Context Protocol (MCP) Server

DrawCraft ships an embedded MCP server speaking JSON-RPC 2.0 over stdio inside `drawcraft-cli`:

```bash
# Headless mode (creates/edits scenes directly via drawcraft-engine)
drawcraft-cli mcp

# Live app bridge (connects to a running `drawcraft --control <PORT>`)
drawcraft-cli mcp --control 127.0.0.1:9487

# Confined file roots for sandboxed agents
drawcraft-cli mcp --automation-read-root ./scenes --automation-write-root ./out
```

## Exposed Tools

- `drawcraft_commands` — list available engine commands & schemas
- `drawcraft_inspect` — inspect scene summary, elements, bindings, and frames
- `drawcraft_exec` — run single or batched commands (with atomic undo grouping)
- `drawcraft_export` — export PNG/SVG or convert `.drawcraft` <-> `.excalidraw`
