# Live Control Protocol (`--control`)

DrawCraft embeds a line-delimited JSON TCP server for automated UI testing, screenshots, and driving a live window:

```bash
drawcraft --control 9487
```

When started, DrawCraft binds `127.0.0.1:9487` (or an OS-assigned port if `0` is passed) and writes an authenticated runtime token file (`0600` permissions) inside DrawCraft's local state directory.

## Supported Methods

- **All `drawcraft-engine` commands**: `element.create`, `element.set`, `element.delete`, `scene.inspect`, `camera.zoom`, `file.save`, etc.
- **UI inspection & input injection**:
  - `ui.inspect` — current layout bounds, active tool, theme, modal states
  - `ui.click`, `ui.drag`, `ui.key` — synthetic pointer and keyboard events
  - `ui.screenshot` — capture the rendered window viewport to PNG

Add `--automation-read-root <DIR>` and `--automation-write-root <DIR>` to confine file operations when exposing `--control` to external agents.
