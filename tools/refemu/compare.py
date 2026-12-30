#!/usr/bin/env python3
"""Checks that two emulators play the first game in the same way, step by step.

Usage: tools/refemu/compare.py FIRST.wram SECOND.wram      (needs numpy)

Emulators do not agree about how many frames things take, and a frame can end with a step half
done. The game counts its steps, and says when it has finished one, so what is compared is the RAM
at the end of each step while playing: all of it but what is listed in APART.
"""

import sys

import numpy as np

COUNT, DONE, MODE, PLAYING = 0xFB08, 0xFA00, 0xFF01, 0x16
# What is not the state of the game, and is not looked at.
APART = {
    "the stack": (0xFE00, 0x100),
    "the version of the console": (0xFF44, 1),
    "unknown, differs in MAME in a few steps": (0xF130, 1),
}


def steps(path):
    """The RAM at the end of each step, by how many times the count began again and its value."""
    ram = np.memmap(path, dtype=np.uint8).reshape(-1, 0x10000)
    ram = ram[ram[:, DONE] == 1]
    count = ram[:, COUNT].astype(int) * 256 + ram[:, COUNT + 1]
    section = np.cumsum(np.diff(count, prepend=0) < 0)
    found = {(int(s), int(c)): frame for frame, (s, c) in enumerate(zip(section, count))}
    return ram, {step: frame for step, frame in found.items() if ram[frame, MODE] == PLAYING}


(first, a), (second, b) = steps(sys.argv[1]), steps(sys.argv[2])
common = sorted(a.keys() & b.keys())
if not common:
    sys.exit("they have no step in common")
wrong = first[[a[step] for step in common]] != second[[b[step] for step in common]]
for at, size in APART.values():
    wrong[:, at:at + size] = False
bytes_wrong = np.nonzero(wrong.any(axis=0))[0]
if bytes_wrong.size:
    where = int(np.argmax(wrong.any(axis=1)))
    print(f"first different step: {common[where][1]}, in", " ".join(f"$FF{at:04X}" for at in np.nonzero(wrong[where])[0][:16]))
print(f"{len(common)} steps; {bytes_wrong.size} bytes differ; {len(a.keys() ^ b.keys())} steps seen by only one")
sys.exit(bytes_wrong.size != 0)
