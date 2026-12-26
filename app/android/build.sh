#!/bin/sh
# Builds target/android/Denkink.apk for phones with an ARM processor. With --install it also goes to the phone that is
# connected, and starts there. With --quick it is built faster, but never measure with that.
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

profile=release install=
for a in "$@"; do
    case $a in
        --quick) profile=quick ;;
        --install) install=yes ;;
        *) sed -n '2,10s/^# \{0,1\}//p' "$0"; exit 2 ;;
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
    "$KOTLIN_HOME/bin/kotlinc" -nowarn -jvm-target 11 -cp "$jar" -d "$classes" "$kotlin"/*.kt android/java/local/denkink/*.kt
fi
# It says much about notes for reflection that it does not know, and nobody here uses.
"$sdk/d8" --release --lib "$jar" --min-api 29 --output "$out/dex" "$classes" "$KOTLIN_HOME/lib/kotlin-stdlib.jar" \
    2> target/android/d8.txt || { cat target/android/d8.txt; exit 1; }

version=$(sed -n '/^\[workspace.package\]/,/^version/s/^version = "\(.*\)"/\1/p' Cargo.toml)
code=$(echo "$version" | awk -F. '{ print $1 * 10000 + $2 * 100 + $3 }')
"$sdk/aapt2" compile --dir android/res -o "$out/res.zip"
"$sdk/aapt2" link -I "$jar" --manifest android/AndroidManifest.xml -o "$out/raw.apk" \
    --version-name "$version" --version-code "$code" "$out/res.zip"
# The library is not compressed, so that the system can use it where it is.
(cd "$out/dex" && zip -q ../raw.apk classes*.dex)
(cd "$out" && zip -q -0 raw.apk lib/arm64-v8a/libdenkink_android.so)
"$sdk/zipalign" -f -P 16 4 "$out/raw.apk" "$out/even.apk"

# The key that every Android tool uses on this computer. Another one could not replace the app that is on the phone.
key=$HOME/.android/debug.keystore
[ -e "$key" ] || keytool -genkeypair -noprompt -keystore "$key" -storepass android -keypass android \
    -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US"
"$sdk/apksigner" sign --ks "$key" --ks-pass pass:android --ks-key-alias androiddebugkey --key-pass pass:android \
    --out target/android/Denkink.apk "$out/even.apk"
ls -lh target/android/Denkink.apk | awk '{ print $NF, $5 }'

if [ -n "$install" ]; then
    adb=$ANDROID_HOME/platform-tools/adb
    "$adb" install -r target/android/Denkink.apk
    "$adb" shell am start -n local.denkink/.DenkinkActivity
fi
