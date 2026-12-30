# port-SoR

A moddable reimplementation of the engines of the *Streets of Rage* series, in Rust. You need
your own ROMs: the repository has nothing from SEGA. It is not affiliated with SEGA.

There is no game to play yet. So far it recognizes the ROMs, and
writes two web pages about the first game: the animations of the players with their boxes, and the backgrounds of
the rounds. It also plays the sounds of that game into a file, here the music `$81` from the picture 0 on and the hit
`$A0` at picture 300, for 1200 pictures (60 are a second):

```bash
cargo run -p port-sor-viewer -- info path/to/rom.zip
cargo run -p port-sor-viewer -- players path/to/sor1.zip dumps/players.html
cargo run -p port-sor-viewer -- rounds path/to/sor1.zip dumps/rounds.html
cargo run --release -p port-sor-viewer -- record path/to/sor1.zip dumps/sound.wav 0:81 300:A0 1200
```

Those files have graphics and sounds from your ROM, so do not share them.

- [`ROADMAP/`](ROADMAP/): the plan.
- [`STACK.md`](STACK.md): how to build and check it, and its boundaries.
- [`AGENTS.md`](AGENTS.md): rules for whoever works here, with [`RECORD/`](RECORD/) as memory.
