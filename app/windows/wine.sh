#!/bin/sh
# Runs a command in the container with Wine: windows/wine.sh wine /target/x86_64-pc-windows-gnu/quick/denkink.exe --try
set -eu
here=$(cd "$(dirname "$0")/../.." && pwd)
docker image inspect denkink-wine > /dev/null 2>&1 \
    || docker build --platform linux/amd64 -t denkink-wine "$here/app/windows"
DENKINK_IMAGE=denkink-wine DENKINK_DOCKER="--platform linux/amd64 ${DENKINK_DOCKER:-}" exec "$here/app/linux/in.sh" "$@"
