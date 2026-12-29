#!/bin/sh
# Runs what follows on a screen that only exists in memory: linux/in.sh sh linux/screen.sh SHOT.png SECONDS denkink --try
# After so many seconds a picture of it is taken, and the app ends. ACT: what `xdotool` does before that.
set -eu
shot=$1 wait=$2
shift 2
export DISPLAY=:7 XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/tmp/run} HOME=${HOME:-/root}
mkdir -p -m 700 "$XDG_RUNTIME_DIR"
Xvfb :7 -screen 0 "${SIZE:-1400x900}x24" > /tmp/xvfb.log 2>&1 &
x=$!
sleep 1
${WM:-openbox} > /tmp/wm.log 2>&1 &
wm=$!
sleep 1
dbus-run-session -- "$@" > /tmp/app.out 2>&1 &
app=$!
sleep "$wait"
if [ -n "${ACT:-}" ]; then sh -c "$ACT" || true; sleep 2; fi
import -window root "$shot"
kill "$app" 2> /dev/null || true
wait "$app" 2> /dev/null || true
kill "$wm" "$x"
cat /tmp/app.out
