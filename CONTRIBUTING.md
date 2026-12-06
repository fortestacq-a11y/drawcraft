# Contributing to DrawCraft

Thank you for contributing to DrawCraft! Every change goes through the same automated gates locally and in CI.

## Prerequisites

- Rust toolchain (`rustup` stable with `clippy` and `rustfmt`)
- On Linux: standard system development libraries for X11/Wayland/OpenGL/Vulkan builds (`libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`, `libxi-dev`, `libxcursor-dev`, `libgl-dev`)

## Local Verification

Run the full quality suite before submitting a pull request:

```bash
cargo xtask ci
```

Useful individual tasks:

```bash
cargo xtask fmt       # Format all workspace crates
cargo xtask clippy    # Strict clippy (-D warnings, no unwraps/panics in prod code)
cargo xtask test      # Run all unit, golden, engine panic-hunt, MCP, CLI, and app tests
cargo xtask layers    # Enforce strict downward crate dependencies
cargo xtask assets    # Check bundled assets have attribution entries
```

## Architecture & Pull Request Guidelines

1. **No panics in production code**: Keep shipped crates free of `.unwrap()`, `.expect()`, `panic!()`, and `unreachable!()`. Return `Result` or `Option` with meaningful errors.
2. **Preserve crate boundaries**: Core scene logic belongs in `drawcraft-core`; commands and pointer state belong in `drawcraft-engine`; rendering belongs in `drawcraft-render`; UI chrome lives in `drawcraft-app`.
3. **Add golden or unit tests**: Geometry, binding, export, and command fixes should include reproducible tests under `crates/*/tests/`.
4. **Crash diagnostics**: If you add a background thread or UI subsystem, make sure recoverable errors surface through `crash::record` / `crash::log_desktop` rather than aborting the user's session.
