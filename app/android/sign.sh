#!/bin/sh
# Signs an app for Android: sign.sh FROM TO [--from-test-key]
#
# With the key from key.sh, if there is one, and else with the one for testing that every Android tool uses on this
# computer. --from-test-key: also for phones that still have Denkink with the key for testing. That key vouches for the
# new one then, so nothing has to be installed anew. Not for apps that go to others: they would trust the key for
# testing, too.
#
#   DENKINK_KEY            see key.sh. "test" signs with the key for testing
#   DENKINK_KEY_PASSWORD   by default it comes from the keychain
set -eu
from=$1 to=$2 change=${3:-}
signer=$(ls -d "${ANDROID_HOME:?}"/build-tools/*/ | sort -V | tail -1)apksigner
key=${DENKINK_KEY:-$HOME/.config/denkink/android.p12}
test=$HOME/.android/debug.keystore
[ -e "$test" ] || keytool -genkeypair -noprompt -keystore "$test" -storepass android -keypass android \
    -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US"
with_test="--ks $test --ks-pass pass:android --ks-key-alias androiddebugkey --key-pass pass:android"
if [ "$key" = test ] || { [ ! -e "$key" ] && [ -z "${DENKINK_KEY:-}" ]; }; then
    # shellcheck disable=SC2086
    "$signer" sign $with_test --out "$to" "$from"
    echo "signed with the key for testing"
    exit
fi
[ -e "$key" ] || { echo "there is no key at $key" >&2; exit 1; }
if [ -z "${DENKINK_KEY_PASSWORD:-}" ]; then
    DENKINK_KEY_PASSWORD=$(security find-generic-password -s denkink-android-key -w)
fi
export DENKINK_KEY_PASSWORD
if [ "$change" = --from-test-key ]; then
    line=$(mktemp -d)
    trap 'rm -rf "$line"' EXIT
    # shellcheck disable=SC2086
    "$signer" rotate --out "$line/line" --old-signer $with_test \
        --new-signer --ks "$key" --ks-pass env:DENKINK_KEY_PASSWORD --ks-key-alias denkink
    # shellcheck disable=SC2086
    "$signer" sign $with_test --next-signer --ks "$key" --ks-pass env:DENKINK_KEY_PASSWORD --ks-key-alias denkink \
        --lineage "$line/line" --rotation-min-sdk-version 28 --out "$to" "$from"
    echo "signed with the own key, for which the one for testing vouches"
else
    "$signer" sign --ks "$key" --ks-pass env:DENKINK_KEY_PASSWORD --ks-key-alias denkink --out "$to" "$from"
    echo "signed with the own key"
fi
