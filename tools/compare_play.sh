#!/bin/bash
# Compares, step by step, what a player and the enemies do in our engine and in BlastEm: random play with the three
# players in the eight rounds of the first game. All the enemies of a game are of one of the kinds that we have; ENEMY=0x22
# chooses that one, and ENEMY= leaves them alone. With ENEMY=0x25 or 0x26, BEHAVIOR=0x10 has them do what
# they seldom do, with 0x27 BEHAVIOR=2 or 3, and with 0x20 or 0x23, BEHAVIOR=1. Weapons, barrels and the like appear near the player in some of the
# games; THINGS=STEPS says how often in all of them.
# In six more games, one in each of the first rounds, a player goes alone against the enemies of the round, twice as long;
# there the camera and the program of the round are compared too.
# In the last fifteen, three in each round that can be played, ours has only the buttons and the start: in one of them two
# players go together, in another one a player with a single life is asked again and again whether they go on, and in the
# last one, longer, a second player comes in later, and whoever has enough points writes their name at the end.
# Usage: tools/compare_play.sh [SEED [FRAMES]]
#
# It needs tools/refemu/setup.sh and roms/sor1.zip. It writes in dumps/play, and takes about three minutes with four processors.
set -euo pipefail
cd "$(dirname "$0")/.."
export seed=${1:-1} frames=${2:-4000}
export out=dumps/play core=${BLASTEM:-.tmp/blastem/libblastem.so} viewer=target/release/port-sor-viewer
export kind=${ENEMY-all}
mkdir -p "$out"
cargo build --locked --release --quiet -p port-sor-viewer

one() { # PLAYER ROUND
    set -e
    name=$1-$2
    if [ "$1" = alone ]; then
        players=(axel adam blaze)
        tools/refemu/random_inputs.py 1 100 "${players[$(((seed + $2) % 3))]}" > "$out/$name.txt"
        BOT=$((seed * 8 + $2)) ROUND=$2 python3 tools/refemu/play.py "$core" roms/sor1.zip "$out/$name.txt" \
            "$((frames * 2))" "$out/$name.wram"
        "$viewer" play roms/sor1.zip "$out/$name.wram"
        return
    fi
    if [ "$1" = two ] || [ "$1" = asked ] || [ "$1" = joined ]; then
        who=(axel+blaze adam+axel blaze+adam) lives=9,2 continues=0 length=$((frames * 2))
        [ "$1" = two ] || who=(blaze axel adam) lives=0 continues=9
        [ "$1" != joined ] || export JOIN=500 lives=1 continues= length=$((frames * 4))
        tools/refemu/random_inputs.py 1 100 "${who[$(((seed + $2) % 3))]}" > "$out/$name.txt"
        [ -z "$continues" ] || export CONTINUES=$continues
        BOT=$((seed * 8 + $2)) LIVES=$lives LOG_ORDERS=1 ROUND=$2 python3 tools/refemu/play.py "$core" roms/sor1.zip \
            "$out/$name.txt" "$length" "$out/$name.wram"
        "$viewer" game roms/sor1.zip "$out/$name.wram"
        return
    fi
    # Each game has its own script, and one of the kinds of enemies that we have.
    kinds=(0x22 0x21 0x24 0x25 0x26 0x20 0x23 0x27)
    [ "$kind" = all ] && export ENEMY=${kinds[$(((seed + $2 + ${#1}) % 8))]} || export ENEMY=$kind
    # In half of them the player goes nearer to the enemies, and in other half calls the police.
    close=$(((seed + $2) % 2)); close=${close#0}
    police=$(((seed + $2 / 2) % 2)); police=${police#0}
    # In two of each three there are weapons and other things around.
    things=$(((seed + $2 + ${#1}) % 3 * 25))
    tools/refemu/random_inputs.py "$((seed * 8 + $2))" "$((frames / 2))" "$1" ${close:+close} ${police:+police} > "$out/$name.txt"
    ROUND=$2 THINGS=${THINGS-$things} python3 tools/refemu/play.py "$core" roms/sor1.zip "$out/$name.txt" "$frames" "$out/$name.wram"
    "$viewer" play roms/sor1.zip "$out/$name.wram"
}
run() {
    # The emulator writes a lot of its own there.
    if (one "$1" "$2") > "$out/$1-$2.log" 2>&1; then result=ok; else result=FAILED; fi
    # They are large, and can be made again.
    rm -f "$out/$1-$2.wram"
    echo "$result: $1 in round $(($2 + 1)): $(grep -a 'steps played\|its program\|steps the same' "$out/$1-$2.log" | paste -sd ' ' || tail -n 1 "$out/$1-$2.log")"
    [ "$result" = ok ]
}
export -f one run
if printf '%s\n' alone" "{0..5} two" "{0..4} asked" "{0..4} joined" "{0..4} {axel,adam,blaze}" "{0..7} | xargs -P "$(nproc)" -L 1 bash -c 'run "$@" || exit 1' run; then
    echo "All the same."
else
    echo "There are differences: see $out/*.log" >&2
    exit 1
fi
