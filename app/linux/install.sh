#!/bin/sh
# Installs Denkink for you alone, into ~/.local. With --remove it goes again, and the drawings stay.
set -eu
cd "$(dirname "$0")"
to=${XDG_DATA_HOME:-$HOME/.local/share}
bin=$HOME/.local/bin
tidy() {
    update-desktop-database "$to/applications" 2> /dev/null || true
    update-mime-database "$to/mime" 2> /dev/null || true
    gtk-update-icon-cache -q "$to/icons/hicolor" 2> /dev/null || true
}
if [ "${1:-}" = --remove ]; then
    rm -f "$bin/denkink" "$to/applications/app.denkink.desktop" "$to/mime/packages/app.denkink.xml"
    find "$to/icons/hicolor" \( -name 'app.denkink.png' -o -name 'application-vnd.denkink.*.png' \) -delete 2> /dev/null || true
    tidy
    echo "Denkink is removed. Your drawings are still in $to/Denkink"
    exit
fi
mkdir -p "$bin" "$to/applications" "$to/mime/packages" "$to/icons"
# A new file, so that a running app keeps its own.
cp bin/denkink "$bin/.denkink.new"
mv "$bin/.denkink.new" "$bin/denkink"
sed "s|^Exec=denkink|Exec=\"$bin/denkink\"|" share/applications/app.denkink.desktop > "$to/applications/app.denkink.desktop"
cp share/mime/packages/app.denkink.xml "$to/mime/packages/"
cp -r share/icons/hicolor "$to/icons/"
tidy
echo "Denkink is installed. It is among your apps, and starts with $bin/denkink"
echo "For drawing on the touchpad, and for how hard a pen is pressed, this has to be allowed once:"
echo "  sudo cp $PWD/lib/udev/rules.d/70-denkink.rules /etc/udev/rules.d/ && sudo udevadm control --reload && sudo udevadm trigger"
