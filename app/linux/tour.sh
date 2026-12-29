#!/bin/sh
# Uses the app the way a person does, for screen.sh: ACT="sh linux/tour.sh". The pictures are in target/shots.
S=${S:-target/shots}
see() { sleep "${2:-1}"; import -window root "$S/$1.png"; }
at() { xdotool mousemove "$1" "$2"; sleep 0.05; }
click() { at "$1" "$2"; xdotool click "${3:-1}"; sleep 0.3; }
key() { for k in "$@"; do xdotool key "$k"; sleep 0.25; done; }
line() {
    at "$1" "$2"; xdotool mousedown 1; shift 2
    while [ $# -gt 1 ]; do at "$1" "$2"; shift 2; done
    xdotool mouseup 1; sleep 0.2
}
key question; see t01
key Escape
# Strokes, a marker, a text with letters that are no strokes, an arrow, a card.
line 200 200 250 260 300 200 350 260 400 200
key m; line 200 300 300 310 420 300
key w; click 200 380; xdotool type --delay 40 'Hallo Welt, äöü ß 123'; printf 'Grüße 🎉🦀' | xclip -selection clipboard -i; key ctrl+v; key Escape
key a; line 500 200 600 260 700 220
key w w; click 760 200; xdotool type --delay 40 'A card with words'; key Escape
see t02
# Everything is copied, pasted and undone.
key v ctrl+a ctrl+c; at 700 550; key ctrl+v; see t03
key Escape u u
xclip -selection clipboard -t TARGETS -o > /tmp/targets 2>&1; cat /tmp/targets | tr '\n' ' '
# The wheel, two fingers, the right button.
at 400 300; xdotool click 4 click 4 click 4; see t04
xdotool click 5 click 5 click 5; key f
at 400 300; xdotool mousedown 3; at 500 400; xdotool mouseup 3; see t05
# Dark paper, layers, places, the paper, search, all drawings, the menu at the pointer.
key n; see t06
key l; see t07; key Escape k; see t08; key Escape p; see t09; key Escape
key ctrl+f; xdotool type 'welt'; see t10; key Escape
key j; see t11 3; key j
key g; see t12 2; key Escape; click 1000 700 3; see t13; key Escape
key t; see t14; key t n
