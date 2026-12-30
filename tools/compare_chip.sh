#!/bin/bash
# Compares our YM2612 with ymfm, of which it is a translation: random writes to all its registers, and each sample.
# Usage: tools/compare_chip.sh [SEED]
#
# It needs a C++ compiler and the sources of ymfm (https://github.com/aaronsgiles/ymfm): YMFM=DIRECTORY, or it gets
# them in .tmp/ymfm. It takes some seconds.
set -euo pipefail
cd "$(dirname "$0")/.."
sources=${YMFM:-.tmp/ymfm}
[ -d "$sources" ] || git clone --quiet --depth 1 https://github.com/aaronsgiles/ymfm "$sources"
mkdir -p dumps/chip
cargo build --locked --release --quiet -p port-sor-viewer
g++ -std=c++17 -O2 -I "$sources/src" -o dumps/chip/theirs tools/chip.cpp "$sources"/src/ymfm_{opn,adpcm,ssg}.cpp
for seed in $(seq "${1:-1}" $((${1:-1} + 3))); do
    python3 tools/random_writes.py "$seed" > "dumps/chip/$seed.txt"
    dumps/chip/theirs "dumps/chip/$seed.txt" > "dumps/chip/$seed.theirs" &
    target/release/port-sor-viewer chip "dumps/chip/$seed.txt" > "dumps/chip/$seed.ours" &
done
wait
for seed in $(seq "${1:-1}" $((${1:-1} + 3))); do
    [ -s "dumps/chip/$seed.ours" ] || { echo "nothing came out" >&2; exit 1; }
    cmp "dumps/chip/$seed.ours" "dumps/chip/$seed.theirs"
    echo "ok: $seed: $(wc -l < "dumps/chip/$seed.ours") samples"
done
echo "All the same."
