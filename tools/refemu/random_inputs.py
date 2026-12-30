#!/usr/bin/env python3
"""Writes an input script that starts a game and plays at random. The same numbers give the same script.

Usage: tools/refemu/random_inputs.py SEED STEPS PLAYER[+PLAYER] [close] [police] > INPUTS

PLAYER is axel, adam or blaze, and with another one there are two players. The numbers of the lines are readings of the pads: there is one for each step.
With close, the player goes to the enemies more than hits them, and does things while holding them.
With police, the player calls them once or twice.
"""

import random
import sys

CHOICES = {"adam": [], "axel": [100], "blaze": [100, 115]}
# With two players each one skips the character of the other: who moves, and when.
PAIRS = {"adam+blaze": [], "adam+axel": [(100, 2)], "axel+blaze": [(100, 1)], "axel+adam": [(85, 1), (100, 2)],
         "blaze+axel": [(85, 2), (100, 1)], "blaze+adam": [(70, 1), (85, 2), (100, 1)]}
ACROSS = [(), (), ("left",), ("right",), ("right",)]
ALONG = [(), (), ("up",), ("down",)]
# What is pressed, and for how long after a pause.
BUTTONS = [(), (), ("b",), ("c",), ("b", "b"), ("b", "b", "b", "b"), ("c", "b"), ("b+c",), ("b",) * 12]


def main():
    close, police = (word in sys.argv[4:] for word in ("close", "police"))
    if len(sys.argv) != 4 + close + police or sys.argv[3] not in CHOICES | PAIRS:
        sys.exit(__doc__)
    steps = int(sys.argv[2])
    if sys.argv[3] in PAIRS:
        print("400 402 p1_start\n480 482 p1_start\n560 562 p1_down\n620 622 p1_start\nreset")
        for at, who in PAIRS[sys.argv[3]]:
            print(f"{at} {at + 2} p{who}_{'right' if who == 1 else 'left'}")
        print("130 132 p1_start\n170 172 p2_start\nreset")
    else:
        print("400 402 p1_start\n480 482 p1_start\n620 622 p1_start\nreset")
        for at in CHOICES[sys.argv[3]]:
            print(f"{at} {at + 2} p1_right")
        print("130 132 p1_start\nreset")
    for who in (1, 2) if sys.argv[3] in PAIRS else (1,):
        play(who, random.Random(int(sys.argv[1]) + 1000 * (who - 1)), steps, close, police)


def play(who, dice, steps, close, police):
    if police:
        # Other dice, so that the rest is the same. After losing a life they can call again.
        when = random.Random(sys.argv[1] + sys.argv[3] + ("" if who == 1 else "2"))
        first = when.randrange(400, max(steps - 700, 401))
        for start in (first, first + when.randrange(400, 900)):
            for again in range(0, 200, 40):
                print(start + again, start + again + 1, f"p{who}_a")
    at = 285
    while at < steps:
        if dice.random() < 0.02:
            at += 130  # Long enough to be bored.
            continue
        if close and dice.random() < 0.7:
            # Whoever walks into an enemy holds it. Then a hit, with some direction or none, or a jump.
            length, press = dice.choice([10, 20, 40]), dice.choice([1, 2, 5, 9])
            for key in (dice.choice(["left", "right"]),) + dice.choice(ALONG):
                print(at, at + length, f"p{who}_{key}")
            at += length + 1
            for _ in range(dice.choice([1, 1, 2, 4])):
                for key in dice.choice([("b",), ("left", "b"), ("right", "b"), ("c",)]):
                    print(at, at + 1, f"p{who}_{key}")
                at += press + dice.choice([1, 9, 20])
            continue
        length = dice.choice([1, 2, 5, 10, 20, 40])
        for key in dice.choice(ACROSS) + dice.choice(ALONG):
            print(at, at + length, f"p{who}_{key}")
        press = at + dice.randrange(length)
        chosen = dice.choice(BUTTONS)
        for keys in chosen:
            held = 1 if len(chosen) > 4 else dice.choice([1, 1, 2, 6])
            for key in keys.split("+"):
                print(press, press + held, f"p{who}_{key}")
            press += held + (3 if len(chosen) > 4 else dice.choice([1, 2, 4, 6, 9]))
        at = max(at + length, press) + dice.choice([0, 0, 0, 3, 12])


if __name__ == "__main__":
    main()
