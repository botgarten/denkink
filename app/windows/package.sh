#!/bin/sh
# Builds what others get for Windows: an installer, and the app alone in an archive, into target/download. Needs Docker.
#
# To sign it, somebody has to come in between, so it can be done in two steps:
#   windows/package.sh parts   puts Denkink.exe and Uninstall.exe into target/windows/parts
#   windows/package.sh whole   makes the installer and the archive of what is there now, signed or not
# See docs/signing.md and .github/workflows/windows-package.yml.
set -eu
cd "$(dirname "$0")/.."
if [ "${1:-}" != inside ]; then exec linux/in.sh sh windows/package.sh inside "${1:-all}"; fi
step=$2
version=$(sed -n '/^\[workspace.package\]/,/^version/s/^version = "\(.*\)"/\1/p' Cargo.toml)
target=x86_64-pc-windows-gnu name=Denkink-$version-windows-x86_64
out=$PWD/target/download parts=$PWD/target/windows/parts w=/tmp/w
rm -rf $w && mkdir -p "$out" $w
cp windows/denkink.nsi windows/denkink.ico windows/drawing.ico $w/
nsis() { makensis -V2 -INPUTCHARSET UTF8 "-DVERSION=$version" "$@" $w/denkink.nsi; }

if [ "$step" != whole ]; then
    cargo build --release -p denkink --target $target
    rm -rf "$parts" && mkdir -p "$parts"
    x86_64-w64-mingw32-strip -o "$parts/Denkink.exe" "/target/$target/release/denkink.exe"
    # Nobody has libraries of the compiler, and an app that needs one does not start.
    if x86_64-w64-mingw32-objdump -p "$parts/Denkink.exe" | grep -i "DLL Name: lib"; then
        echo "it needs a library that Windows does not have" >&2
        exit 1
    fi
    python3 licenses.py denkink $target | sed 's/$/\r/' > "$parts/../licenses.txt"
    # The program that takes the app away again only comes into being together with an installer.
    cp "$parts/Denkink.exe" "$parts/../licenses.txt" $w/
    nsis "-DOUT=$w/first.exe" "-DKEEP=$parts/Uninstall.exe"
    chmod 755 "$parts/Uninstall.exe"
fi
if [ "$step" != parts ]; then
    cp "$parts/Denkink.exe" "$parts/../licenses.txt" $w/
    nsis "-DOUT=$out/$name-setup.exe" "-DTAKE=$parts/Uninstall.exe"
    mkdir "$w/$name"
    cp $w/Denkink.exe $w/licenses.txt "$w/$name/"
    (cd $w && rm -f "$out/$name.zip" && python3 -m zipfile -c "$out/$name.zip" "$name")
    ls -la "$out"
fi
