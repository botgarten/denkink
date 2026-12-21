#!/bin/zsh
# Items 1 and 6 on L once more with the final renderer, and XL-sparse. About 6 minutes, offscreen.
# Not split up: two runs at once would share the GPU.
cd ${0:A:h}; D=results/phase3-6; rm -rf $D; mkdir -p $D
B=target/release/stroke-bench
for s in append pan pan-jump zoom invalidate; do
  $B tiles --runs 3 --scenario $s --out $D/$s > /dev/null
  python3 scripts/tsum.py $D/$s
done
$B sparse --runs 3 --out $D/sparse > /dev/null
python3 scripts/sparse.py $D/sparse
ps -Aceo pcpu,comm -r | head -4; pmset -g batt | head -1
