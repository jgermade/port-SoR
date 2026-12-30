#!/bin/bash
# Compares our graphics of the first game with BlastEm: the three players in the first round, and the backgrounds of
# the eight rounds. Usage: tools/compare_graphics.sh [INPUTS FRAMES]
#
# INPUTS has to choose Axel in a line `100 102 p1_right`, which is changed for the others.
# It needs tools/refemu/setup.sh and roms/sor1.zip. It writes in dumps/graphics, and takes less than a minute.
set -euo pipefail
cd "$(dirname "$0")/.."
inputs=${1:-tools/mame/inputs/round-1.txt}
frames=${2:-6000}
out=dumps/graphics
core=${BLASTEM:-.tmp/blastem/libblastem.so}
viewer=target/release/port-sor-viewer
mkdir -p "$out"
choice='^100 102 p1_right\b.*$'
grep -Eq "$choice" "$inputs" || { echo "$inputs does not choose Axel" >&2; exit 1; }
cp "$inputs" "$out/axel.txt"
sed -E "s/$choice/# Nothing: Adam is the first one./" "$inputs" > "$out/adam.txt"
sed -E "s/$choice/100 102 p1_right\n115 117 p1_right/" "$inputs" > "$out/blaze.txt"
cargo build --locked --release --quiet -p port-sor-viewer

player() {
    SCENES=1:$((frames - 2)):60 python3 tools/refemu/play.py "$core" roms/sor1.zip "$out/$1.txt" "$frames" "$out/$1.wram"
    "$viewer" sprites roms/sor1.zip "$out/$1.wram"
    "$viewer" pictures roms/sor1.zip "$out/$1.wram.scenes"
}
round() {
    ROUND=$1 SCENES=1440:3400:60 python3 tools/refemu/play.py "$core" roms/sor1.zip "$out/axel.txt" 3450 "$out/round-$1.wram"
    "$viewer" backgrounds roms/sor1.zip "$out/round-$1.wram.scenes"
}

"$viewer" drawings roms/sor1.zip
failed=0
check() { # NAME PROCESS
    wait "$2" || { failed=1; echo "FAILED: $1"; }
    # The emulator writes a lot of its own there.
    grep -E 'differ|changed|not in|other|error|Error|another' "$out/$1.log" || true
}
for names in "axel adam blaze" "0 1 2 3" "4 5 6 7"; do
    processes=()
    for name in $names; do
        case $name in [0-7]) work=round ;; *) work=player ;; esac
        (set -e; "$work" "$name") > "$out/$name.log" 2>&1 &
        processes+=("$!")
    done
    i=0
    for name in $names; do check "$name" "${processes[i]}"; i=$((i + 1)); done
done
# They are large, and only the program needs them.
rm -f "$out"/*.wram "$out"/*.scenes
[ "$failed" = 0 ] && echo "All the same." || { echo "There are differences: see $out/*.log" >&2; exit 1; }
