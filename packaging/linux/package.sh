#!/usr/bin/env bash
# Package DrawCraft for Linux (.tar.gz, and .deb/.rpm/.AppImage when tools are available).
#
# Usage: packaging/linux/package.sh [--arch x86_64|aarch64] [--skip-build]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ARCH="$(uname -m)"
SKIP_BUILD=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch) ARCH="$2"; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    -h|--help) sed -n '2,5p' "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done

case "$ARCH" in
  x86_64|amd64)
    ARCH="x86_64"
    DEB_ARCH="amd64"
    TARGET="x86_64-unknown-linux-gnu"
    ;;
  aarch64|arm64)
    ARCH="aarch64"
    DEB_ARCH="arm64"
    TARGET="aarch64-unknown-linux-gnu"
    ;;
  *)
    echo "unsupported arch: $ARCH" >&2
    exit 2
    ;;
esac

VERSION="$(awk '
  /^\[workspace\.package\]/ { in_pkg=1; next }
  /^\[/ { in_pkg=0 }
  in_pkg && /^version[[:space:]]*=/ {
    gsub(/.*=[[:space:]]*"|".*/, ""); print; exit
  }' "$ROOT/Cargo.toml")"
: "${VERSION:?failed to parse workspace version}"

TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
DIST="${DIST:-$ROOT/dist}"
WORK="$TARGET_DIR/linux-package-$ARCH"
STAGE="$WORK/stage"
APPDIR="$WORK/DrawCraft.AppDir"
TARBALL_STAGE="$WORK/drawcraft-$VERSION-linux-$ARCH"

mkdir -p "$DIST"

if [[ "$SKIP_BUILD" -eq 0 ]]; then
  echo "==> Building DrawCraft $VERSION for $TARGET"
  (cd "$ROOT" && cargo build --release --target "$TARGET" -p drawcraft-app -p drawcraft-cli)
fi

BIN_DIR="$TARGET_DIR/$TARGET/release"
if [[ ! -x "$BIN_DIR/drawcraft" ]] && [[ -x "$TARGET_DIR/release/drawcraft" ]]; then
  BIN_DIR="$TARGET_DIR/release"
fi
for b in drawcraft drawcraft-cli; do
  if [[ ! -x "$BIN_DIR/$b" ]]; then
    echo "missing compiled binary: $BIN_DIR/$b" >&2
    exit 1
  fi
done

echo "==> Staging FHS layout"
rm -rf "$WORK"
mkdir -p \
  "$STAGE/usr/bin" \
  "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/mime/packages" \
  "$STAGE/usr/share/icons/hicolor/48x48/apps" \
  "$STAGE/usr/share/icons/hicolor/128x128/apps" \
  "$STAGE/usr/share/icons/hicolor/256x256/apps" \
  "$STAGE/usr/share/icons/hicolor/512x512/apps" \
  "$STAGE/usr/share/icons/hicolor/scalable/apps" \
  "$STAGE/usr/share/doc/drawcraft" \
  "$STAGE/usr/share/licenses/drawcraft"

install -m755 "$BIN_DIR/drawcraft" "$STAGE/usr/bin/drawcraft"
install -m755 "$BIN_DIR/drawcraft-cli" "$STAGE/usr/bin/drawcraft-cli"
install -m644 "$ROOT/packaging/drawcraft.desktop" "$STAGE/usr/share/applications/drawcraft.desktop"
install -m644 "$ROOT/packaging/drawcraft.xml" "$STAGE/usr/share/mime/packages/drawcraft.xml"
for px in 48 128 256 512; do
  install -m644 "$ROOT/crates/drawcraft-app/assets/app_icon_${px}.png" \
    "$STAGE/usr/share/icons/hicolor/${px}x${px}/apps/drawcraft.png"
done
install -m644 "$ROOT/crates/drawcraft-app/assets/app_icon.svg" \
  "$STAGE/usr/share/icons/hicolor/scalable/apps/drawcraft.svg"
install -m644 "$ROOT/LICENSE" "$STAGE/usr/share/licenses/drawcraft/LICENSE"
install -m644 "$ROOT/README.md" "$ROOT/THIRD_PARTY_NOTICES" "$ROOT/ATTRIBUTION.md" \
  "$STAGE/usr/share/doc/drawcraft/"

echo "==> Creating portable tarball"
mkdir -p "$TARBALL_STAGE"
cp "$STAGE/usr/bin/drawcraft" "$STAGE/usr/bin/drawcraft-cli" "$TARBALL_STAGE/"
cp "$ROOT/LICENSE" "$ROOT/README.md" "$ROOT/THIRD_PARTY_NOTICES" "$ROOT/ATTRIBUTION.md" "$TARBALL_STAGE/"
tar -C "$WORK" -czf "$DIST/drawcraft-$VERSION-linux-$ARCH.tar.gz" "drawcraft-$VERSION-linux-$ARCH"

if command -v nfpm >/dev/null 2>&1; then
  chmod +x "$ROOT/packaging/linux/postinst.sh"
  NFPM_CONF="$WORK/nfpm.yaml"
  sed "s|\${STAGE}|$STAGE|g" "$ROOT/packaging/linux/nfpm.yaml" >"$NFPM_CONF"

  echo "==> Building .deb ($DEB_ARCH)"
  VERSION="$VERSION" NFPM_ARCH="$DEB_ARCH" \
    nfpm package -f "$NFPM_CONF" -p deb \
    -t "$DIST/drawcraft-$VERSION-linux-$DEB_ARCH.deb"

  echo "==> Building .rpm ($ARCH)"
  VERSION="$VERSION" NFPM_ARCH="$ARCH" \
    nfpm package -f "$NFPM_CONF" -p rpm \
    -t "$DIST/drawcraft-$VERSION-linux-$ARCH.rpm"
else
  echo "warn: nfpm not found; skipping .deb and .rpm" >&2
fi

if command -v appimagetool >/dev/null 2>&1; then
  echo "==> Building AppImage ($ARCH)"
  cp -a "$STAGE" "$APPDIR"
  install -m755 "$ROOT/packaging/linux/AppRun" "$APPDIR/AppRun"
  cp "$STAGE/usr/share/applications/drawcraft.desktop" "$APPDIR/drawcraft.desktop"
  cp "$STAGE/usr/share/icons/hicolor/256x256/apps/drawcraft.png" "$APPDIR/drawcraft.png"
  cp "$STAGE/usr/share/icons/hicolor/256x256/apps/drawcraft.png" "$APPDIR/.DirIcon"
  chmod +x "$APPDIR/AppRun"
  ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 appimagetool "$APPDIR" \
    "$DIST/DrawCraft-$VERSION-$ARCH.AppImage"
else
  echo "warn: appimagetool not found; skipping .AppImage" >&2
fi

ls -lh "$DIST"
