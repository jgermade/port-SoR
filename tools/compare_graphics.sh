#!/bin/sh
# Compares our graphics of the first game with BlastEm while it plays some inputs.
# Usage: tools/compare_graphics.sh INPUTS FRAMES
# It needs tools/refemu/setup.sh and roms/sor1.zip. It writes in dumps/.
set -eu
cd "$(dirname "$0")/.."
inputs=$1
frames=$2
name=dumps/graphics-$(basename "$inputs" .txt).wram
mkdir -p dumps
SCENES=1:$((frames - 2)):45 python3 tools/refemu/play.py \
    "${BLASTEM:-.tmp/blastem/libblastem.so}" roms/sor1.zip "$inputs" "$frames" "$name"
cargo build --locked --release --quiet -p port-sor-viewer
viewer=target/release/port-sor-viewer
$viewer drawings roms/sor1.zip
$viewer sprites roms/sor1.zip "$name"
$viewer pictures roms/sor1.zip "$name.scenes"
