# Changelog

All notable changes to DrawCraft will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
