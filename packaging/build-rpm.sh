#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export DRAWCRAFT_ROOT="$ROOT_DIR"
export DRAWCRAFT_ASSETS="$ROOT_DIR/crates/drawcraft-app/assets"
export DRAWCRAFT_BIN="$ROOT_DIR/target/release/drawcraft"

cd "$ROOT_DIR"
cargo build --release -p drawcraft-app --bin drawcraft --offline

RPM_TOP="$ROOT_DIR/target/rpmbuild"
rm -rf "$RPM_TOP"
mkdir -p "$RPM_TOP"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}

rpmbuild -bb "$ROOT_DIR/packaging/drawcraft.spec" \
  --define "_topdir $RPM_TOP"

mkdir -p "$ROOT_DIR/dist"
cp -f "$RPM_TOP/RPMS/x86_64/"*.rpm "$ROOT_DIR/dist/"
ls -lh "$ROOT_DIR/dist/"*.rpm
