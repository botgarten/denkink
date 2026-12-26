#!/bin/sh
# Builds target/Denkink.app. With --install it also goes to the Applications folder of the user.
set -eu
cd "$(dirname "$0")"
app=target/Denkink.app
cargo build --release
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
if [ icon.swift -nt "$app/Contents/Resources/Drawing.icns" ]; then
    swift icon.swift target/Denkink.iconset
    swift icon.swift target/Drawing.iconset page
    for icon in Denkink Drawing; do
        iconutil -c icns -o "$app/Contents/Resources/$icon.icns" "target/$icon.iconset"
    done
fi
# What the window about the app says below its name.
cat > "$app/Contents/Resources/Credits.rtf" <<'RTF'
{\rtf1\ansi{\fonttbl{\f0\fswiss Helvetica;}}{\colortbl;\red38\green118\blue255;}
\qc\f0\fs24 Th{\b\cf1 ink} in {\b\cf1 ink}. Without edges.}
RTF
# A new file, so that a running app keeps its own.
cp target/release/denkink "$app/Contents/MacOS/new"
mv "$app/Contents/MacOS/new" "$app/Contents/MacOS/Denkink"
version=$(sed -n '/^\[workspace.package\]/,/^version/s/^version = "\(.*\)"/\1/p' Cargo.toml)
# The system keeps the first icon it has seen for a type of file, whatever is installed later. If the
# icon of the drawings changes, only another UTTypeIdentifier shows it.
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>Denkink</string>
  <key>CFBundleIconFile</key><string>Denkink</string>
  <key>CFBundleIdentifier</key><string>local.denkink</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Denkink</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Others in a shared drawing hear you while your microphone is on.</string>
  <key>NSCameraUsageDescription</key><string>Others in a shared drawing see you while your camera is on.</string>
  <key>UTExportedTypeDeclarations</key>
  <array><dict>
    <key>UTTypeIdentifier</key><string>local.denkink.drawing</string>
    <key>UTTypeDescription</key><string>Denkink Drawing</string>
    <key>UTTypeConformsTo</key><array><string>public.data</string><string>public.content</string></array>
    <key>UTTypeIconFile</key><string>Drawing</string>
    <key>UTTypeTagSpecification</key>
    <dict><key>public.filename-extension</key><array><string>strokes</string></array>
    <key>public.mime-type</key><array><string>application/vnd.denkink.drawing</string></array></dict>
  </dict><dict>
    <key>UTTypeIdentifier</key><string>local.denkink.invitation</string>
    <key>UTTypeDescription</key><string>Denkink Invitation</string>
    <key>UTTypeConformsTo</key><array><string>public.data</string></array>
    <key>UTTypeIconFile</key><string>Denkink</string>
    <key>UTTypeTagSpecification</key>
    <dict><key>public.filename-extension</key><array><string>denkink</string></array>
    <key>public.mime-type</key><array><string>application/vnd.denkink.invitation</string></array></dict>
  </dict></array>
  <key>CFBundleURLTypes</key>
  <array><dict>
    <key>CFBundleURLName</key><string>local.denkink.invitation</string>
    <key>CFBundleTypeRole</key><string>Viewer</string>
    <key>CFBundleURLSchemes</key><array><string>denkink</string></array>
  </dict></array>
  <key>CFBundleDocumentTypes</key>
  <array><dict>
    <key>CFBundleTypeName</key><string>Denkink Drawing</string>
    <key>CFBundleTypeRole</key><string>Editor</string>
    <key>CFBundleTypeIconFile</key><string>Drawing</string>
    <key>LSHandlerRank</key><string>Owner</string>
    <key>LSItemContentTypes</key><array><string>local.denkink.drawing</string></array>
  </dict><dict>
    <key>CFBundleTypeName</key><string>Denkink Invitation</string>
    <key>CFBundleTypeRole</key><string>Viewer</string>
    <key>CFBundleTypeIconFile</key><string>Denkink</string>
    <key>LSHandlerRank</key><string>Owner</string>
    <key>LSItemContentTypes</key><array><string>local.denkink.invitation</string></array>
  </dict></array>
</dict>
</plist>
PLIST
# Without a name in the language of the system, the Finder calls the files just documents.
for name in "en=Denkink Drawing" "de=Denkink-Zeichnung"; do
    mkdir -p "$app/Contents/Resources/${name%%=*}.lproj"
    echo "\"Denkink Drawing\" = \"${name#*=}\";" > "$app/Contents/Resources/${name%%=*}.lproj/InfoPlist.strings"
    case $name in de=*) echo '"Denkink Invitation" = "Denkink-Einladung";' ;; esac \
        >> "$app/Contents/Resources/${name%%=*}.lproj/InfoPlist.strings"
done
codesign --force --sign - "$app"
echo "built $PWD/$app"
if [ "${1:-}" = --install ]; then
    # The app was called Strokes once.
    for name in Denkink Strokes; do
        if pgrep -x "$name" > /dev/null; then
            echo "$name is running: quit it first" >&2
            exit 1
        fi
    done
    mkdir -p "$HOME/Applications"
    ditto "$app" "$HOME/Applications/Denkink.app"
    # Tells the system about the files of this app, and that the copy here is not meant to open them.
    register=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
    "$register" -u "$PWD/$app" 2> /dev/null || true
    # Under its old name it would still want to open the drawings.
    old="$HOME/Applications/Strokes.app"
    if [ "$(defaults read "$old/Contents/Info" CFBundleIdentifier 2> /dev/null)" = local.strokes ]; then
        "$register" -u "$old" 2> /dev/null || true
        rm -r "$old"
        echo "removed $old, the app under its old name"
    fi
    # Otherwise the Finder and the Dock may go on with an old icon.
    touch "$HOME/Applications/Denkink.app"
    "$register" -f "$HOME/Applications/Denkink.app"
    echo "installed $HOME/Applications/Denkink.app"
fi
