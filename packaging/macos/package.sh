#!/usr/bin/env bash
# Package DrawCraft for macOS (universal .app + .dmg + CLI .zip).
#
# Usage: packaging/macos/package.sh [--arch universal|aarch64|x86_64] [--skip-build]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
HERE="$ROOT/packaging/macos"
ARCH="universal"
SKIP_BUILD=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch) ARCH="$2"; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    -h|--help) sed -n '2,4p' "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done

case "$ARCH" in
  universal) TARGETS=(aarch64-apple-darwin x86_64-apple-darwin) ;;
  aarch64) TARGETS=(aarch64-apple-darwin) ;;
  x86_64) TARGETS=(x86_64-apple-darwin) ;;
  *) echo "unsupported --arch: $ARCH" >&2; exit 2 ;;
esac

export MACOSX_DEPLOYMENT_TARGET=11.0
IDENTITY="${MACOS_SIGN_IDENTITY:--}"
VERSION="$(awk '
  /^\[workspace\.package\]/ { in_pkg=1; next }
  /^\[/ { in_pkg=0 }
  in_pkg && /^version[[:space:]]*=/ {
    gsub(/.*=[[:space:]]*"|".*/, ""); print; exit
  }' "$ROOT/Cargo.toml")"
: "${VERSION:?failed to parse workspace version}"
SHORT_VERSION="${VERSION%%-*}"

TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
DIST="${DIST:-$ROOT/dist}"
WORK="$TARGET_DIR/macos-package-$ARCH"
APP="$WORK/DrawCraft.app"
DMG="$DIST/drawcraft-$VERSION-macos-$ARCH.dmg"
TAR_GZ="$DIST/drawcraft-$VERSION-macos-$ARCH.tar.gz"
CLI_ZIP="$DIST/drawcraft-cli-$VERSION-macos-$ARCH.zip"

mkdir -p "$DIST"

if [[ "$SKIP_BUILD" -eq 0 ]]; then
  echo "==> Building DrawCraft $VERSION for macOS ($ARCH)"
  args=()
  for t in "${TARGETS[@]}"; do args+=(--target "$t"); done
  (cd "$ROOT" && cargo build --release -p drawcraft-app -p drawcraft-cli "${args[@]}")
fi

rm -rf "$WORK"
mkdir -p "$WORK/bin"
for bin in drawcraft drawcraft-cli; do
  inputs=()
  for t in "${TARGETS[@]}"; do inputs+=("$TARGET_DIR/$t/release/$bin"); done
  if [[ "${#inputs[@]}" -gt 1 ]]; then
    lipo -create -output "$WORK/bin/$bin" "${inputs[@]}"
  else
    cp "${inputs[0]}" "$WORK/bin/$bin"
  fi
  lipo -info "$WORK/bin/$bin"
done

# Generate DrawCraft.icns from bundled PNG icons via iconutil.
ICONSET="$WORK/DrawCraft.iconset"
mkdir -p "$ICONSET"
sips -z 16 16   "$ROOT/crates/drawcraft-app/assets/app_icon_48.png"  --out "$ICONSET/icon_16x16.png" >/dev/null
sips -z 32 32   "$ROOT/crates/drawcraft-app/assets/app_icon_48.png"  --out "$ICONSET/icon_16x16@2x.png" >/dev/null
sips -z 32 32   "$ROOT/crates/drawcraft-app/assets/app_icon_48.png"  --out "$ICONSET/icon_32x32.png" >/dev/null
sips -z 64 64   "$ROOT/crates/drawcraft-app/assets/app_icon_128.png" --out "$ICONSET/icon_32x32@2x.png" >/dev/null
cp "$ROOT/crates/drawcraft-app/assets/app_icon_128.png" "$ICONSET/icon_128x128.png"
cp "$ROOT/crates/drawcraft-app/assets/app_icon_256.png" "$ICONSET/icon_128x128@2x.png"
cp "$ROOT/crates/drawcraft-app/assets/app_icon_256.png" "$ICONSET/icon_256x256.png"
cp "$ROOT/crates/drawcraft-app/assets/app_icon_512.png" "$ICONSET/icon_256x256@2x.png"
cp "$ROOT/crates/drawcraft-app/assets/app_icon_512.png" "$ICONSET/icon_512x512.png"
iconutil -c icns "$ICONSET" -o "$WORK/DrawCraft.icns"

echo "==> Assembling $APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$WORK/bin/drawcraft" "$APP/Contents/MacOS/DrawCraft"
cp "$WORK/bin/drawcraft-cli" "$APP/Contents/MacOS/drawcraft-cli"
cp "$WORK/DrawCraft.icns" "$APP/Contents/Resources/DrawCraft.icns"
cp "$ROOT/LICENSE" "$ROOT/README.md" "$ROOT/THIRD_PARTY_NOTICES" "$ROOT/ATTRIBUTION.md" \
  "$APP/Contents/Resources/"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@SHORT_VERSION@/$SHORT_VERSION/g" \
  "$HERE/Info.plist.in" >"$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist"
printf 'APPL????' >"$APP/Contents/PkgInfo"

sign_item() {
  local ts=(--timestamp)
  [[ "$IDENTITY" = "-" ]] && ts=(--timestamp=none)
  local kc=()
  [[ -n "${MACOS_KEYCHAIN:-}" ]] && kc=(--keychain "$MACOS_KEYCHAIN")
  codesign --force --sign "$IDENTITY" ${kc[@]+"${kc[@]}"} "${ts[@]}" "$@"
}

if [[ "$IDENTITY" = "-" ]]; then
  sign_item "$APP/Contents/MacOS/drawcraft-cli"
  sign_item "$APP/Contents/MacOS/DrawCraft"
  sign_item "$APP"
else
  sign_item --options runtime "$APP/Contents/MacOS/drawcraft-cli"
  sign_item --options runtime "$APP/Contents/MacOS/DrawCraft"
  sign_item --options runtime "$APP"
fi
codesign --verify --strict --verbose=2 "$APP"

STAGE="$WORK/dmg"
mkdir -p "$STAGE"
ditto "$APP" "$STAGE/DrawCraft.app"
ln -s /Applications "$STAGE/Applications"
rm -f "$DMG" "$WORK/raw.dmg"
hdiutil makehybrid -hfs -hfs-volume-name "DrawCraft" -o "$WORK/raw.dmg" "$STAGE"
hdiutil convert "$WORK/raw.dmg" -format UDZO -imagekey zlib-level=9 -o "$DMG"
rm -f "$WORK/raw.dmg"

CLI_DIR="$WORK/drawcraft-cli-$VERSION-macos-$ARCH"
mkdir -p "$CLI_DIR"
cp "$WORK/bin/drawcraft-cli" "$CLI_DIR/"
cp "$ROOT/LICENSE" "$ROOT/README.md" "$ROOT/THIRD_PARTY_NOTICES" "$ROOT/ATTRIBUTION.md" "$CLI_DIR/"
rm -f "$CLI_ZIP"
ditto -c -k --keepParent "$CLI_DIR" "$CLI_ZIP"

TAR_STAGE="$WORK/drawcraft-$VERSION-macos-$ARCH"
mkdir -p "$TAR_STAGE"
ditto "$APP" "$TAR_STAGE/DrawCraft.app"
cp "$WORK/bin/drawcraft-cli" "$TAR_STAGE/"
cp "$ROOT/LICENSE" "$ROOT/README.md" "$ROOT/THIRD_PARTY_NOTICES" "$ROOT/ATTRIBUTION.md" "$TAR_STAGE/"
rm -f "$TAR_GZ"
tar -C "$WORK" -czf "$TAR_GZ" "drawcraft-$VERSION-macos-$ARCH"

ls -lh "$DMG" "$TAR_GZ" "$CLI_ZIP"
