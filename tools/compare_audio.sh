#!/bin/bash
# Compares what is heard: each hit, shout and piece of music of the first game, in BlastEm and in ours.
# Usage: tools/compare_audio.sh
#
# It needs python3 with numpy, roms/sor1.zip and BlastEm as in tools/compare_play.sh. It writes in dumps/audio (1 GB, which goes
# away at the end but for the sounds), and takes half a minute with four processors.
set -euo pipefail
cd "$(dirname "$0")/.."
export core=${REFERENCE_CORE:-$PWD/.tmp/blastem/libblastem.so} out=$PWD/dumps/audio viewer=$PWD/target/release/port-sor-viewer
[ -f "$core" ] || { echo "BlastEm is not in $core: see tools/compare_play.sh" >&2; exit 1; }
mkdir -p "$out"
cargo build --locked --release --quiet -p port-sor-viewer
: > "$out/none.txt" # No inputs.

run() { # NAME FIRST COUNT FRAMES: orders from FIRST on, one every FRAMES
    set -e
    # From here to frame 2811 the game does not load anything, which would stop its sound driver for some frames.
    orders=$(for ((i = 0; i < $3; i++)); do printf '%d:%x\n' $((950 + $4 * i)) $(($2 + i)); done | paste -sd,)
    frames=$((950 + $4 * $3))
    rm -f "$out/$1.theirs.wav" "$out/$1.ours.wav"
    ORDERS=$orders SOUND=$out/$1.theirs.wav python3 tools/refemu/play.py "$core" roms/sor1.zip "$out/none.txt" "$frames" \
        "$out/$1.wram" > "$out/$1.blastem.log" 2>&1
    rm -f "$out/$1.wram"
    IFS=, read -ra list <<< "$orders"
    "$viewer" record roms/sor1.zip "$out/$1.ours.wav" "${list[@]}" "$frames"
    python3 tools/compare_audio.py "$out/$1.ours.wav" "$out/$1.theirs.wav" "$orders" > "$out/$1.log" 2>&1 || {
        echo "FAILED: $1"
        cat "$out/$1.log"
        exit 1
    }
    echo "ok: $1: $(tail -n 1 "$out/$1.log")"
}
export -f run
if printf '%s\n' "hits-1 0xA0 30 60" "hits-2 0xBE 30 60" "music-1 0x81 3 600" "music-2 0x84 3 600" "music-3 0x87 3 600" \
    "music-4 0x8A 3 600" "music-5 0x8D 3 600" "music-6 0x90 2 600" | xargs -P "$(nproc)" -L 1 bash -c 'run "$@" || exit 1' run; then
    echo "They sound the same."
else
    echo "There are differences: see $out" >&2
    exit 1
fi
