#!/usr/bin/env bash
# Plays an input script of the first game in MAME and in Genesis Plus GX, and compares them.
# Usage: tools/crosscheck.sh INPUTS FRAMES    (needs roms/sor1.zip and 128 KB in dumps/ per frame)
set -euo pipefail
[[ $# -eq 2 ]] || { sed -n '2,3s/^# //p' "$0" >&2; exit 2; }
root=$(cd "$(dirname "$0")/.." && pwd)
rom=${PORT_SOR_ROM_1:-$root/roms/sor1.zip}
name=$root/dumps/$(basename "$1" .txt)
SOR_WRAM=1 "$root/tools/mame/dump.sh" "$rom" "$1" "$2" "$name.csv"
python3 "$root/tools/refemu/gpgx.py" "$rom" "$1" "$2" "$name.gpgx.wram"
python3 "$root/tools/refemu/compare.py" "$name.csv.wram" "$name.gpgx.wram"
