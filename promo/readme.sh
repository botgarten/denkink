#!/bin/sh
# The pictures in the README: the one at the top, and five short loops out of the film.
# Needs ffmpeg, and cwebp and img2webp from libwebp.
set -eu
cd "$(dirname "$0")"
to=../docs/images
mkdir -p "$to" target
cargo run --release -- title
cwebp -quiet -q 92 -sharp_yuv target/title.png -o "$to/title.webp"

# Name, from which second, how long.
loop() {
    frames=target/loop-$1
    rm -rf "$frames" && mkdir -p "$frames"
    ffmpeg -hide_banner -loglevel error -ss "$2" -t "$3" -i denkink-promo.mp4 \
        -vf "fps=16,scale=720:-1:flags=lanczos" "$frames/%04d.png"
    img2webp -loop 0 -min_size -lossy -q "$4" -m 4 -d 62 "$frames"/*.png -o "$to/$1.webp" >/dev/null
}
loop neat 10 4 60 &
loop zoom 14 5.9 50 &
loop think 33 6.9 50 &
loop together 40.3 5.6 50 &
loop strokes 46 6 30 &
wait
ls -la "$to"
