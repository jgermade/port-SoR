#!/usr/bin/env python3
"""Writes an input script that starts a game and plays at random. The same numbers give the same script.

Usage: tools/refemu/random_inputs.py SEED STEPS PLAYER [close] > INPUTS

PLAYER is axel, adam or blaze. The numbers of the lines are readings of the pads: there is one for each step.
With close, the player goes to the enemies more than hits them, and does things while holding them.
"""

import random
import sys

CHOICES = {"adam": [], "axel": [100], "blaze": [100, 115]}
ACROSS = [(), (), ("left",), ("right",), ("right",)]
ALONG = [(), (), ("up",), ("down",)]
# What is pressed, and for how long after a pause.
BUTTONS = [(), (), ("b",), ("c",), ("b", "b"), ("b", "b", "b", "b"), ("c", "b"), ("b+c",), ("b",) * 12]


def main():
    close = sys.argv[4:] == ["close"]
    if len(sys.argv) != 4 + close or sys.argv[3] not in CHOICES:
        sys.exit(__doc__)
    dice, steps = random.Random(int(sys.argv[1])), int(sys.argv[2])
    print("400 402 p1_start\n480 482 p1_start\n620 622 p1_start\nreset")
    for at in CHOICES[sys.argv[3]]:
        print(f"{at} {at + 2} p1_right")
    print("130 132 p1_start\nreset")
    at = 285
    while at < steps:
        if dice.random() < 0.02:
            at += 130  # Long enough to be bored.
            continue
        if close and dice.random() < 0.7:
            # Whoever walks into an enemy holds it. Then a hit, with some direction or none, or a jump.
            length, press = dice.choice([10, 20, 40]), dice.choice([1, 2, 5, 9])
            for key in (dice.choice(["left", "right"]),) + dice.choice(ALONG):
                print(at, at + length, f"p1_{key}")
            at += length + 1
            for _ in range(dice.choice([1, 1, 2, 4])):
                for key in dice.choice([("b",), ("left", "b"), ("right", "b"), ("c",)]):
                    print(at, at + 1, f"p1_{key}")
                at += press + dice.choice([1, 9, 20])
            continue
        length = dice.choice([1, 2, 5, 10, 20, 40])
        for key in dice.choice(ACROSS) + dice.choice(ALONG):
            print(at, at + length, f"p1_{key}")
        press = at + dice.randrange(length)
        chosen = dice.choice(BUTTONS)
        for keys in chosen:
            held = 1 if len(chosen) > 4 else dice.choice([1, 1, 2, 6])
            for key in keys.split("+"):
                print(press, press + held, f"p1_{key}")
            press += held + (3 if len(chosen) > 4 else dice.choice([1, 2, 4, 6, 9]))
        at = max(at + length, press) + dice.choice([0, 0, 0, 3, 12])


if __name__ == "__main__":
    main()
