#!/bin/sh
# Shows a Windows program on a screen that only exists in memory: windows/wine.sh windows/screen.sh SHOT.png SECONDS PROGRAM.exe
# ACT: what `xdotool` does before the picture is taken. What it said is printed at the end.
shot=$1 wait=$2; shift 2
export DISPLAY=:7 WINEDEBUG=${WINEDEBUG:--all}
Xvfb :7 -screen 0 1400x900x24 > /dev/null 2>&1 &
sleep 1
openbox > /dev/null 2>&1 &
wine "$@" > /tmp/app.out 2>&1 &
sleep "$wait"
if [ -n "${ACT:-}" ]; then sh -c "$ACT"; sleep 2; fi
import -window root "$shot"
cat /tmp/app.out /wine/drive_c/users/*/AppData/Local/Denkink/Denkink.log 2> /dev/null
wineserver -k
