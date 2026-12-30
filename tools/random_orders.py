#!/usr/bin/env python3
"""Writes orders for the sound driver of the first game: some pieces of music, each with random hits and shouts on top.

Usage: tools/random_orders.py SEED PART PARTS      (which of every PARTS pieces of music)

Two words: a list of FRAME:ORDER, the order in hexadecimal, and the number of frames. See tools/mame/sound.lua.
"""

import random
import sys

MUSIC, HITS, SHOUTS, FADE, STOP = range(0x81, 0x92), range(0xA0, 0xD0), range(0xD0, 0xE0), 0xE0, 0xE1
FRAMES, FIRST = 700, 700  # Before that the game has not begun.

seed, part, parts = map(int, sys.argv[1:])
chance = random.Random(f"{seed} {part}")
orders, frame = [], FIRST
for music in MUSIC[part::parts]:
    orders.append((frame, music))
    at = frame + 60
    while at < frame + FRAMES:
        orders.append((at, chance.choice(SHOUTS if chance.random() < 0.15 else HITS)))
        at += chance.choice([3, 10, 25, 60])
    frame += FRAMES
    orders.append((frame, chance.choice([FADE, FADE, STOP])))
    frame += 110  # It takes 85 to fade.
print(",".join(f"{at}:{order:x}" for at, order in orders), frame)
