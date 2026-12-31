# STACK.md

Project-specific rules. Generic rules live in [`AGENTS.md`](./AGENTS.md); this file wins
on conflicts. The plan is in the latest directory under [`ROADMAP/`](./ROADMAP/).

## Project

A moddable reimplementation of the engines of *Streets of Rage* 1, 2 and 3 for the Mega Drive.
The user supplies their own ROMs. It follows the method of
[fightnow](https://github.com/jgermade/fightnow), by the same owner.

The supported ROMs, by SHA-1, are in `crates/core/src/rom.rs`: 1 (World), 2 (USA) and 3 (USA).

## Stack (so far: a ROM loader, the graphics of the players and of the rounds with two viewers, how the players, nine kinds of enemies, the bosses of rounds 1 to 5 and the weapons act, the program of rounds 1 to 6, the sound, rounds 1 to 5 in a web page, for one player or two, who may go on when they lose, come in later and write their names, and the emulator tooling)

| Piece | Choice |
|---|---|
| Core simulation | Rust, `no_std`, no platform dependencies |
| Desktop (planned) | SDL3, with the crate `sdl3` |
| Web | WebAssembly and browser APIs, without SDL3 or Emscripten: `crates/web`, one HTML file |
| Sound | The game's Z80 program emulated, with YM2612 and PSG; the program of the 68000, in Rust |

`checksum.rs` (CRC-32), `inflate.rs`, `zip.rs` and `sound/z80.rs` come from fightnow. `sound/ym2612/` is a translation of
the YM2612 of [ymfm](https://github.com/aaronsgiles/ymfm), by Aaron Giles, under the BSD 3-clause license
(`LICENSE-ymfm.txt`).

## Verification commands

`make test` runs all of these:

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Tests that need a ROM are reported as *ignored*, with the reason, when `roms/sor1.zip`,
`roms/sor2.zip` or `roms/sor3.zip` is missing. `PORT_SOR_ROM_1`, `PORT_SOR_ROM_2` and
`PORT_SOR_ROM_3` point them to other files. All other tests use made-up data.

The user keeps their ROMs in the release `test-roms` of the private `jgermade/test-roms`.
**Each session needs their permission to download them**, to `roms/`.

### Against the original

These need the first game in `roms/sor1.zip`, `numpy`, and three emulators: BlastEm, Genesis Plus GX and
MAME (0.264 so far). `apt install mame libretro-genesisplusgx` brings two of them on Ubuntu, and
`tools/refemu/setup.sh` builds BlastEm. Hosted CI has no ROM.

```bash
tools/crosscheck.sh tools/mame/inputs/demo.txt 3000
tools/crosscheck.sh tools/mame/inputs/round-1.txt 6000
```

Both have to say that 0 bytes differ, for the two emulators that are compared with BlastEm.

The graphics are compared only with BlastEm, for the three players and the eight rounds. It has to end with
`All the same.`:

```bash
tools/compare_graphics.sh
```

The same goes for what the players and the enemies do, with random play that depends on a seed. In each game it turns
all the enemies into those of one of the kinds that we have; the second command leaves the game its own:

```bash
tools/compare_play.sh
ENEMY= tools/compare_play.sh
```

The enemies `$25` and `$26` seldom do some things. `BEHAVIOR=0x10` with `ENEMY=0x25` or `ENEMY=0x26` makes them, and
`BEHAVIOR=1` does it for `$20` and `$23`. Weapons and other things appear in some of the games; `THINGS=45` puts one every
45 steps in all of them.

In six of the games a player goes alone against the enemies of the round, and there the camera and the program of the round are compared too.
`BOT=SEED tools/refemu/play.py` records one of these games. In fifteen more our game has nothing but
the buttons: in each of rounds 1 to 5, two players go together, one player with a single life is asked again and again whether they go on, and
a second player comes in later (`JOIN=STEP`) and whoever has enough points writes their name.
`CONTINUES=NUMBER,YES` says how many times they may, and how often they say yes.

A recording can be followed with nothing but its buttons, from the start of its round, and with its pictures. It has to
end without an error:

```bash
target/release/port-sor-viewer game roms/sor1.zip STEPS.wram STEPS.wram.scenes
```

The web page is tried in Chromium, and needs Playwright:

```bash
tools/build_web.sh && node tools/check_web.js
```

The sound has three comparisons. The first one is of our YM2612 with ymfm, and needs `g++`. The second one is of the
sound driver with the original in MAME: all that it writes and remembers. The third one is of what is heard, with BlastEm:

```bash
tools/compare_chip.sh
tools/compare_sound.sh
tools/compare_audio.sh
```

They end with `All the same.`, `All the same.` and `They sound the same.`

What the viewers write has graphics or sounds from the ROM: keep it in `dumps/`, and do not publish it.

`tools/refemu/play.py` writes the RAM of a script in one emulator, and `tools/mame/dump.sh` does it in MAME, also
with pictures. `tools/listing.py` lists the program, and needs `capstone`; keep what it writes in `dumps/`.

## Boundaries and invariants

- **No SEGA assets in the repository**: no ROMs, extracted data, captures, memory dumps or
  disassembly, and no such data in tests or documentation. Local copies go in the git-ignored
  `roms/` and `dumps/`. Addresses, field offsets and checksums are fine.
- **The project is MIT (`LICENSE`), so no GPL code.** Copying code under another permissive
  license needs its notice next to it and a line in the table above.
- **Facts from other projects are cited, and checked** against the ROM or the oracle before the
  code relies on them.
- **The core has no platform dependencies**: `crates/core` is `no_std` and does no I/O.
- **`unsafe` is forbidden**, but for the names of the functions that the web page calls, in `crates/web/src/exports.rs`.
- **The web page has nothing from a ROM**: whoever plays chooses theirs, and it does not leave their device.
- **The core is deterministic**: integer or fixed-point arithmetic, fixed time step, no
  clock and no I/O inside the simulation.
- **The original program is the oracle**, running in BlastEm. Behavior is not called faithful until compared
  with it. Genesis Plus GX checks BlastEm, and the user's MiSTer settles doubts of timing and sound. MAME
  is the tool to find out which instruction reads or writes something. They run as separate programs: BlastEm is
  GPL and Genesis Plus GX is not free, so none of their code comes here.
- **Inputs and comparisons go by step of the game**, never by frame (`$FFFB08` counts the steps).
- **Mods can be turned off**, and with all of them off the game behaves like the original.
- **One game at a time**, in the order of the plan.
