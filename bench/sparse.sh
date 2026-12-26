#!/bin/zsh
# Long frames and time until sharp with 100,000 strokes, and a million on a large sheet. About 6 minutes, offscreen.
# Not split up: two runs at once would share the GPU.
cd ${0:A:h:h}; D=results/sparse; rm -rf $D; mkdir -p $D
B=target/release/stroke-bench
for s in append pan pan-jump zoom invalidate; do
  $B tiles --runs 3 --scenario $s --out $D/$s > /dev/null
  python3 bench/renderer/tsum.py $D/$s
done
$B sparse --runs 3 --out $D/sparse > /dev/null
python3 bench/renderer/sparse.py $D/sparse
ps -Aceo pcpu,comm -r | head -4; pmset -g batt | head -1
