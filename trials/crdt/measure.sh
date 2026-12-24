#!/bin/sh
# All measurements, one after the other, each in a process of its own: about 12 minutes for a round,
# most of it for automerge.
#   [DATA=hand] [SKIP=automerge] ./measure.sh [STROKES] [FOLDER] [LAST ROUND] [FIRST ROUND]
cd "$(dirname "$0")" || exit 1
n=${1:-100000} out=${2:-results} last=${3:-1} first=${4:-1}
cargo build --release || exit 1
t=target/release/crdt-trial
for r in $(seq "$first" "$last"); do
    mkdir -p "$out/$r"
    for s in ${DATA:-hand generated}; do
        $t app $s "$n" 2>/dev/null > "$out/$r/$s-app.json"
        for w in "own parts" "loro whole" "loro parts" "automerge whole" "automerge parts" "yrs whole" "yrs parts"; do
            case $w in "${SKIP:-nothing}"*) continue ;; esac
            # shellcheck disable=SC2086
            $t run $w $s "$n" 2>/dev/null > "$out/$r/$s-$(echo $w | tr ' ' -).json" || echo "$w $s: failed"
        done
    done
done
