#!/bin/sh
# Builds the Windows app and its tests so that Wine can draw strokes, into /target/wine of the containers. Prints the test
# programs. Rune is changed for that, in a copy: see rune-for-wine.py.
set -eu
here=$(cd "$(dirname "$0")/../.." && pwd)
docker volume create denkink-git-wine > /dev/null
docker run --rm -v denkink-git:/a:ro -v denkink-git-wine:/b denkink-build sh -c '[ -e /b/db ] || cp -a /a/. /b/'
exec docker run --rm -v "$here:/src" -v denkink-cargo:/usr/local/cargo/registry -v denkink-git-wine:/usr/local/cargo/git \
    -v denkink-target:/target -e CARGO_TARGET_DIR=/target/wine denkink-build sh -ec '
        python3 windows/rune-for-wine.py
        cargo build --profile quick -p denkink --target x86_64-pc-windows-gnu
        cargo test --no-run --profile quick -p denkink -p denkink-core --features denkink-core/agents --target x86_64-pc-windows-gnu'
