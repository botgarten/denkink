# Runs the Windows app and its tests without Windows, with Wine and a graphics chip that is computed, see
# docs/linux-windows.md. The newest Wine, because older ones cannot translate our shaders. It is slow, and no proof for how fast
# the app is on Windows.
FROM --platform=linux/amd64 debian:sid
RUN dpkg --add-architecture i386 && apt-get update && apt-get install -y --no-install-recommends \
    wine wine64 libvkd3d1 libvulkan1 mesa-vulkan-drivers vulkan-tools \
    xvfb xauth xdotool imagemagick openbox pulseaudio pulseaudio-utils \
    fonts-noto-core fonts-noto-color-emoji ca-certificates cabextract python3-fonttools \
 && rm -rf /var/lib/apt/lists/*
# On Windows, the font with the emojis is called so, and Rune asks for this name.
COPY emoji-font.py /emoji-font.py
RUN python3 /emoji-font.py /usr/share/fonts/truetype/noto/NotoColorEmoji.ttf /usr/share/fonts/truetype/seguiemj.ttf
ENV WINEDEBUG=-all WINEPREFIX=/wine WINEARCH=win64
RUN xvfb-run -a sh -c 'wineboot -i && wineserver -w'
WORKDIR /src/app
