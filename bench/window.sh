#!/bin/zsh
# The app with 100,000 strokes, in turns with the same scenarios offscreen. About 4 minutes, opens windows.
# Leave the machine alone meanwhile. Not split up: two runs at once would share the GPU.
cd ${0:A:h:h}; D=results/window; mkdir -p $D
A=app/target/release/denkink; B=target/release/stroke-bench
for k in 1 2 3; do
  for s in pan zoom append; do
    timeout 40 $A --strokes 100000 --run $s --log $D/app-$s-$k.csv ${${(M)k:#1}:+--check} | sed "s/^/$s: /"
    rm -rf $D/offscreen-$s-$k # results are appended
    timeout 60 $B tiles --runs 1 --scenario $s --out $D/offscreen-$s-$k > /dev/null
  done
done
timeout 30 $A --strokes 100000 --run idle --log $D/app-idle-1.csv
python3 bench/window/window.py $D/app-*.csv
for f in $D/offscreen-*; do python3 bench/renderer/tsum.py $f; done
ps -Aceo pcpu,comm -r | head -5
