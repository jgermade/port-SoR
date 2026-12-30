# STACK.md

Project-specific rules. Generic rules live in [`AGENTS.md`](./AGENTS.md); this file wins
on conflicts. The plan is in the latest directory under [`ROADMAP/`](./ROADMAP/).

## Project

A moddable reimplementation of the engines of *Streets of Rage* 1, 2 and 3 for the Mega Drive.
The user supplies their own ROMs. It follows the method of
[fightnow](https://github.com/jgermade/fightnow), by the same owner.

The supported ROMs, by SHA-1, are in `crates/core/src/rom.rs`: 1 (World), 2 (USA) and 3 (USA).

## Stack (so far: a ROM loader, a command that tells which ROM a file is, and the emulator tooling)

| Piece | Choice |
|---|---|
| Core simulation | Rust, `no_std`, no platform dependencies |
| Desktop (planned) | SDL3, with the crate `sdl3` |
| Web (planned) | WebAssembly and browser APIs, without SDL3 or Emscripten |
| Sound (planned) | The game's Z80 program emulated, with YM2612 and PSG |

`checksum.rs` (CRC-32), `inflate.rs` and `zip.rs` come from fightnow.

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

These need the first game in `roms/sor1.zip`, MAME (0.264 so far) and Genesis Plus GX. On Ubuntu they
are the packages `mame` and `libretro-genesisplusgx`. Hosted CI has no ROM.

```bash
tools/mame/dump.sh roms/sor1.zip tools/mame/inputs/round-1.txt 6000 dumps/round-1.csv
tools/crosscheck.sh tools/mame/inputs/demo.txt 3000
```

The second one has to say that no field differs. It only works with the demo for now, which brings its
own inputs: see `RECORD/2026-12-30.phase-0-research`.

## Boundaries and invariants

- **No SEGA assets in the repository**: no ROMs, extracted data, captures, memory dumps or
  disassembly, and no such data in tests or documentation. Local copies go in the git-ignored
  `roms/` and `dumps/`. Addresses, field offsets and checksums are fine.
- **The project is MIT (`LICENSE`), so no GPL code.** Copying code under another permissive
  license needs its notice next to it and a line in the table above.
- **Facts from other projects are cited, and checked** against the ROM or the oracle before the
  code relies on them.
- **The core has no platform dependencies**: `crates/core` is `no_std` and does no I/O.
- **The core is deterministic**: integer or fixed-point arithmetic, fixed time step, no
  clock and no I/O inside the simulation.
- **The original program is the oracle**, running in MAME, whose scripts tell which instruction
  reads or writes something. Behavior is not called faithful until compared with it. Genesis Plus GX is
  the second opinion on MAME. For timing, slowdown and sound, where emulators can differ, BlastEm and the
  user's MiSTer come next. They run as separate programs: none of their code comes here.
- **Mods can be turned off**, and with all of them off the game behaves like the original.
- **One game at a time**, in the order of the plan.
