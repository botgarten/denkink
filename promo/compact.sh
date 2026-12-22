#!/bin/sh
# A smaller film from the one in full quality.
set -eu
cd "$(dirname "$0")"
ffmpeg -y -hide_banner -loglevel error -i target/denkink-promo.mp4 \
    -c:v libx264 -preset slow -crf 24 -tune animation -pix_fmt yuv420p \
    -c:a copy -movflags +faststart denkink-promo.mp4
ls -la denkink-promo.mp4
