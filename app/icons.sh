#!/bin/sh
# Draws the icons for Linux and Windows again, after `icon.swift` has changed. Needs a Mac and Docker.
set -eu
cd "$(dirname "$0")"
swift icon.swift target/icons/Denkink.iconset
swift icon.swift target/icons/Drawing.iconset page
mkdir -p linux/icons
for icon in Denkink Drawing; do
    small=$(echo "$icon" | tr '[:upper:]' '[:lower:]') from=target/icons/$icon.iconset
    cp "$from/icon_256x256.png" "linux/icons/$small.png"
    linux/in.sh convert "$from/icon_16x16.png" "$from/icon_32x32.png" "$from/icon_32x32@2x.png" \
        "$from/icon_128x128.png" "$from/icon_256x256.png" "windows/$small.ico"
done
