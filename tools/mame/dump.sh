#!/usr/bin/env bash
# Replays an input script in MAME and writes the state of the game on every frame. The reference is
# not this one but tools/refemu: MAME is here for its pictures and to watch the program from Lua.
#
# Usage: tools/mame/dump.sh ROM INPUTS FRAMES OUT.csv
# Optional environment: SOR_WRAM, SOR_SNAPS (see dump.lua) and MAME.
# Pictures go in OUT.csv.snap/. What it writes comes from the ROM: keep it in dumps/ or .tmp/.
set -euo pipefail

[[ $# -eq 4 ]] || { sed -n '2,7s/^# \{0,1\}//p' "$0" >&2; exit 2; }
root=$(cd "$(dirname "$0")/../.." && pwd)
mame=${MAME:-$(command -v mame || echo /usr/games/mame)}
rom=$(realpath "$1") inputs=$(realpath "$2") frames=$3 out=$(realpath -m "$4")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$(dirname "$out")"
rm -f "$out"

# A fresh, empty state directory on every run keeps dumps reproducible.
cd "$work"
HOME=$work XDG_RUNTIME_DIR=$work SOR_INPUTS=$inputs SOR_FRAMES=$frames SOR_OUT=$out \
  "$mame" genesis -cart "$rom" \
  -video none -sound none -nothrottle -skip_gameinfo -seconds_to_run $((frames / 59 + 5)) \
  -keyboardprovider none -mouseprovider none -joystickprovider none -lightgunprovider none \
  -cfg_directory "$work/cfg" -nvram_directory "$work/nvram" -snapshot_directory "$out.snap" \
  -autoboot_delay 0 -autoboot_script "$root/tools/mame/dump.lua" > "$work/log" 2>&1 || true

if grep -q '^dump.lua:' "$work/log" || [[ $(tail -1 "$out" 2>/dev/null | cut -d, -f1) != "$frames" ]]; then
  cat "$work/log" >&2
  exit 1
fi
