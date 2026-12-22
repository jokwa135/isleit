#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:-0.2.0}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DIST="$ROOT/dist"
APP="$DIST/ISLEit.app"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>ISLEit</string>
  <key>CFBundleDisplayName</key><string>ISLEit</string>
  <key>CFBundleIdentifier</key><string>com.jokwa.isleit</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSUIElement</key><true/>
</dict>
</plist>
EOF

if [ ! -f "$ROOT/target/release/isleit" ]; then
  echo "Build release first: cargo build --release -p isleit" >&2
  exit 1
fi
cp "$ROOT/target/release/isleit" "$APP/Contents/MacOS/isleit"
chmod +x "$APP/Contents/MacOS/isleit"

hdiutil create -volname "ISLEit" -srcfolder "$APP" -ov -format UDZO "$DIST/ISLEit-${VERSION}-macos.dmg"
echo "Created $DIST/ISLEit-${VERSION}-macos.dmg"
