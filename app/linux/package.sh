#!/bin/sh
# Builds what others get for Linux, for PCs and for ARM: a .deb, an .rpm and an archive for everything else, into
# target/download. Needs Docker. The app is built on an old Debian, so that it runs on systems from 2020 on.
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n '/^\[workspace.package\]/,/^version/s/^version = "\(.*\)"/\1/p' Cargo.toml)
if [ "${1:-}" != inside ]; then
    # The folders of this computer are not in it: they are those of the container.
    DENKINK_IMAGE=denkink-old DENKINK_DOCKER="-e CARGO_TARGET_DIR=/target/old" linux/in.sh sh -ec '
        for t in x86_64 aarch64; do cargo build --release -p denkink --target "$t-unknown-linux-gnu"; done'
    exec linux/in.sh sh linux/package.sh inside
fi

out=target/download
mkdir -p "$out"
for cpu in x86_64 aarch64; do
    target=$cpu-unknown-linux-gnu
    root=/tmp/$cpu/root
    rm -rf "/tmp/$cpu" && mkdir -p "$root"
    strip=$cpu-linux-gnu-strip
    put() { install -D -m "$1" "$2" "$root/usr/$3"; }
    "$strip" -o /tmp/denkink "/target/old/$target/release/denkink"
    put 755 /tmp/denkink bin/denkink
    put 644 linux/app.denkink.desktop share/applications/app.denkink.desktop
    put 644 linux/app.denkink.mime.xml share/mime/packages/app.denkink.xml
    put 644 linux/70-denkink.rules lib/udev/rules.d/70-denkink.rules
    for size in 16 32 48 64 128 256; do
        for icon in denkink:apps/app.denkink drawing:mimetypes/application-vnd.denkink.drawing \
            denkink:mimetypes/application-vnd.denkink.invitation; do
            convert "linux/icons/${icon%%:*}.png" -resize "${size}x$size" /tmp/icon.png
            put 644 /tmp/icon.png "share/icons/hicolor/${size}x$size/${icon#*:}.png"
        done
    done
    python3 licenses.py denkink "$target" > /tmp/copyright
    put 644 /tmp/copyright share/doc/denkink/copyright

    # The archive, with a script that puts it into the home folder.
    name=Denkink-$version-linux-$cpu
    mkdir -p "/tmp/$cpu/$name"
    cp -r "$root/usr/." "/tmp/$cpu/$name/"
    install -m 755 linux/install.sh "/tmp/$cpu/$name/install.sh"
    tar -C "/tmp/$cpu" --owner 0 --group 0 -czf "$out/$name.tar.gz" "$name"

    # Debian, Ubuntu, Mint. What is only suggested: the app starts without it, and says what is missing.
    deb=amd64; [ "$cpu" = aarch64 ] && deb=arm64
    mkdir "$root/DEBIAN"
    cat > "$root/DEBIAN/control" <<END
Package: denkink
Version: $version
Architecture: $deb
Maintainer: deemkeen (botgarten) <deemkeen@users.noreply.github.com>
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: libc6 (>= 2.31), libstdc++6, libgcc-s1, libvulkan1, libfontconfig1, libxkbcommon0, curl
Recommends: mesa-vulkan-drivers, libxkbcommon-x11-0, libwayland-client0, libpulse0 | libasound2 | libasound2t64, libheif1, libpipewire-0.3-0 | libpipewire-0.3-0t64, fonts-noto-color-emoji, xdg-desktop-portal | zenity
Section: graphics
Priority: optional
Homepage: https://denkink.app
Description: endless canvas for notes and ideas
 Sketch something, zoom into it, and go on thinking inside of it. Alone,
 with friends, or with a few agents that sit down at the same table.
END
    printf '#!/bin/sh\nset -e\nif command -v udevadm > /dev/null; then udevadm control --reload || true; udevadm trigger --subsystem-match=input || true; fi\n' > "$root/DEBIAN/postinst"
    chmod 755 "$root/DEBIAN/postinst"
    dpkg-deb --root-owner-group -Zxz --build "$root" "$out/$name.deb" > /dev/null
    rm -r "$root/DEBIAN"

    # Fedora, openSUSE. The names of what it needs are those of the libraries, which are the same everywhere.
    cat > /tmp/denkink.spec <<END
Name: denkink
Version: $version
Release: 1
Summary: Endless canvas for notes and ideas
License: AGPL-3.0-only
URL: https://denkink.app
Requires: curl libvulkan.so.1()(64bit) libfontconfig.so.1()(64bit) libxkbcommon.so.0()(64bit)
Recommends: mesa-vulkan-drivers libheif.so.1()(64bit) libpipewire-0.3.so.0()(64bit) libxkbcommon-x11.so.0()(64bit)
%global __strip /bin/true
%global _build_id_links none
%description
Sketch something, zoom into it, and go on thinking inside of it. Alone, with friends, or with a few agents that sit down
at the same table.
%post
if command -v udevadm > /dev/null; then udevadm control --reload || :; udevadm trigger --subsystem-match=input || :; fi
%files
/usr/bin/denkink
/usr/lib/udev/rules.d/70-denkink.rules
/usr/share/applications/app.denkink.desktop
/usr/share/mime/packages/app.denkink.xml
/usr/share/icons/hicolor/*/*/*
%doc /usr/share/doc/denkink
END
    rpmbuild -bb --quiet --target "$cpu" --buildroot "$root" --define "_topdir /tmp/$cpu/rpm" /tmp/denkink.spec
    cp "/tmp/$cpu/rpm/RPMS/$cpu/"*.rpm "$out/$name.rpm"
done
desktop-file-validate linux/app.denkink.desktop
ls -la "$out"
