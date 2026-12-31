# port-SoR

A moddable reimplementation of the engines of the *Streets of Rage* series, in Rust. You need
your own ROMs: the repository has nothing from SEGA. It is not affiliated with SEGA.

Rounds 1 to 5 of the first game can be played in a browser by one or two players, one after the other, with their bosses, their
sounds, the police and the count of the points. Who loses all the lives may go on three times, and writes a name in the table of the best ones if the points are enough, as in the original. `make web` makes the page, `dist/index.html`. Open it and choose your ROM: the page has nothing
from it, and the file stays in your device. Arrows to walk, `X` to hit, `C` to jump, `Z` to call the police, `Enter` to pause;
up, down and `X` answer when it asks whether you go on. To write a name, left and right choose a letter, `C` takes it and `X` goes back.
In a game for one, somebody else can come in at any moment with `2`, or with START in a second gamepad. It also takes gamepads and has buttons for touch screens. With two players the first one can also use `,` `.` `/`, next to the
arrows, and the second one has `W` `A` `S` `D`, `F`, `G` and `H`, or a gamepad.

There are tools as well. They recognize the ROMs, and
write two web pages about the first game: the animations of the players with their boxes, and the backgrounds of
the rounds. One more plays the sounds of that game into a file, here the music `$81` from the picture 0 on and the hit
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
