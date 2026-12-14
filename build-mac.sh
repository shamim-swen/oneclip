#!/usr/bin/env bash
# Build a native Apple Silicon OneClip.app (run on an M1/M2/M3/M4 Mac).
set -euo pipefail
cd "$(dirname "$0")"
rustup target add aarch64-apple-darwin
cargo build --release --target aarch64-apple-darwin

APP=target/OneClip.app
rm -rf "$APP" && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/aarch64-apple-darwin/release/oneclip "$APP/Contents/MacOS/OneClip"

# App icon (Finder / Login Items) from assets/AppIcon.png.
ICONSET=target/AppIcon.iconset
rm -rf "$ICONSET" && mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/AppIcon.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) assets/AppIcon.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

# LSUIElement=true -> menu bar app, no Dock icon.
cat > "$APP/Contents/Info.plist" <<'PL'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>OneClip</string>
  <key>CFBundleDisplayName</key><string>OneClip</string>
  <key>CFBundleExecutable</key><string>OneClip</string>
  <key>CFBundleIdentifier</key><string>dev.local.oneclip</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleVersion</key><string>0.2.0</string>
  <key>CFBundleShortVersionString</key><string>0.2.0</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PL

# Ad-hoc sign so macOS lets it run locally.
codesign --force --deep -s - "$APP"
echo "Done: $APP  (drag it to /Applications)"
