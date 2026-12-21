#!/bin/zsh
# Item 2: picking up and dropping 1,000 and 10,000 strokes on L, offscreen. About a minute.
cd ${0:A:h}; D=results/phase3-5; rm -rf $D; mkdir -p $D
target/release/stroke-bench select --runs 3 --out $D > /dev/null
python3 scripts/drop.py $D
ps -Aceo pcpu,comm -r | head -4; pmset -g batt | head -1
