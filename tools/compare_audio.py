#!/usr/bin/env python3
"""Compares our sound with that of BlastEm, order by order. It needs numpy; tools/compare_audio.sh runs it.

Usage: tools/compare_audio.py OURS.wav THEIRS.wav ORDERS      (FRAME:ORDER,...)

For each order, up to the next one: the correlation of both waves with the best delay (1 is the same), that of how strong
each band of frequencies is with time, and how loud ours is, whole and in four parts of the frequencies. The noise and
the envelopes of the chip do not begin at the same moment in both, so the waves can be different and sound the same.
"""

import sys
import wave

import numpy as np

FRAME = 262 * 3420 / 1008  # Samples.
# BlastEm takes the orders in the blank, and we at the start of the picture, one later.
LEAD, MOST_DELAY = -round(FRAME), round(FRAME) // 2
SILENCE = 3.0
# What is enough. The parts are not more exact between BlastEm and Genesis Plus GX: the low ones of the shouts are the worst.
BANDS, LOUDNESS = 0.9, (0.8, 1.25)
PARTS = [(0.45, 1.6), (0.7, 1.4), (0.7, 1.4), (0.7, 1.4)]


def read(path):
    with wave.open(path) as file:
        return file.getframerate(), np.frombuffer(file.readframes(-1), "<i2").reshape(-1, 2).astype(float).mean(axis=1)


def bands(samples):
    """Strength in decibels of third-octave bands, every 512 samples."""
    size = 2048
    if len(samples) < size:
        samples = np.pad(samples, (0, size - len(samples)))
    pieces = np.lib.stride_tricks.sliding_window_view(samples, size)[::512] * np.hanning(size)
    power = np.abs(np.fft.rfft(pieces)) ** 2
    edges = np.unique((size / 53267 * 100 * 2 ** (np.arange(0, 22) / 3)).astype(int))
    return 10 * np.log10(np.stack([power[:, a:b].sum(axis=1) for a, b in zip(edges, edges[1:])]) + 1e7)


def parts(samples):
    """How loud four parts of the frequencies are: the PSG is alone in the high ones, and there it would be noticed."""
    power = np.abs(np.fft.rfft(samples)) ** 2 / len(samples) ** 2
    edges = [len(samples) * hertz // 53267 for hertz in (60, 400, 1600, 5000, 16000)]
    return np.sqrt([power[a:b].sum() for a, b in zip(edges, edges[1:])])


def correlation(a, b):
    a, b = a - a.mean(), b - b.mean()
    size = np.sqrt((a * a).sum() * (b * b).sum())
    return (a * b).sum() / size if size else float(np.allclose(a, b))


def main():
    (rate, ours), (their_rate, theirs) = map(read, sys.argv[1:3])
    if abs(rate - their_rate) > 2:
        sys.exit("they do not have the same samples per second")
    orders = [word.split(":") for word in sys.argv[3].split(",")]
    starts = [round(int(at) * FRAME) for at, _ in orders]
    ends = starts[1:] + [min(len(ours), len(theirs))]
    worst = 1.0
    failed = 0
    for (_, order), start, end in zip(orders, starts, ends):
        # Without the edges, where the other one may be with the order before or after.
        mine = ours[start:end - 2 * round(FRAME)]
        room = theirs[start + LEAD - MOST_DELAY:end + LEAD - 2 * round(FRAME) + MOST_DELAY]
        size = 1 << int(np.ceil(np.log2(len(room) + len(mine))))
        # Where the sum of the products is most, for the size of what is there.
        products = np.fft.irfft(np.fft.rfft(room, size) * np.conj(np.fft.rfft(mine, size)), size)[:2 * MOST_DELAY]
        delay = int(np.argmax(products))
        other = room[delay:delay + len(mine)]
        strength, their_strength = np.sqrt((mine ** 2).mean()), np.sqrt((other ** 2).mean())
        if max(strength, their_strength) < SILENCE:
            print(f"ok: order {order}: silence")
            continue
        waves, tone = correlation(mine, other), correlation(bands(mine), bands(other))
        loud = strength / max(their_strength, 1e-9)
        mine, other = parts(mine), parts(other)
        # Only those that matter in it.
        least = 0.15 * np.sqrt((other ** 2).sum())
        each = [a / b if max(a, b) > least else 1 for a, b in zip(mine, other)]
        good = (tone >= BANDS and LOUDNESS[0] <= loud <= LOUDNESS[1]
                and all(least <= part <= most for part, (least, most) in zip(each, PARTS)))
        delay += LEAD - MOST_DELAY
        worst = min(worst, tone)
        failed += not good
        print(f"{'ok' if good else 'FAILED'}: order {order}: waves {waves:.3f}, bands {tone:.3f}, loudness {loud:.2f} "
              f"({' '.join(f'{part:.2f}' for part in each)}), delay {delay}")
    print(f"{len(orders)} orders, {failed} different; the worst bands, {worst:.3f}")
    sys.exit(failed > 0)


main()
