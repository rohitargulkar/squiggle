#!/bin/bash
# Builds build/Squiggle.app. Needs only the Xcode Command Line Tools.
set -euo pipefail
cd "$(dirname "$0")/.."

swift build -c release --product Squiggle
binary="$(swift build -c release --show-bin-path)/Squiggle"

app="build/Squiggle.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/Squiggle"

if [ ! -f build/Squiggle.icns ]; then
    swift scripts/make-icon.swift build/Squiggle.iconset
    iconutil -c icns build/Squiggle.iconset -o build/Squiggle.icns
    rm -rf build/Squiggle.iconset
fi
cp build/Squiggle.icns "$app/Contents/Resources/"

cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
    <key>CFBundleName</key><string>Squiggle</string>
    <key>CFBundleExecutable</key><string>Squiggle</string>
    <key>CFBundleIdentifier</key><string>com.squiggle.menubar</string>
    <key>CFBundleIconFile</key><string>Squiggle</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>0.2</string>
    <key>CFBundleVersion</key><string>2</string>
    <key>LSMinimumSystemVersion</key><string>14.0</string>
    <key>LSUIElement</key><true/>
    <key>LSMultipleInstancesProhibited</key><true/>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSAppleEventsUsageDescription</key><string>Squiggle reads the address of the page you're on, so a new drawing can link to it.</string>
</dict></plist>
PLIST

# Signing by identifier lets macOS remember the Accessibility permission across rebuilds.
codesign --force --sign - --identifier com.squiggle.menubar \
    -r='designated => identifier "com.squiggle.menubar"' "$app"
echo "Built $PWD/$app"
