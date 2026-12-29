#!/bin/sh
# Runs a command in the container that builds and tests for Linux and Windows: linux/in.sh cargo test ...
# What cargo loads and builds stays in volumes, so it does not touch what is built for the Mac.
set -eu
here=$(cd "$(dirname "$0")/../.." && pwd)
image=${DENKINK_IMAGE:-denkink-build}
if ! docker image inspect "$image" > /dev/null 2>&1; then
    case $image in
        denkink-build) docker build -t "$image" "$here/app/linux" ;;
        denkink-old) docker build -t "$image" -f "$here/app/linux/Dockerfile.old" "$here/app/linux" ;;
        *) echo "there is no image $image" >&2; exit 1 ;;
    esac
fi
# Without a graphics chip, tests about real time need more of it.
exec docker run --rm -e TRIAL_PATIENCE="${TRIAL_PATIENCE:-24}" --init --shm-size 1g \
    -v "$here:/src" -w /src/app \
    -v denkink-cargo:/usr/local/cargo/registry -v denkink-git:/usr/local/cargo/git \
    -v denkink-target:/target -e CARGO_TARGET_DIR=/target ${DENKINK_DOCKER:-} \
    "$image" "$@"
