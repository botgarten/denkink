#!/bin/sh
# Runs the tests in a Windows test program one after the other, for windows/wine.sh. The computer that is emulated can break
# down on its own, and then the others still run. EACH: how many seconds twelve of them, or one alone, may take.
exe=$1; shift
export WINEDEBUG=-all DISPLAY=:9 TRIAL_PATIENCE=${TRIAL_PATIENCE:-60}
Xvfb :9 > /dev/null 2>&1 &
sleep 1; wineserver -p
wine "$exe" --list 2> /dev/null | tr -d '\r' | sed -n 's/: test$//p' > /tmp/all
[ $# -gt 0 ] && grep -E "$1" /tmp/all > /tmp/some && mv /tmp/some /tmp/all
split -l 12 /tmp/all /tmp/part.
one() {
    out=$(timeout -k 5 ${EACH:-100} wine "$exe" --exact $(cat "$1") --test-threads 2 2>&1 | tr -d '\r')
    printf '%s\n' "$out" | grep -E '^test .* \.\.\. |panicked' 
    wineserver -k 2> /dev/null
    # Those that never came to an end.
    for t in $(cat "$1"); do printf '%s\n' "$out" | grep -q "^test $t .*\.\.\. " || echo "$t" >> /tmp/left; done
}
: > /tmp/left
for p in /tmp/part.*; do one "$p"; done
mv /tmp/left /tmp/again; : > /tmp/left
while read -r t; do echo "$t" > /tmp/single; one /tmp/single; done < /tmp/again
sed 's/^/no end: /' /tmp/left
