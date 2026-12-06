# DrawCraft Parity Checklist

Tracks clean-room feature coverage against core whiteboarding & Excalidraw workflows (`cargo xtask parity`).

| Area | Feature | Status | Headless | Notes |
| :--- | :--- | :--- | :--- | :--- |
| Math & Rough | Rough.js sketchy outlines & hachure/cross-hatch/zigzag fills | done | yes | `drawcraft-rough` + golden suite |
| Math & Rough | `perfect-freehand` pressure-sensitive ink curves | done | yes | `drawcraft-rough::freehand` |
| Scene & I/O | `.drawcraft` & legacy `.excalidraw` v1/v2 read/write + bounds | done | yes | `drawcraft-core::io` |
| Scene & I/O | `.drawcraftlib` / `.excalidrawlib` v1/v2 shape libraries | done | yes | `drawcraft-core::library` |
| Scene & I/O | Embedded WOFF2 fonts (Excalifont, Virgil, Cascadia, etc.) | done | yes | `drawcraft-core::text` |
| Connectors | Arrow bindings, fixed points, elbow orthogonal routing | done | yes | `drawcraft-core::{binding,elbow}` |
| Containers | Bound text labels inside shapes & arrows | done | yes | `drawcraft-core::text` |
| Canvas Tools | Frames, rounded clipping, eraser, laser pointer trail | done | yes | `drawcraft-core::{frame,eraser,trail}` |
| Canvas Tools | Grid snapping & smart object alignment/gap guides | done | yes | `drawcraft-core::snapping` |
| Rendering | `tiny-skia` software rasterizer + static layer cache | done | yes | `drawcraft-render` |
| Rendering | PNG & SVG export with embedded metadata round-trip | done | yes | `drawcraft-render::export` |
| Rendering | Frame-by-frame PDF & presentation slides export | gap | no | Tracked in `docs/gaps.d/001-frame-slides-and-pdf-export.md` |
| Engine | Named command registry, batching, `Arc`-lightweight undo/redo | done | yes | `drawcraft-engine` |
| Engine | `mermaid` flowchart shorthand to `.drawcraft` importer | gap | no | Tracked in `docs/gaps.d/002-mermaid-flowchart-importer.md` |
| Safety | Panic guards (`run_guarded`, `frame_guard`), `start_guard`, crash logs | done | yes | `crash-<day>.log` + `desktop.log` |
| Automation | `drawcraft-cli`, stdio MCP server, `--control` TCP + `ui.injectPanic` | done | yes | `Roots` confinement supported |
| Platform | Native Linux, Windows, macOS binaries & installers | done | partial | Automated in `.github/workflows/release.yml` |
| Platform | `wasm32` browser target | gap | no | Tracked in `docs/gaps.d/003-wasm-browser-shell.md` |
| Sync | Live E2EE room collaboration over WebSockets | gap | no | Tracked in `docs/gaps.d/004-collaborative-crdt-sync.md` |
