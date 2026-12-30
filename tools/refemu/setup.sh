#!/usr/bin/env bash
# Prepares the cores that tools/crosscheck.sh uses. Nothing of them is committed.
# Genesis Plus GX comes from the package `libretro-genesisplusgx` of Ubuntu. BlastEm is built in
# .tmp/, from the same commit as nativeMD, and takes some minutes.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
commit=1935a96634f89ff43ee43bcdbeb1d7257c70afdb
work=$root/.tmp/blastem
[[ -d $work/.git ]] || git init -q "$work"
if [[ $(git -C "$work" rev-parse HEAD 2>/dev/null) != "$commit" ]]; then
  git -C "$work" fetch -q --depth 1 https://github.com/libretro/blastem "$commit"
  git -C "$work" checkout -q FETCH_HEAD
fi
make -C "$work" -f Makefile.libretro -j"$(nproc)" > "$root/.tmp/blastem.log" 2>&1 || { tail -20 "$root/.tmp/blastem.log"; exit 1; }
