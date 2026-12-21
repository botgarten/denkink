#!/bin/sh
# Phase 2, item 1: translucent strokes. Opaque baseline and candidates, retained.
set -eu
cd "$(dirname "$0")"
B=./target/release/stroke-bench
D=results/phase2-1-alpha; mkdir -p "$D/opaque" "$D/alpha"
tar czf "$D/source.tgz" Cargo.toml Cargo.lock crates vendor ./*.sh
C="--mode retained --runs 3 --pass-seconds 1 --min-frames 20 --min-frames-fixed 5 --idle-seconds 0.2"
# shellcheck disable=SC2086
{
"$B" run --backend capsule,null --scenario static,pan,zoom,zoomed-out --strokes 1000,10000,100000 --append-to "$D/opaque" $C
"$B" run --alpha --backend capsule,capsule-depth,capsule-coverage,capsule-depth-all,capsule-coverage-all --scenario static,pan,zoomed-out --strokes 10000,100000 --append-to "$D/alpha" $C
}
