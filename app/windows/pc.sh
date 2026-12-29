#!/bin/sh
# Runs tests on a whole PC that is emulated, with Wine: windows/pc.sh /target/wine/.../denkink_core-....exe TEST...
# About twenty times slower than a real one. Only for tests in which computers connect: on a Mac with an Apple chip, the
# emulator that Docker uses breaks down there. SECONDS_EACH: how long one may take.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
exe=$1; shift
docker image inspect denkink-wine > /dev/null 2>&1 || docker build --platform linux/amd64 -t denkink-wine "$here"
docker build -q --platform linux/amd64 -t denkink-pc -f "$here/pc/Dockerfile" "$here/pc" > /dev/null
docker build -q -t denkink-qemu -f "$here/pc/Dockerfile.qemu" "$here/pc" > /dev/null
docker volume create denkink-pc > /dev/null
box=$(docker create --platform linux/amd64 denkink-pc)
docker export "$box" | docker run --rm -i -v denkink-pc:/vm -v denkink-target:/target:ro denkink-qemu sh -c "
    rm -rf /vm/root; mkdir /vm/root; tar xf - -C /vm/root; cp $exe /vm/root/test.exe
    cp /vm/root/boot/vmlinuz* /vm/kernel; cp /vm/root/boot/initrd* /vm/initrd
    printf '%s\n' $* > /vm/root/tests; echo ${SECONDS_EACH:-2400} > /vm/root/each"
docker rm "$box" > /dev/null
exec docker run --rm -v denkink-pc:/vm denkink-qemu sh -c '
    rm -f /vm/disk; mke2fs -q -t ext4 -d /vm/root /vm/disk 9G
    qemu-system-x86_64 -machine q35 -accel tcg,thread=multi,tb-size=1024 -cpu max -smp 8 -m 8G -kernel /vm/kernel \
        -initrd /vm/initrd -append "root=/dev/vda rw console=ttyS0 quiet init=/start.sh mitigations=off" \
        -drive file=/vm/disk,format=raw,if=virtio,cache=unsafe -nic user,model=virtio-net-pci -nographic -no-reboot'
