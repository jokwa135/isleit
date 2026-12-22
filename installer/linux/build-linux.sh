#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:-0.2.0}"
ARCH="${2:-amd64}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DIST="$ROOT/dist"
PKG="$DIST/isleit_${VERSION}_${ARCH}"

rm -rf "$PKG"
mkdir -p "$PKG/DEBIAN" "$PKG/usr/bin" "$PKG/usr/share/applications" "$PKG/usr/share/doc/isleit"

cat > "$PKG/DEBIAN/control" <<EOF
Package: isleit
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Maintainer: Joshua Santillan <jokwa135@users.noreply.github.com>
Description: ISLEit dynamic live small-screen dashboard and island companion
EOF

cat > "$PKG/usr/share/applications/isleit.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=ISLEit
Exec=/usr/bin/isleit
Terminal=false
Categories=Utility;
EOF

if [ ! -f "$ROOT/target/release/isleit" ]; then
  echo "Build release first: cargo build --release -p isleit" >&2
  exit 1
fi
cp "$ROOT/target/release/isleit" "$PKG/usr/bin/isleit"
chmod 0755 "$PKG/usr/bin/isleit"
cp "$ROOT/README.md" "$ROOT/LICENSE" "$PKG/usr/share/doc/isleit/"

dpkg-deb --build "$PKG" "$DIST/isleit-${VERSION}-linux-${ARCH}.deb"
echo "Created $DIST/isleit-${VERSION}-linux-${ARCH}.deb"
