#!/bin/sh
# Builds target/Strokes.app. With --install it also goes to the Applications folder of the user.
set -eu
cd "$(dirname "$0")"
app=target/Strokes.app
cargo build --release
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
if [ icon.swift -nt "$app/Contents/Resources/Drawing.icns" ]; then
    swift icon.swift target/Strokes.iconset
    swift icon.swift target/Drawing.iconset page
    for icon in Strokes Drawing; do
        iconutil -c icns -o "$app/Contents/Resources/$icon.icns" "target/$icon.iconset"
    done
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
  <key>UTExportedTypeDeclarations</key>
  <array><dict>
    <key>UTTypeIdentifier</key><string>local.strokes.drawing</string>
    <key>UTTypeDescription</key><string>Strokes Drawing</string>
    <key>UTTypeConformsTo</key><array><string>public.data</string><string>public.content</string></array>
    <key>UTTypeIconFile</key><string>Drawing</string>
    <key>UTTypeTagSpecification</key>
    <dict><key>public.filename-extension</key><array><string>strokes</string></array></dict>
  </dict></array>
  <key>CFBundleDocumentTypes</key>
  <array><dict>
    <key>CFBundleTypeName</key><string>Strokes Drawing</string>
    <key>CFBundleTypeRole</key><string>Editor</string>
    <key>CFBundleTypeIconFile</key><string>Drawing</string>
    <key>LSHandlerRank</key><string>Owner</string>
    <key>LSItemContentTypes</key><array><string>local.strokes.drawing</string></array>
  </dict></array>
</dict>
</plist>
PLIST
# Without a name in the language of the system, the Finder calls the files just documents.
for name in "en=Strokes Drawing" "de=Strokes-Zeichnung"; do
    mkdir -p "$app/Contents/Resources/${name%%=*}.lproj"
    echo "\"Strokes Drawing\" = \"${name#*=}\";" > "$app/Contents/Resources/${name%%=*}.lproj/InfoPlist.strings"
done
codesign --force --sign - "$app"
echo "built $PWD/$app"
if [ "${1:-}" = --install ]; then
    if pgrep -x Strokes > /dev/null; then
        echo "Strokes is running: quit it first" >&2
        exit 1
    fi
    mkdir -p "$HOME/Applications"
    ditto "$app" "$HOME/Applications/Strokes.app"
    # Tells the system about the files of this app, and that the copy here is not meant to open them.
    register=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
    "$register" -u "$PWD/$app" 2> /dev/null || true
    "$register" -f "$HOME/Applications/Strokes.app"
    echo "installed $HOME/Applications/Strokes.app"
fi
