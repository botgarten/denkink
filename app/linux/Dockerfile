# Builds and tests Denkink for Linux and Windows on any computer that has Docker, see docs/linux-windows.md.
# Nothing of it is needed to run the app.
FROM rust:1.100-trixie
RUN dpkg --add-architecture amd64 && dpkg --add-architecture arm64 && apt-get update \
 && apt-get install -y --no-install-recommends \
    cmake nasm pkg-config \
    g++-x86-64-linux-gnu g++-aarch64-linux-gnu g++-mingw-w64-x86-64-posix binutils-mingw-w64-x86-64 \
    libwayland-client0 libwayland-cursor0 libxkbcommon0 libxkbcommon-x11-0 libx11-6 libx11-xcb1 libxcb1 libxcursor1 libxi6 libxrandr2 \
    libvulkan1 mesa-vulkan-drivers vulkan-tools \
    libasound2t64 libpulse0 pulseaudio pulseaudio-utils \
    xvfb xauth xdotool xclip x11-utils imagemagick weston dbus dbus-x11 xdg-utils desktop-file-utils shared-mime-info \
    fonts-noto-core fonts-noto-color-emoji curl libheif1 libheif-plugin-libde265 libheif-plugin-x265 libheif-examples \
    openbox gcc libc6-dev linux-libc-dev nsis icoutils librsvg2-bin rpm \
 && rm -rf /var/lib/apt/lists/*
RUN rustup target add x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-pc-windows-gnu
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc-posix \
    CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc-posix \
    CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-g++-posix
# Nobody has the C++ library of this compiler on Windows, so it goes into the app.
ENV CXXSTDLIB_x86_64_pc_windows_gnu=static=stdc++ \
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-L native=/usr/lib/gcc/x86_64-w64-mingw32/14-posix -C link-arg=-l:libwinpthread.a"
WORKDIR /src/app
