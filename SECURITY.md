# Security Policy

## Supported Versions

Security fixes apply to the `master` branch and the latest tagged release.

## Reporting a Vulnerability

Please do **not** open a public GitHub issue for sensitive security vulnerabilities.

Instead, report vulnerabilities via GitHub's private Security Advisory tab (`Security` -> `Advisories` -> `Report a vulnerability`) or contact the maintainer listed in `Cargo.toml` with:

1. A description of the issue and affected crate (`drawcraft-core`, `drawcraft-engine`, `drawcraft-mcp`, `drawcraft-cli`, or `drawcraft-app`).
2. Minimal reproduction steps or a sample `.drawcraft` / `.excalidraw` file (if applicable).
3. Any crash log produced under DrawCraft's log directory (`crash-<day>.log`).

## Built-in Hardening

- **`unsafe_code = "forbid"`**: The workspace forbids `unsafe` Rust across all crates.
- **Panic isolation**: Engine commands (`run_guarded`) and desktop UI frames (`frame_guard`) run inside `catch_unwind` boundaries to avoid silent process crashes or data loss.
- **Automation filesystem confinement**: Both `drawcraft --control` and `drawcraft-mcp` support `--automation-read-root` and `--automation-write-root` to confine scripted file access (`drawcraft_engine::file_access::Roots`).
- **Authenticated live control**: The `--control` JSON TCP server requires a per-session secret token written to a `0600` runtime token file.
