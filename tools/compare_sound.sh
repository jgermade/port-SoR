#!/bin/bash
# Compares what our sound driver writes to the chips, and all that it keeps in memory, with the original in MAME: all the
# music of the first game with random hits and shouts, and what the game asks for in its titles and its demo.
# Usage: tools/compare_sound.sh [SEED]
#
# It needs MAME and roms/sor1.zip. It writes in dumps/sound, and takes less than a minute with four processors.
set -euo pipefail
cd "$(dirname "$0")/.."
export seed=${1:-1} out=$PWD/dumps/sound mame=${MAME:-$(command -v mame || echo /usr/games/mame)}
export root=$PWD viewer=$PWD/target/release/port-sor-viewer parts=8
mkdir -p "$out"
cargo build --locked --release --quiet -p port-sor-viewer

run() { # PART, or `game` for what the game asks for
    set -e
    orders= frames=4000
    [ "$1" = game ] || read -r orders frames < <("$root/tools/random_orders.py" "$seed" "$1" "$parts")
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    cd "$work"
    HOME=$work XDG_RUNTIME_DIR=$work SOR_OUT=$out/$1 SOR_FRAMES=$frames SOR_ORDERS=$orders \
        "$mame" genesis -cart "$root/roms/sor1.zip" \
        -video none -sound none -nothrottle -skip_gameinfo -seconds_to_run $((frames / 59 + 5)) \
        -keyboardprovider none -mouseprovider none -joystickprovider none -lightgunprovider none \
        -cfg_directory "$work/cfg" -nvram_directory "$work/nvram" \
        -autoboot_delay 0 -autoboot_script "$root/tools/mame/sound.lua" > "$out/$1.mame.log" 2>&1 || true
    if "$viewer" driver "$root/roms/sor1.zip" "$out/$1" > "$out/$1.log" 2>&1; then result=ok; else result=FAILED; fi
    echo "$result: $1: $(tail -n 2 "$out/$1.log" | paste -sd ' ')"
    [ "$result" = ok ]
}
export -f run
if { echo game; seq 0 $((parts - 1)); } | xargs -P "$(nproc)" -n 1 bash -c 'run "$@" || exit 1' run; then
    echo "All the same."
else
    echo "There are differences: see $out/*.log" >&2
    exit 1
fi
