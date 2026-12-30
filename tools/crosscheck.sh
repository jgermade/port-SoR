#!/usr/bin/env bash
# Plays an input script of the first game in BlastEm, the reference, and compares it with Genesis Plus
# GX and MAME.
# Usage: tools/crosscheck.sh INPUTS FRAMES
# Needs roms/sor1.zip, what tools/refemu/setup.sh prepares, and 200 KB in dumps/ per frame. GPGX and
# BLASTEM point to other files for the cores.
set -euo pipefail
[[ $# -eq 2 ]] || { sed -n '2,6s/^# //p' "$0" >&2; exit 2; }
root=$(cd "$(dirname "$0")/.." && pwd)
rom=${PORT_SOR_ROM_1:-$root/roms/sor1.zip}
name=$root/dumps/$(basename "$1" .txt)
declare -A cores=(
  [gpgx]=${GPGX:-/usr/lib/x86_64-linux-gnu/libretro/genesis_plus_gx_libretro.so}
  [blastem]=${BLASTEM:-$root/.tmp/blastem/libblastem.so}
)
mkdir -p "$root/dumps"
pids=()
for core in "${!cores[@]}"; do
  python3 "$root/tools/refemu/play.py" "${cores[$core]}" "$rom" "$1" "$2" "$name.$core.wram" > /dev/null 2> "$name.$core.log" & pids+=($!)
done
SOR_WRAM=1 "$root/tools/mame/dump.sh" "$rom" "$1" "$2" "$name.csv" & pids+=($!)
for pid in "${pids[@]}"; do wait "$pid" || { cat "$name".*.log >&2; exit 1; }; done
failed=0
for other in "$name.gpgx.wram" "$name.csv.wram"; do
  echo "BlastEm and $(basename "$other"):"
  python3 "$root/tools/refemu/compare.py" "$name.blastem.wram" "$other" || failed=1
done
exit $failed
