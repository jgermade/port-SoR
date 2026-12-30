# Plan: moddable engine for Streets of Rage

## Goal

Reimplement the engines of the three *Streets of Rage* games with faithful behavior, and open
them to mods (widescreen among others). The user supplies the ROMs; graphics, music and game
data are read from them. The repository contains nothing from SEGA.

| Order | Game | ROM |
|---|---|---|
| 1 | *Streets of Rage* | World, 512 KB |
| 2 | *Streets of Rage 2* | USA, 2 MB |
| 3 | *Streets of Rage 3* | USA, 3 MB |

The order is a proposal: the first game is the smallest, and establishes the hardware side that
all three share. The user has only said to do the same as in
[fightnow](https://github.com/jgermade/fightnow), whose principles this plan takes.

## Principles

1. **Deterministic core:** integers or fixed point, fixed step, no clock or I/O inside.
2. **The original in MAME as the oracle:** nothing counts as faithful until compared with it, step
   by step. Another emulator checks MAME, and the user's MiSTer settles doubts of timing and sound.
3. **Mods can be disabled:** with all of them off, the game behaves like the original.
4. **Zero assets in the repository.**

## Architecture

```text
user's ROM
  └─ loader (SHA-1)
       ├─ graphics: tiles, palettes, sprite pieces, plane maps
       ├─ data: animations, boxes, enemies of each round, speeds
       └─ audio: Z80 program, music and samples

inputs ─> core (simulation) ─> state ─┬─> renderer
                                      └─> sound commands ─> audio
```

## Schedule

**The bars show order and dependencies only; the dates are placeholders, not estimates.**

```mermaid
gantt
    title Order of phases (placeholder dates)
    dateFormat YYYY-MM-DD
    section Foundations
    Phase 0 Research            :p0, 2026-12-30, 7d
    Phase 1 Graphics            :p1, after p0, 7d
    section Streets of Rage
    Phase 2 Simulation          :p2, after p1, 7d
    Phase 3 Audio               :p3, after p2, 7d
    Phase 4 Playable round 1    :p4, after p3, 7d
    Phase 5 Complete game       :p5, after p4, 7d
    Phase 6 Widescreen and mods :p6, after p5, 7d
    section Other games
    Phase 7 Streets of Rage 2   :p7, after p6, 7d
    Phase 8 Streets of Rage 3   :p8, after p7, 7d
```

## Phases

### 0. Research

- [x] ROM loader and validation (tried with the three real ROMs).
- [x] Review the documentation of Streets of Rage Collection Recomp.
- [ ] MAME with scripts that replay inputs and dump objects, camera and random numbers. (Random
      numbers are missing.)
- [ ] Replay inputs by step of the game, and not by frame, so that two emulators play the same.
- [ ] Verify the memory map claimed by that project.

**Done when:** a scripted dump of the start of round 1 of the first game is reproducible. *(Met
on 2026-12-30.)*

### 1. Graphics

- [ ] Tiles, palettes, and whatever compression the ROM uses.
- [ ] Sprite pieces and animations; planes of the first round.
- [ ] Viewer for Axel with all his animations and boxes.

**Done when:** composed pictures match MAME's, pixel by pixel.

### 2. Simulation

- [ ] Axel: walking, jumping, combo, grabs, throws and the call for the police car.
- [ ] The first enemy, with its AI, and random numbers.
- [ ] Step-by-step comparator against the dumps.

**Done when:** scripted play of Axel against the first enemies matches at every step.

### 3. Audio

- [ ] Emulate the Z80, YM2612 and PSG, and send the same commands as the 68000.

### 4. Playable round 1

- [ ] Its enemies, weapons, items, HUD and boss. Desktop and web versions.

**Done when:** round 1 can be played from start to end on both.

### 5. Complete game

- [ ] Adam and Blaze, two players, the other rounds, bosses, screens and both endings.

### 6. Widescreen and mods

- [ ] Wide view with the original logic; mod format based on that of fightnow.

### 7 and 8. The other games

Each gets its own plan when it starts. They have other object layouts (see the
[record](../../RECORD/2026-12-30.phase-0-research.WIP.md)), so how much is shared is unknown.

## Risks

| Risk | Mitigation |
|---|---|
| Enemy AI cannot be avoided, unlike in a game of two players | One enemy type at a time, each compared |
| The original slows down when there is much on the screen | Compare per game step, as fightnow does |
| Compressed graphics and data | Find the routines that unpack them in phase 0 or 1 |
| Excessive scope | Nothing beyond Axel and round 1 until phase 4 is closed |
| Claim by SEGA | No assets or logos, no monetization (reduces the risk, does not remove it) |

## Open decisions

1. **Name.** `port-sor` is a working name, from the repository.
2. **Editions.** The user also has Japanese and European ROMs. They are not in the plan yet.
