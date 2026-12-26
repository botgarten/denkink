#!/bin/zsh
# Latency, live-stroke and first-stroke in the window, on an empty canvas and on 100,000 strokes. About
# 12 minutes, because recordings are played in real time. Leave the machine alone and the window
# visible. Not split up: two windows at once would share the GPU.
cd ${0:A:h:h}; D=results/latency; mkdir -p $D; A=app/target/release/denkink
python3 bench/window/synthetic.py $D/synthetic
run() { timeout 40 $A --replay $1 --log $D/$2.csv ${@:3} || echo "$2 failed"; }
for k in 1 2 3; do
  for doc in empty:0 L:100000; do
    for t in handwriting sketching circles; do run app/traces/$t.csv $t-${doc%:*}-$k --strokes ${doc#*:}; done
    run $D/synthetic/live-stroke.csv live-stroke-${doc%:*}-$k --strokes ${doc#*:}
  done
done
for k in 1 2 3; do
  for doc in empty:0 L:100000; do run $D/synthetic/first-stroke.csv first-stroke-${doc%:*}-$k --rest --strokes ${doc#*:}; done
done
# A device that is not in step with the display: the events come earlier before the frame.
for p in 2.5 4.5 6.5; do run app/traces/handwriting.csv phase-$p-1 --phase $p; done
python3 bench/window/latency.py $D/*.csv
python3 bench/window/waits.py $D/{handwriting,sketching,circles,phase}*.csv
$A --smooth-table app/traces/{handwriting,sketching,circles}.csv | tee $D/filters.txt
ps -Aceo pcpu,comm -r | head -5; pmset -g batt | head -1
