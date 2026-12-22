#!/bin/sh
# A smaller film from the one in full quality.
set -eu
cd "$(dirname "$0")"
ffmpeg -y -hide_banner -loglevel error -i target/strokes-promo.mp4 \
    -c:v libx264 -preset slow -crf 24 -tune animation -pix_fmt yuv420p \
    -c:a copy -movflags +faststart strokes-promo.mp4
ls -la strokes-promo.mp4
