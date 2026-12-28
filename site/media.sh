#!/bin/sh
# The film and the pictures of the website, out of the film in full quality.
# That is made first, in about 1.5 minutes:  (cd promo && cargo run --release)
set -eu
cd "$(dirname "$0")"
film=../promo/target/denkink-promo.mp4
to=public/media
mkdir -p "$to"

# Cloudflare Pages takes files up to 25 MiB.
ffmpeg -y -hide_banner -loglevel error -i "$film" \
    -c:v libx264 -preset slower -crf 30 -tune animation -pix_fmt yuv420p \
    -c:a aac -b:a 160k -movflags +faststart "$to/film.mp4" &
ffmpeg -y -hide_banner -loglevel error -ss 5.1 -i "$film" -frames:v 1 -vf scale=1600:-1 -q:v 4 "$to/film.jpg" &

# Name, from which second, how long. The picture is the last one, which says the most without moving.
loop() {
    ffmpeg -y -hide_banner -loglevel error -ss "$2" -t "$3" -i "$film" -an -vf "fps=30,scale=1280:-2:flags=lanczos" \
        -c:v libx264 -preset slower -crf "$4" -tune animation -pix_fmt yuv420p -movflags +faststart "$to/$1.mp4"
    ffmpeg -y -hide_banner -loglevel error -ss "$5" -i "$film" -frames:v 1 -vf scale=1280:-2 -q:v 4 "$to/$1.jpg"
}
loop neat 10 4 27 13.6 &
loop zoom 14 5.9 28 19.4 &
loop together 40.3 5.6 27 45.7 &
loop strokes 46 6 31 51.6 &

# What other sites show for a link to this one.
(cd ../promo && cargo run --quiet --release -- title)
ffmpeg -y -hide_banner -loglevel error -i ../promo/target/title.png \
    -vf "crop=1638:860:70:0,scale=1200:630:flags=lanczos" -q:v 3 "$to/link.jpg"
wait
ls -la "$to"
