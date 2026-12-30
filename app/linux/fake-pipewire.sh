#!/bin/sh
# Gives a computer PipeWire with a camera that shows a moving picture, as `libcamera` does for real ones, and runs what follows:
# linux/in.sh sh linux/fake-pipewire.sh cargo test -p denkink-core -- --ignored pipewire_gives
set -eu
which wireplumber > /dev/null || {
    apt-get update && apt-get install -y --no-install-recommends pipewire wireplumber pipewire-bin libspa-0.2-modules
} > /dev/null 2>&1
export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/tmp/run}
mkdir -p -m 700 "$XDG_RUNTIME_DIR" /tmp/pw
sed -e 's|#videotestsrc |videotestsrc |' \
    -e 's|#{ factory = spa-node-factory .*videotestsrc.*|{ factory = spa-node-factory args = { factory.name = videotestsrc node.name = camera node.description = Camera media.class = Video/Source media.role = Camera node.param.Props = { patternType = 1 } } }|' \
    /usr/share/pipewire/pipewire.conf > /tmp/pw/pipewire.conf
cat > /tmp/pw/run.sh <<'R'
pipewire -c /tmp/pw/pipewire.conf > /tmp/pw/log 2>&1 &
sleep 1; wireplumber > /tmp/pw/wp.log 2>&1 &
sleep 2
"$@"
R
exec dbus-run-session sh /tmp/pw/run.sh "$@"
