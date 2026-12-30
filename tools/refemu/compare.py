#!/usr/bin/env python3
"""Checks that two emulators play the first game in the same way.

Usage: tools/refemu/compare.py FIRST.wram SECOND.wram

Each one looks at the RAM at another moment of the frame, so frames are not compared. What has to
be the same is the sequence of values that each field of each object goes through. One of them can
also look when the game is halfway through a change: a value that lasts one frame, and that the
other one does not see, is counted apart.
"""

import sys

RAM = 0x10000
OBJECTS, SIZE, COUNT = 0xB800, 0x80, 32
FIELDS = {"kind": (0x00, 1), "x": (0x10, 4), "depth": (0x14, 4), "state": (0x30, 2), "health": (0x32, 2)}


def frames(path):
    data = open(path, "rb").read()
    return [data[at:at + RAM] for at in range(0, len(data), RAM)]


def sequence(ram, at, size):
    values = []
    for number, frame in enumerate(ram, 1):
        value = frame[at:at + size]
        if not values or values[-1][1] != value:
            values.append((number, value))
    return values


def differences(a, b):
    """The first two values that differ, if any, and how many were seen halfway by only one."""
    i = j = halfway = 0
    while i < len(a) and j < len(b):
        if a[i][1] == b[j][1]:
            i, j = i + 1, j + 1
        elif i + 1 < len(a) and a[i + 1][0] == a[i][0] + 1 and a[i + 1][1] == b[j][1]:
            i, halfway = i + 1, halfway + 1
        elif j + 1 < len(b) and b[j + 1][0] == b[j][0] + 1 and b[j + 1][1] == a[i][1]:
            j, halfway = j + 1, halfway + 1
        else:
            return (a[i], b[j]), halfway
    # The last change can be seen by only one of them.
    rest = a[i:] + b[j:]
    return (tuple(rest) if len(rest) > 1 else None), halfway


first, second = frames(sys.argv[1]), frames(sys.argv[2])
changes = different = halfway = 0
for slot in range(COUNT):
    for name, (offset, size) in FIELDS.items():
        a, b = (sequence(ram, OBJECTS + SIZE * slot + offset, size) for ram in (first, second))
        wrong, seen = differences(a, b)
        changes += len(a) - 1
        halfway += seen
        if wrong:
            different += 1
            print(f"object {slot}, {name}:", ", ".join(f"{value.hex()} at {number}" for number, value in wrong[:2]))
print(f"{changes} changes in {COUNT} objects; {different} fields differ; {halfway} values seen halfway")
sys.exit(different != 0 or changes == 0)
