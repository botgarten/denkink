#!/bin/sh
# Phase 2, item 0: the capsule cells of phase 1 again, with the same settings.
set -eu
cd "$(dirname "$0")"
cargo build --release
D=results/phase2-0-baseline-$(date -u +%Y%m%dT%H%M%SZ)
mkdir -p "$D"
# The working tree may be ahead of the commit that env.json names.
tar czf "$D/source.tgz" Cargo.toml Cargo.lock crates vendor ./*.sh
run() { ./target/release/stroke-bench run --backend capsule,null --scenario static,pan,zoom,zoomed-out --append-to "$D" "$@"; }
run --strokes 100000 --mode retained --runs 3 --pass-seconds 1.5 --min-frames 10 --min-frames-fixed 3
run --strokes 1000,10000 --runs 3 --pass-seconds 1.5 --min-frames 20 --min-frames-fixed 5 --idle-seconds 1
run --strokes 100000 --mode immediate --runs 1 --pass-seconds 1.5 --min-frames 10 --min-frames-fixed 3
./target/release/stroke-bench report "$D"
