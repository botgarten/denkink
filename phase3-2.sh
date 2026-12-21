#!/bin/sh
# Phase 3, items 1, 3, 5 and 6: long frames, variable width, levels at import, time until sharp.
# About 7 minutes. "control" shows how much the rest of the system disturbs.
# Usage: ./phase3-2.sh [results folder]
set -eu
cd "$(dirname "$0")"
cargo build --release
D=${1:-results/phase3-2-$(date -u +%Y%m%dT%H%M%SZ)}; mkdir -p "$D"
tar czf "$D/source.tgz" Cargo.toml Cargo.lock crates vendor scripts ./*.sh
B=./target/release/stroke-bench
load() { ps -Aceo pcpu,comm -r | head -6 >> "$D/system.txt"; }
sleep 20
load
"$B" tiles --scenario control,append,pan,pan-jump,zoom,invalidate --out "$D/tiles"
"$B" tiles --strokes 10000 --scenario append --out "$D/tiles-m"
load
# Constant and variable width in turns, so that a disturbance does not hit only one of them.
for run in 1 2 3; do
  for width in constant taper; do
    flag=; [ $width = taper ] && flag=--taper
    for n in 10000 100000; do
      "$B" lod --runs 1 --backend lod-keep --scenario zoomed-out --strokes $n $flag \
        --out "$D/width/$width-$n-$run-out" | grep load >> "$D/import-$width-$n.txt"
      "$B" lod --runs 1 --backend lod-keep --scenario static,pan --strokes $n $flag \
        --max-frames 150 --out "$D/width/$width-$n-$run" > /dev/null
    done
  done
done
load
