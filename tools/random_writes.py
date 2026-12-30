#!/usr/bin/env python3
"""Writes random values for the registers of the YM2612, and how many samples to take between them. See tools/chip.cpp.

Usage: tools/random_writes.py SEED
"""

import random
import sys

OPERATORS = [base + 4 * wave + voice for base in range(0x30, 0xA0, 0x10) for wave in range(4) for voice in range(3)]
VOICES = [0xA0, 0xA1, 0xA2, 0xA4, 0xA5, 0xA6, 0xB0, 0xB1, 0xB2, 0xB4, 0xB5, 0xB6]
SPECIAL = [0xA8, 0xA9, 0xAA, 0xAC, 0xAD, 0xAE]  # The notes of the waves of the third voice.
COMMON = [0x22, 0x24, 0x25, 0x26, 0x27, 0x2A, 0x2B]

chance = random.Random(int(sys.argv[1]))


def write(register, value):
    print(f"{register:x} {value:x}")


for _ in range(20000):
    kind = chance.random()
    if kind < 0.45:
        register = chance.choice(OPERATORS)
        value = chance.randrange(256)
        if register & 0xF0 == 0x40:
            value = chance.choice([0, 5, 20, value & 0x7F])  # So that something is heard.
        elif register & 0xF0 == 0x90:
            value = chance.choice([0, 0, value & 15])
        write(register | chance.choice([0, 0x100]), value)
    elif kind < 0.65:
        write(chance.choice(VOICES) | chance.choice([0, 0x100]), chance.randrange(256))
    elif kind < 0.70:
        write(chance.choice(SPECIAL), chance.randrange(256))
    elif kind < 0.78:
        register = chance.choice(COMMON)
        write(register, chance.choice([0, chance.randrange(256)]) if register == 0x2B else chance.randrange(256))
    else:
        write(0x28, chance.choice([0, 0xF0, chance.randrange(16) << 4]) | chance.choice([0, 1, 2, 4, 5, 6]))
    print(f"{chance.choice([1, 1, 2, 7, 30, 200]):x}")
