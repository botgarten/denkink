#!/bin/sh
# Builds what others get for Windows: an installer, and the app alone in an archive, into target/download. Needs Docker.
set -eu
cd "$(dirname "$0")/.."
if [ "${1:-}" != inside ]; then exec linux/in.sh sh windows/package.sh inside; fi
version=$(sed -n '/^\[workspace.package\]/,/^version/s/^version = "\(.*\)"/\1/p' Cargo.toml)
target=x86_64-pc-windows-gnu name=Denkink-$version-windows-x86_64
out=$PWD/target/download
mkdir -p "$out"
cargo build --release -p denkink --target $target
rm -rf /tmp/w && mkdir -p "/tmp/w/$name"
x86_64-w64-mingw32-strip -o /tmp/w/Denkink.exe "/target/$target/release/denkink.exe"
# Nobody has libraries of the compiler, and an app that needs one does not start.
if x86_64-w64-mingw32-objdump -p /tmp/w/Denkink.exe | grep -i "DLL Name: lib"; then
    echo "it needs a library that Windows does not have" >&2
    exit 1
fi
python3 licenses.py denkink $target | sed 's/$/\r/' > /tmp/w/licenses.txt
cp windows/denkink.nsi windows/denkink.ico windows/drawing.ico /tmp/w/
makensis -V2 -INPUTCHARSET UTF8 "-DVERSION=$version" "-DOUT=$out/$name-setup.exe" /tmp/w/denkink.nsi
cp /tmp/w/Denkink.exe /tmp/w/licenses.txt "/tmp/w/$name/"
(cd /tmp/w && rm -f "$out/$name.zip" && python3 -m zipfile -c "$out/$name.zip" "$name")
ls -la "$out"
