#!/usr/bin/env bash
# Build wallina_<version>_amd64.deb (Debian/Ubuntu).
# Needs: cargo, dpkg-deb, GTK3/WebKitGTK 4.1 dev libraries.
set -euo pipefail
cd "$(dirname "$0")/../.."
VERSION="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
cargo build --release
ROOT="$(mktemp -d)"
trap 'rm -rf "$ROOT"' EXIT
mkdir -p "$ROOT/DEBIAN" "$ROOT/usr/bin" \
  "$ROOT/usr/share/applications" \
  "$ROOT/usr/share/icons/hicolor/256x256/apps" \
  "$ROOT/usr/share/doc/wallina"
install -m755 target/release/wallina "$ROOT/usr/bin/wallina"
install -m644 packaging/linux/wallina.desktop "$ROOT/usr/share/applications/wallina.desktop"
# Icon: decode the base64 source if the PNG itself is absent.
if [ ! -f assets/icon.png ] && [ -f assets/icon.png.b64 ]; then
  base64 -d assets/icon.png.b64 > /tmp/wallina-icon.png
  ICON=/tmp/wallina-icon.png
else
  ICON=assets/icon.png
fi
install -m644 "$ICON" "$ROOT/usr/share/icons/hicolor/256x256/apps/wallina.png"
install -m644 LICENSE "$ROOT/usr/share/doc/wallina/copyright" 2>/dev/null || true
cat > "$ROOT/DEBIAN/control" <<CONTROL
Package: wallina
Version: $VERSION
Section: graphics
Priority: optional
Architecture: amd64
Depends: libgtk-3-0, libwebkit2gtk-4.1-0, libsoup-3.0-0, libayatana-appindicator3-1, libxdo3
Maintainer: Wallina <https://github.com/jnjal/wallina>
Homepage: https://github.com/jnjal/wallina
Description: Desktop wallpaper app for Wallhaven
 Browse, preview, download and set wallpapers from Wallhaven.
 GNOME, KDE Plasma and XFCE wallpaper setting, favorites, history,
 collections, auto-rotation, tray and silent autostart.
 Persian/English UI with RTL and a light/dark Rust/UI theme.
CONTROL
chmod 755 "$ROOT" "$ROOT/DEBIAN"
OUT="wallina_${VERSION}_amd64.deb"
dpkg-deb --build --root-owner-group "$ROOT" "$OUT"
echo "Built $OUT"
