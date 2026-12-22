#!/bin/sh
# Builds target/Strokes.app. With --install it also goes to the Applications folder of the user.
set -eu
cd "$(dirname "$0")"
app=target/Strokes.app
cargo build --release
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
if [ icon.swift -nt "$app/Contents/Resources/Strokes.icns" ]; then
    swift icon.swift target/Strokes.iconset
    iconutil -c icns -o "$app/Contents/Resources/Strokes.icns" target/Strokes.iconset
fi
# A new file, so that a running app keeps its own.
cp target/release/stroke-app "$app/Contents/MacOS/new"
mv "$app/Contents/MacOS/new" "$app/Contents/MacOS/Strokes"
version=$(sed -n '/^\[package\]/,/^version/s/^version = "\(.*\)"/\1/p' Cargo.toml)
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>Strokes</string>
  <key>CFBundleIconFile</key><string>Strokes</string>
  <key>CFBundleIdentifier</key><string>local.strokes</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Strokes</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$app"
echo "built $PWD/$app"
if [ "${1:-}" = --install ]; then
    if pgrep -x Strokes > /dev/null; then
        echo "Strokes is running: quit it first" >&2
        exit 1
    fi
    mkdir -p "$HOME/Applications"
    ditto "$app" "$HOME/Applications/Strokes.app"
    echo "installed $HOME/Applications/Strokes.app"
fi
