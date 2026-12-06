#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}"

export DRAWCRAFT_ROOT="$ROOT_DIR"
export DRAWCRAFT_ASSETS="$ROOT_DIR/crates/drawcraft-app/assets"
export DRAWCRAFT_BIN="$TARGET_DIR/release/drawcraft"
export DRAWCRAFT_CLI_BIN="$TARGET_DIR/release/drawcraft-cli"

cd "$ROOT_DIR"
cargo build --release --target-dir "$TARGET_DIR" -p drawcraft-app --bin drawcraft -p drawcraft-cli --bin drawcraft-cli --offline

RPM_TOP="$TARGET_DIR/rpmbuild"
rm -rf "$RPM_TOP"
mkdir -p "$RPM_TOP"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS,tmp}

rpmbuild -bb "$ROOT_DIR/packaging/drawcraft.spec" \
  --define "_topdir $RPM_TOP" \
  --define "_tmppath $RPM_TOP/tmp"

mkdir -p "$ROOT_DIR/dist"
rm -f "$ROOT_DIR/dist/"*.rpm
cp -f "$RPM_TOP/RPMS/x86_64/"*.rpm "$ROOT_DIR/dist/"
ls -lh "$ROOT_DIR/dist/"*.rpm
