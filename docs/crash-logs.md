# Crash Diagnostics & Recovery Logs

DrawCraft is hardened to avoid silent crashes and to leave clear, human-readable diagnostics on disk whenever an error, panic, or GPU initialization failure occurs.

## Where Logs Are Written

Logs are written automatically before the desktop window opens.

| OS | Log & Recovery Directory |
| :--- | :--- |
| **Linux** | `$XDG_STATE_HOME/DrawCraft/logs` (defaults to `~/.local/state/DrawCraft/logs`) |
| **macOS** | `~/Library/Application Support/DrawCraft/logs` |
| **Windows** | `%LOCALAPPDATA%\DrawCraft\logs` |
| **Custom override** | Set `DRAWCRAFT_LOG_DIR=/path/to/dir` before launching |

Files created in that directory:

- **`desktop.log`** — Append-only lifecycle log (`INFO`, `WARN`, `ERROR`, `PANIC`, `FRAME_PANIC`), capped/rotated automatically at 2 MiB.
- **`crash-<day>.log`** — Written whenever a Rust panic occurs on any thread or when renderer fallback triggers. Includes DrawCraft version, OS/arch, source file/line, thread name, and a full Rust backtrace.
- **`recovery.drawcraft`** — Written atomically whenever an unexpected UI frame panic is caught so unsaved canvas edits are preserved.
- **`starting`** — Temporary flock sentinel held only during initial GPU/window creation and removed immediately once the first UI frame presents cleanly.

## Renderer Fallback (WebGPU -> OpenGL)

If your GPU driver fails or crashes during native `wgpu` window startup:

1. If `eframe::run_native` returns an error on `Wgpu`, DrawCraft records the error in `crash-<day>.log` and immediately retries with `eframe::Renderer::Glow` (OpenGL).
2. If a graphics driver kills the process outright before Rust can catch an error, the `starting` lockfile remains unlocked on disk; the very next launch sees it, logs a warning, starts directly in `Glow` OpenGL mode, and shows an in-app banner.
3. You can also force either backend manually:
   ```bash
   DRAWCRAFT_RENDERER=glow drawcraft
   DRAWCRAFT_RENDERER=wgpu drawcraft
   ```
