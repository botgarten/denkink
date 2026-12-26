#!/bin/sh
# Makes the key that Denkink for Android is signed with. To be run once, by the person it belongs to. Android only takes
# an update that is signed with the same key, so whoever loses it can never update the app on any phone again.
#
# It asks for a password, which nobody sees and which goes to the keychain of this Mac. The key itself is in a file that
# only opens with that. Both have to be kept somewhere else as well, see the end.
#
#   DENKINK_KEY   where the key is, by default ~/.config/denkink/android.p12. Never in the project
set -eu
key=${DENKINK_KEY:-$HOME/.config/denkink/android.p12}
item=denkink-android-key
export JAVA_HOME="${JAVA_HOME:-$(/usr/libexec/java_home -v 17+ 2>/dev/null || ls -d "$HOME"/.sdkman/candidates/java/21* | tail -1)}"
keytool=$JAVA_HOME/bin/keytool
if [ -e "$key" ]; then
    echo "There is a key already, and it stays as it is: $key" >&2
    exit 1
fi
if security find-generic-password -s "$item" > /dev/null 2>&1; then
    echo "The keychain has a password for a key that is not at $key. Is it somewhere else?" >&2
    exit 1
fi
echo "A password for the key, at least 12 characters, without umlauts. Best let your password manager make one."
echo "Nothing is shown while you type or paste."
# The keychain asks for it itself, so it is never a part of a command.
security add-generic-password -a "$USER" -s "$item" -l "Denkink for Android, key for signing" -w
DENKINK_KEY_PASSWORD=$(security find-generic-password -s "$item" -w)
export DENKINK_KEY_PASSWORD
give_up() {
    security delete-generic-password -s "$item" > /dev/null 2>&1 || true
    echo "$1 Nothing was made. Start again." >&2
    exit 1
}
[ ${#DENKINK_KEY_PASSWORD} -ge 12 ] || give_up "That was shorter than 12 characters."
# The keychain hands anything else back as numbers, and what was written down would not open the key.
if security find-generic-password -s "$item" -g 2>&1 > /dev/null | grep -q '^password: 0x'; then
    give_up "Only letters without accents, digits and plain signs, please: no umlauts."
fi
umask 077
mkdir -p "$(dirname "$key")"
"$keytool" -genkeypair -noprompt -storetype PKCS12 -keystore "$key.part" -alias denkink -keyalg RSA -keysize 4096 \
    -sigalg SHA256withRSA -validity 18250 -dname "CN=Denkink" \
    -storepass:env DENKINK_KEY_PASSWORD 2> /dev/null || { rm -f "$key.part"; give_up "The key could not be made."; }
mv "$key.part" "$key"
echo
echo "The key is there: $key"
"$keytool" -list -v -keystore "$key" -alias denkink -storepass:env DENKINK_KEY_PASSWORD 2> /dev/null | grep 'SHA256:' | head -1
echo
echo "Now keep both of these outside of this Mac, for example in your password manager:"
echo "  1. the file $key"
echo "  2. its password"
