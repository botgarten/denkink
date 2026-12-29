#!/bin/sh
# Gives a computer without sound a loudspeaker and a microphone that hears it, as on a table, and runs what follows:
# linux/in.sh sh linux/sound.sh cargo test -p denkink-core -- --ignored the_loudspeaker_does_not
set -eu
export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/tmp/run}
mkdir -p -m 700 "$XDG_RUNTIME_DIR"
pulseaudio --daemonize=yes --exit-idle-time=-1 -n \
    -L "module-native-protocol-unix" \
    -L "module-null-sink sink_name=loudspeaker rate=48000" \
    -L "module-remap-source source_name=microphone master=loudspeaker.monitor" 2> /dev/null
pactl set-default-sink loudspeaker
pactl set-default-source microphone
pactl set-source-volume microphone 45%
"$@"
