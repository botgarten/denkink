#!/bin/sh
# Builds target/android/Denkink.apk for phones with an ARM processor. With --install it also goes to the phone that is
# connected, and starts there. With --quick it is built faster, but never measure with that. Which key it is signed with,
# and what --from-test-key does, is in sign.sh.
#
# --with-move: once, for a phone that has the app under its old name, local.denkink. This one can take over what that has,
# and target/android/Denkink-old.apk takes the place of the old one and hands it over. Not for apps that go to others.
#
# What it needs, and where it looks for it if nothing is set:
#   ANDROID_HOME   the SDK with build-tools, a platform, platform-tools and the NDK
#   KOTLIN_HOME    the compiler for the few lines that have to be Kotlin
#   RUST_ANDROID   the folder bin of a Rust that knows aarch64-linux-android
#   JAVA_HOME      17 or later
set -eu
cd "$(dirname "$0")/.."
tools=$HOME/.local/share/denkink-tools
last() { ls -d "$@" 2>/dev/null | sort -V | tail -1; }
export ANDROID_HOME="${ANDROID_HOME:-/opt/homebrew/share/android-commandlinetools}"
KOTLIN_HOME="${KOTLIN_HOME:-$(last "$tools"/kotlin/*/)}"
RUST_ANDROID="${RUST_ANDROID:-$(last "$tools"/rustup/toolchains/*/bin)}"
export JAVA_HOME="${JAVA_HOME:-$(/usr/libexec/java_home -v 17+ 2>/dev/null || last "$HOME"/.sdkman/candidates/java/21*)}"
export PATH="$RUST_ANDROID:$JAVA_HOME/bin:$PATH"
sdk=$(last "$ANDROID_HOME"/build-tools/*/)
jar=$(last "$ANDROID_HOME"/platforms/*/)/android.jar
ndk=$(last "$ANDROID_HOME"/ndk/*/toolchains/llvm/prebuilt/*/bin)

profile=release install= change= move=
for a in "$@"; do
    case $a in
        --quick) profile=quick ;;
        --install) install=yes ;;
        --from-test-key) change=$a ;;
        --with-move) move=yes ;;
        *) sed -n '2,14s/^# \{0,1\}//p' "$0"; exit 2 ;;
    esac
done

export CC_aarch64_linux_android="$ndk/aarch64-linux-android29-clang"
export AR_aarch64_linux_android="$ndk/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ndk/aarch64-linux-android29-clang"
cargo build --offline --profile "$profile" -p denkink-android --lib \
    --target aarch64-linux-android --target-dir target/android
lib=target/android/aarch64-linux-android/$profile/libdenkink_android.so

out=target/android/apk
rm -rf "$out"
mkdir -p "$out/dex" "$out/lib/arm64-v8a"
"$ndk/llvm-strip" --strip-debug -o "$out/lib/arm64-v8a/libdenkink_android.so" "$lib"

# The part of Rune that is Kotlin, from the same version as the rest of it, and ours. It hardly ever changes.
rune=$(cargo metadata --offline --format-version 1 --filter-platform aarch64-linux-android |
    python3 -c 'import json, sys; print(next(p["manifest_path"] for p in json.load(sys.stdin)["packages"] if p["name"] == "rune"))')
kotlin="$(dirname "$rune")/android/src/main/java/dev/rune"
classes=target/android/classes.jar
if [ ! -e "$classes" ] || [ -n "$(find "$kotlin" android/java -name '*.kt' -newer "$classes")" ]; then
    "$KOTLIN_HOME/bin/kotlinc" -nowarn -jvm-target 11 -cp "$jar" -d "$classes" "$kotlin"/*.kt android/java/app/denkink/*.kt
fi
manifest=android/AndroidManifest.xml moves=
if [ -n "$move" ]; then
    rm -rf "$out/move" && mkdir -p "$out/move/new" "$out/move/old" "$out/move/dex"
    javac -nowarn -source 11 -target 11 -Xlint:-options -cp "$jar:$classes" -d "$out/move/new" android/move/Take.java
    javac -nowarn -source 11 -target 11 -Xlint:-options -cp "$jar" -d "$out/move/old" android/move/Give.java android/move/Move.java
    moves=$(find "$out/move/new" -name '*.class')
    manifest=$out/move/AndroidManifest.xml
    activity='<activity android:name="app.denkink.Take" android:exported="true" android:process=":take" />'
    queries='<queries><provider android:authorities="local.denkink.move" /></queries>'
    sed -e "s#<!-- move -->#$activity#" -e "s#^    <application#    $queries&#" android/AndroidManifest.xml > "$manifest"
fi
# It says much about notes for reflection that it does not know, and nobody here uses.
# shellcheck disable=SC2086
"$sdk/d8" --release --lib "$jar" --min-api 29 --output "$out/dex" "$classes" $moves "$KOTLIN_HOME/lib/kotlin-stdlib.jar" \
    2> target/android/d8.txt || { cat target/android/d8.txt; exit 1; }

version=$(sed -n '/^\[workspace.package\]/,/^version/s/^version = "\(.*\)"/\1/p' Cargo.toml)
code=$(echo "$version" | awk -F. '{ print $1 * 10000 + $2 * 100 + $3 }')
mkdir -p "$out/assets"
python3 licenses.py denkink-android aarch64-linux-android --also "$KOTLIN_HOME/license" > "$out/assets/licenses.txt"
"$sdk/aapt2" compile --dir android/res -o "$out/res.zip"
"$sdk/aapt2" link -I "$jar" --manifest "$manifest" -A "$out/assets" -o "$out/raw.apk" \
    --version-name "$version" --version-code "$code" "$out/res.zip"
# The library is not compressed, so that the system can use it where it is.
(cd "$out/dex" && zip -q ../raw.apk classes*.dex)
(cd "$out" && zip -q -0 raw.apk lib/arm64-v8a/libdenkink_android.so)
"$sdk/zipalign" -f -P 16 4 "$out/raw.apk" "$out/even.apk"

sh android/sign.sh "$out/even.apk" target/android/Denkink.apk $change
ls -lh target/android/Denkink.apk | awk '{ print $NF, $5 }'
if [ -n "$move" ]; then
    # shellcheck disable=SC2046
    "$sdk/d8" --release --lib "$jar" --min-api 29 --output "$out/move/dex" $(find "$out/move/old" -name '*.class')
    "$sdk/aapt2" link -I "$jar" --manifest android/move/AndroidManifest.xml -o "$out/move/raw.apk" \
        --version-name "$version" --version-code "$code" "$out/res.zip"
    (cd "$out/move/dex" && zip -q ../raw.apk classes.dex)
    "$sdk/zipalign" -f 4 "$out/move/raw.apk" "$out/move/even.apk"
    sh android/sign.sh "$out/move/even.apk" target/android/Denkink-old.apk $change
    ls -lh target/android/Denkink-old.apk | awk '{ print $NF, $5 }'
fi

if [ -n "$install" ]; then
    adb=$ANDROID_HOME/platform-tools/adb
    "$adb" install -r target/android/Denkink.apk
    "$adb" shell am start -n app.denkink/.DenkinkActivity
fi
