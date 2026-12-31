# Plan: moddable engine for Streets of Rage

This is the whole plan as of 2026-12-31. It takes the place of the one of 2026-12-30.

## Where it is

- **Rounds 1 to 7 of the first game can be played**, by one player or two, in the web page that `make web` makes, with bosses, sound,
  the police, continues, names of the best ones, and a second player who joins in the middle.
- They have been compared with BlastEm step by step, in recordings that ours follows with nothing but the buttons.
- **Next:** round 8 with its bosses, the duel, the other screens and both endings; and the desktop version. The user has not said which goes first.
- What a new session needs to go on is in the last entry of `2026-12-30.phase-4-playable-round`, in `RECORD/`.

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
2. **The original in BlastEm as the oracle:** nothing counts as faithful until compared with it, step
   by step. Genesis Plus GX checks BlastEm, and the user's MiSTer settles doubts of timing and sound.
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
    Phase 0 Research            :done, p0, 2026-12-30, 7d
    Phase 1 Graphics            :done, p1, after p0, 7d
    section Streets of Rage
    Phase 2 Simulation          :done, p2, after p1, 7d
    Phase 3 Audio               :done, p3, after p2, 7d
    Phase 4 Playable round 1, web     :done, p4, after p3, 7d
    Phase 5 Rounds 2 to 7, two players :done, p5, after p4, 7d
    Phase 5 Round 8, duel and endings :p5b, after p5, 7d
    Phase 4 Desktop version           :p4b, after p5, 7d
    Phase 6 Widescreen and mods       :p6, after p5b, 7d
    section Other games
    Phase 7 Streets of Rage 2   :p7, after p6, 7d
    Phase 8 Streets of Rage 3   :p8, after p7, 7d
```

## Phases

### 0. Research

- [x] ROM loader and validation (tried with the three real ROMs).
- [x] Review the documentation of Streets of Rage Collection Recomp.
- [x] Replay inputs and dump the state, by step of the game, in three emulators that agree.
- [x] Find the random numbers. (A generator at `$0104D8`, and the count of steps.)
- [ ] Verify the memory map claimed by that project.

**Done when:** a scripted dump of the start of round 1 of the first game is reproducible. *(Met
on 2026-12-30.)*

### 1. Graphics

- [x] Tiles and palettes.
- [x] Sprite pieces and animations.
- [x] Viewer for Axel with all his animations and boxes.
- [x] The planes of all the rounds, and their compression.
- [x] The same for Adam and Blaze.

**Done when:** composed pictures match the original's, pixel by pixel. *(Met on 2026-12-30. Colors that change
with time, waves and the speed of each strip go with the simulation.)*

### 2. Simulation

- [x] Axel: walking, jumping and hitting. (Adam and Blaze too, on the floors of the eight rounds.)
- [x] Axel: being hit, grabs and throws. (Adam and Blaze too.)
- [x] The call for the police car. (The scene itself, with its pictures, goes with the playable round.)
- [x] The first enemy, with its AI. (Kind `$22`, without weapons.)
- [x] Step-by-step comparator against the original. (Of one player and the enemies of the first kind.)

**Done when:** scripted play of Axel against the first enemies matches at every step. *(Met on 2026-12-30.)*

### 3. Audio

- [x] The program of the 68000 (`$072914`): its writes to the chips and its memory, the same as the original's in each turn.
- [x] The Z80 with the game's own program, the YM2612 and the PSG.
- [x] Each hit, shout and piece of music sounds as in BlastEm.
- [ ] Listen to the same on the user's MiSTer.

**Done when:** the driver writes the same in each turn, and every order sounds the same as in BlastEm. *(Met on 2026-12-30.
Sending it to a device goes with the playable round.)*

### 4. Playable round 1

- [x] Its other common enemy, kind `$24`; also `$21`, of round 2.
- [x] Kinds `$25` and `$26`, of rounds 3, 4, 7 and 8.
- [x] Weapons, what can be taken, barrels, and the enemies with weapons: kinds `$20` and `$23`.
- [x] The camera and the program of the round. (Of rounds 1 to 7.)
- [x] Time and HUD, and the picture of a round played with the buttons alone.
- [x] Web version.
- [x] The sounds that the actions ask for.
- [x] The boss, alone, and the end of the round until the picture is black.
- [x] The scene of the police, and that of the points after the round.
- [ ] Desktop version. The idea is a window, sound and gamepads with `sdl3`, as in fightnow. It is a new dependency, so ask the user first.

**Done when:** round 1 can be played from start to end on both. *(Met in the web version.)*

### 5. Complete game

- [x] Round 2: its scenery, the enemy with axes (kind `$27`) and its boss (kind `$55`).
- [x] Round 3: its scenery, the three that come together (kind `$2A`) and its boss (kind `$30`).
- [x] Round 4: its holes, water and what stands in the street, and its boss (kind `$57`).
- [x] Round 5: the ship, which swings, its big enemies, and its bosses (kind `$58`, two that come together).
- [x] Round 6: the factory, with its presses, floors that move, and its bosses (kind `$55` again, two of them).
- [x] Round 7: the lift, which stops at each floor, and which the players leave on their own; it has no boss.
- [ ] Round 8, with its bosses. (After round 7 the game ends for now.)
- [x] Two players, in the rounds that there are: what they do to each other, the enemies and bosses that come only for two, and
      one going on when the other has no lives left.
- [x] Continues: the question, coming back, and the end of the game, for one player and for two.
- [x] The second player who joins in the middle, and the names of the best ones.
- [ ] The duel of the last round.
- [ ] The other screens and both endings.

**Done when:** the game can be played from the title to both endings, and recordings of all the rounds match the original.

### 6. Widescreen and mods

- [ ] Wide view with the original logic; mod format based on that of fightnow.

### 7 and 8. The other games

Each gets its own plan when it starts. They have other object layouts (see the
[record](../../RECORD/2026-12-30.phase-0-research.completed.md)), so how much is shared is unknown.

## Risks

| Risk | Mitigation |
|---|---|
| Enemy AI cannot be avoided, unlike in a game of two players | One enemy type at a time, each compared |
| The original slows down when there is much on the screen | Compare per game step, as fightnow does |
| Compressed graphics and data | Find the routines that unpack them in phase 0 or 1 |
| Excessive scope | One game at a time: nothing of the second one until the first one is complete |
| Claim by SEGA | No assets or logos, no monetization (reduces the risk, does not remove it) |

## Open decisions

1. **Name.** `port-sor` is a working name, from the repository.
2. **Editions.** The user also has Japanese and European ROMs. They are not in the plan yet.
