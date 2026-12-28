#!/bin/sh
# Numbers and pictures of the music, for somebody without ears.
cd "$(dirname "$0")/target"
ffmpeg -hide_banner -i music.wav -af ebur128=peak=true -f null - 2>&1 | grep -E "I:|LRA:|Peak:" | tail -3
for b in "20 60" "60 150" "150 500" "500 2000" "2000 6000" "6000 16000"; do
  line="$b:"
  for s in "0 6" "6 14" "24 6" "30 10" "40 6" "46 6"; do
    set -- $b $s
    v=$(ffmpeg -hide_banner -ss "$3" -t "$4" -i music.wav -af "highpass=f=$1,highpass=f=$1,lowpass=f=$2,lowpass=f=$2,volumedetect" -f null - 2>&1 | sed -n 's/.*mean_volume: \(.*\) dB/\1/p')
    line="$line  @$3s $v"
  done
  echo "$line"
done
