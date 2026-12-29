#!/bin/sh
# Builds what others get, into target/download: a DMG for the Mac, an APK for Android and, if Docker runs, packages for Linux
# and an installer for Windows. Without the folders of this computer in them, and with checksums. It uploads nothing.
set -eu
cd "$(dirname "$0")"
root=$(cd .. && pwd)
export CARGO_NET_OFFLINE="${CARGO_NET_OFFLINE:-true}"
export RUSTFLAGS="--remap-path-prefix=$root=denkink --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$HOME=home"
version=$(sed -n '/^\[workspace.package\]/,/^version/s/^version = "\(.*\)"/\1/p' Cargo.toml)
out=target/download
rm -rf "$out"
mkdir -p "$out/dmg"

sh bundle.sh
ditto target/Denkink.app "$out/dmg/Denkink.app"
ln -s /Applications "$out/dmg/Applications"
hdiutil create -quiet -volname Denkink -srcfolder "$out/dmg" -format UDZO "$out/Denkink-$version-mac-arm64.dmg"
rm -r "$out/dmg"

sh android/build.sh
cp target/android/Denkink.apk "$out/Denkink-$version-android-arm64.apk"

if docker info > /dev/null 2>&1; then
    sh linux/package.sh
    sh windows/package.sh
else
    echo "Docker does not run: nothing for Linux and Windows" >&2
fi

for f in target/Denkink.app/Contents/MacOS/Denkink target/android/apk/lib/arm64-v8a/libdenkink_android.so; do
    if strings -a "$f" | grep -q "$HOME"; then
        echo "$f still names folders of this computer" >&2
        exit 1
    fi
done
(cd "$out" && shasum -a 256 Denkink-* > SHA256SUMS && cat SHA256SUMS)
