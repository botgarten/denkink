#!/bin/sh
# Translucent and tapered strokes, level of detail, tile cache, selection, a million strokes. About 40 minutes. Leave the computer alone meanwhile.
# Usage: bench/tiles-and-levels.sh [results folder]
set -eu
cd "$(dirname "$0")/.."
cargo build --release
D=${1:-results/tiles-and-levels-$(date -u +%Y%m%dT%H%M%SZ)}; mkdir -p "$D"
tar czf "$D/source.tgz" Cargo.toml Cargo.lock crates vendor bench
cp target/release/stroke-bench "$D/.stroke-bench"; B="$D/.stroke-bench"
part() { echo "$(date +%H:%M:%S) $*"; }
C="--mode retained --runs 3 --pass-seconds 0.7 --min-frames 20 --min-frames-fixed 5 --idle-seconds 0.2 --scenario static,pan,zoomed-out"
# shellcheck disable=SC2086
{
part "1 and 2: opaque, translucent, tapered"
"$B" run $C --strokes 10000,100000 --backend capsule --append-to "$D/opaque"
"$B" run $C --strokes 10000,100000 --backend capsule-coverage --alpha --append-to "$D/alpha"
"$B" run $C --strokes 10000,100000 --backend capsule --taper --append-to "$D/taper"
}
part "3: level of detail"
"$B" lod --backend lod-keep,lod-rebuild --out "$D/lod"
"$B" lod --backend capsule --scenario zoomed-out --runs 1 --out "$D/lod-capsule"
"$B" lod --backend lod-keep --scenario zoomed-out --alpha --out "$D/lod-alpha"
part "4: tile cache at 120 Hz"
"$B" tiles --strokes 10000,100000 --scenario append --tile 256,512,1024 --out "$D/tiles-append"
"$B" tiles --scenario pan,pan-jump,zoom,invalidate --tile 256,512,1024 --out "$D/tiles"
part "4: unpaced"
"$B" tiles --hz 0 --scenario pan,pan-jump,zoom,invalidate --tile 512 --out "$D/tiles-unpaced"
part "4: crossover"
"$B" tiles --scenario pan --crossover --tile 512 --out "$D/crossover"
part "5: selection"
"$B" select --out "$D/select"
part "8: one million strokes"
"$B" lod --strokes 1000000 --backend capsule --scenario zoomed-out --max-frames 10 --out "$D/xl-capsule"
"$B" lod --strokes 1000000 --backend lod-keep --scenario zoomed-out,zoom --runs 1 --out "$D/xl-lod"
"$B" tiles --strokes 1000000 --scenario append,pan,pan-jump --out "$D/xl-tiles"
rm "$D/.stroke-bench"
part done
