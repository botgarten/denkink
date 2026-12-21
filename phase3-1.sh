#!/bin/sh
# Phase 3, items 1, 5 and 6: long frames, levels at import, time until sharp. About 5 minutes.
# "control" shows how much the rest of the system disturbs: it draws a finished picture at rest.
# Usage: ./phase3-1.sh [results folder]
set -eu
cd "$(dirname "$0")"
cargo build --release
D=${1:-results/phase3-1-$(date -u +%Y%m%dT%H%M%SZ)}; mkdir -p "$D"
tar czf "$D/source.tgz" Cargo.toml Cargo.lock crates vendor scripts ./*.sh
B=./target/release/stroke-bench
sleep 20
ps -Aceo pcpu,comm -r | head -6 > "$D/system.txt"
"$B" tiles --scenario control,append,pan,pan-jump,zoom,invalidate --out "$D/tiles"
"$B" tiles --strokes 10000 --scenario append --out "$D/tiles-m"
"$B" lod --backend lod-keep --scenario zoomed-out --out "$D/lod" | grep load > "$D/import.txt"
ps -Aceo pcpu,comm -r | head -6 >> "$D/system.txt"
