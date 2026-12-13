# Changelog

All notable changes to DrawCraft will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.1] - 2026-12-13

### Added
- **Quality & CI scaffolding**: Added repository lint/audit/CI policy (`AGENTS.md`, `deny.toml`, `clippy.toml`, `rustfmt.toml`, and `.github/workflows/ci.yml`), expanded regression test coverage across `drawcraft-core`, `drawcraft-engine`, `drawcraft-math`, `drawcraft-render`, `drawcraft-mcp`, and `drawcraft-app`.

### Changed
- **Upgraded `eframe`/`egui` to `0.37.0` (`wgpu 30`)**: Consumes launcher `XDG_ACTIVATION_TOKEN` / `DESKTOP_STARTUP_ID` at window creation (`xdg_activation_v1.activate` on Wayland, startup ID cleanup on X11) and re-enabled `StartupNotify=true` in `packaging/drawcraft.desktop`, eliminating post-open launch spinner linger and lowering idle CPU/RAM overhead.
- **Zero-copy idle canvas caching**: Added `CompositeCacheKey` and `Renderer::composite_revision()` in `drawcraft-render` plus revision-gated GPU texture uploads in `drawcraft-app` to skip redundant `Pixmap` copies and texture uploads when the scene, selection, and interactive overlay are unchanged.
- **Immediate default scene load**: Initialized the sample scene on frame 0 when launching without a file argument.

### Fixed
- **Path confinement & input safety**: Rejected dangling symlinks in `file_access::Roots::resolve`, restricted `image.place` MIME types to raster formats, validated SVG raster `data:` URLs / clip & mask IDs / finite export scales, rejected unexpected extra CLI arguments, and skipped loading local control tokens for non-loopback `--attach` hosts.
- **Numeric bounds & loop guards**: Bounded restored element coordinates/extents in `restore_element`, capped `ellipse` step counts, `hachure_lines`, and `curve_closest_parameter`, normalized angles via `rem_euclid`, rejected empty `freedraw` points, and replaced unchecked segment indexing in `drawcraft-rough`.
- **I/O, clipboard & control server**: Propagated scene/files serialization and parse errors cleanly via `try_serialize_scene`, enforced JSON byte/element limits in `parse_clipboard_json`, hardened `control_server` connection guards/constant-time token comparison/buffer shrinking, cleared `pending_screenshot` on panic in `frame_guard`, and pruned unused workspace dependencies.

## [0.2.0] - 2026-12-08

### Added
- **Light-mode v3 UI design**: Unified panel/popup styling tokens, top toolbar sizing and readability polish, and aligned hamburger menu and Library drawer spacing.
- **Triangle tool & expanded fill styles**: Added the Triangle tool (`2`) and `Backslash`, `Horizontal`, and `Vertical` infill patterns in `drawcraft-rough` and the Properties panel.
- **Multi-point linear editing & handles**: Added multi-point creation/editing for lines and arrows, segment midpoint insertion handles, curved Catmull-Rom spline rendering with clamped tangents, and crisp `>` end arrowheads for Arrow elements while keeping plain Line ends.
- **Right-click canvas context menu**: Added context menu actions for z-order, duplicate, group/ungroup, lock/unlock, **Add to Library**, delete, select all, grid, and object snapping.
- **Navigation & zoom improvements**: Fixed cursor/visible-canvas zoom pivot math, touchpad pinch-to-zoom, and smooth freehand stroke filtering.
- **macOS `.tar.gz` release archive & changelog-driven release notes**: Added universal macOS `.tar.gz` bundle packaging alongside `.dmg` and extracted release notes from `CHANGELOG.md`.

### Changed
- Moved Arrow and Line style controls into the Properties panel and removed the top sub-bar and Library bottom save strip.
- Library panel now sizes dynamically to hug its content rows and scrolls only when reaching 16px from the bottom of the window.

### Fixed
- **Library search & layout**: Fixed search-with-no-matches showing the error screen instead of the "No matching items / Clear search" empty state, and reserved space for the damaged-item error banner so it cannot overflow the 16px bottom margin.
- **Linear & arrow geometry**: Trimmed trailing coincident duplicate points when finishing multi-point arrows via double-click or `Enter` so the `>` arrowhead is never dropped; bumped element version on midpoint-insertion clicks so `ShapeCache` invalidates immediately; respected explicit `endArrowhead: "none"`; restricted `toggle_selected_arrowhead` to arrows.
- **Rendering & memory**: Evicted superseded element versions in `ShapeCache`, bounded grid iteration on extreme zoom, skipped per-frame canvas RGBA clones unless eyedropper is active, avoided per-frame selected `Element` cloning in `panels.rs` and the context menu, and added `Renderer::clear_caches()` on file load.
- **Safety & file I/O**: Bounded total elements in `parse_library`, required `library`/`libraryItems` schema keys, sanitized whitespace library IDs and non-finite/extreme element properties in `restore_element`, enforced image decode limits against decompression bombs, checked file sizes before reading, used fallible serialization before writing files, and made `file_access` reject `..` in non-existent paths consistently on Windows and POSIX.

## [0.1.0] - 2026-12-06

### Added
- Initial pure-Rust DrawCraft release: `drawcraft-math`, `drawcraft-rough`, `drawcraft-core`, `drawcraft-render`, `drawcraft-engine`, `drawcraft-mcp`, `drawcraft-cli`, and `drawcraft-app` desktop GUI.
- `.drawcraft` / `.excalidraw` v1/v2 I/O, PNG/SVG export with embedded scene metadata, MCP server, crash/panic hardening, and cross-platform packaging for Windows, macOS, and Linux.
