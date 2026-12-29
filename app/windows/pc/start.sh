#!/bin/sh
# The first and only program of the PC in ../pc.sh.
export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin HOME=/root DISPLAY=:9
export WINEDEBUG=-all WINEPREFIX=/wine WINEARCH=win64 TRIAL_PATIENCE=400
mount -t proc proc /proc; mount -t sysfs sys /sys; mount -t devtmpfs dev /dev 2> /dev/null
mkdir -p /dev/pts /dev/shm; mount -t devpts pts /dev/pts; mount -t tmpfs shm /dev/shm; mount -t tmpfs tmp /tmp
chmod 1777 /tmp; ip link set lo up; hostname pc
Xvfb :9 > /dev/null 2>&1 &
sleep 3
while read -r t; do
    timeout "$(cat /each)" wine /test.exe --exact "$t" --test-threads 1 < /dev/null 2>&1 | tr -d '\r' | grep '^test \|panicked'
done < /tests
sync; echo o > /proc/sysrq-trigger; sleep 9
