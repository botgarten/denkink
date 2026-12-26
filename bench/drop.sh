#!/bin/zsh
# Picking up and dropping 1,000 and 10,000 of 100,000 strokes, offscreen. About a minute.
cd ${0:A:h:h}; D=results/drop; rm -rf $D; mkdir -p $D
target/release/stroke-bench select --runs 3 --out $D > /dev/null
python3 bench/renderer/drop.py $D
ps -Aceo pcpu,comm -r | head -4; pmset -g batt | head -1
