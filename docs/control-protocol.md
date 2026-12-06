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
  - `ui.set` — toggle panels (`properties`, `library`, `palette`, `darkMode`)
  - `ui.pointer`, `ui.key`, `ui.type` — synthetic pointer, keyboard, and text input events
  - `ui.render`, `ui.screenshot` — headless export render or live captured viewport PNG
  - `ui.injectPanic` — end-to-end fault injection (`{"confirm": true}` with `DRAWCRAFT_ALLOW_FAULT_INJECTION=1`) to verify `frame_guard` recovery, atomic `recovery.drawcraft` backup, and crash logging

Add `--automation-read-root <DIR>` and `--automation-write-root <DIR>` to confine file operations when exposing `--control` to external agents.
