# Development Guide

## Running Locally

```bash
# Run the native desktop editor
cargo run -p drawcraft-app

# Run with OpenGL compatibility renderer
DRAWCRAFT_RENDERER=glow cargo run -p drawcraft-app

# Run with verbose log output and custom log directory
RUST_LOG=info DRAWCRAFT_LOG_DIR=./tmp-logs cargo run -p drawcraft-app
```

## Quality Checks (`xtask`)

```bash
cargo xtask ci        # Format check, strict clippy (-D warnings), all tests, layers, assets
cargo xtask stats     # Crate & LOC breakdown
cargo xtask layers    # Verify strict downward crate dependencies
cargo xtask assets    # Verify bundled fonts & icon notices
```

## Packaging Locally (Linux)

```bash
# RPM using existing spec
./packaging/build-rpm.sh

# Full Linux packages (.deb, .rpm, .tar.gz, and optional .AppImage when nfpm/appimagetool are installed)
./packaging/linux/package.sh
```
