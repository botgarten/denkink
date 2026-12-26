#!/bin/sh
# All backends against each other, on one machine.
# Slow cells measure fewer frames than the spec, spread over the camera path (see docs/benchmarks/README.md).
set -eu
cd "$(dirname "$0")/.."
B=./target/release/stroke-bench
cargo build --release
D=results/backends-$(date -u +%Y%m%dT%H%M%SZ)
mkdir -p "$D"
# Without `skia` (sample count 1) this takes about 20 instead of 45 minutes:
#   GPU=skia-msaa4,vello,vello-classic,capsule bench/compare.sh
GPU=${GPU:-skia,skia-msaa4,vello,vello-classic,capsule}
ALL=$GPU,null
"$B" check --out "$D/check" --backend "$GPU"
run() { "$B" run --backend $ALL --append-to "$D" "$@"; }
# 100,000 strokes, the decision size: retained three times, immediate once.
run --strokes 100000 --mode retained --runs 3 --pass-seconds 1.5 --min-frames 10 --min-frames-fixed 3
# Small and medium: the whole matrix three times.
run --strokes 1000,10000 --runs 3 --pass-seconds 1.5 --min-frames 20 --min-frames-fixed 5 --idle-seconds 1
run --strokes 100000 --mode immediate --runs 1 --pass-seconds 1.5 --min-frames 10 --min-frames-fixed 3
"$B" cold --backend "$GPU" --strokes 10000 --launches 10 --out "$D"
"$B" cold --backend "$GPU" --strokes 100000 --launches 2 --out "$D"
"$B" report "$D"
