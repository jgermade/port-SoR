# port-SoR

A moddable reimplementation of the engines of the *Streets of Rage* series, in Rust. You need
your own ROMs: the repository has nothing from SEGA. It is not affiliated with SEGA.

There is no game to play yet. So far it recognizes the ROMs:

```bash
cargo run -p port-sor-viewer -- info path/to/rom.zip
```

- [`ROADMAP/`](ROADMAP/): the plan.
- [`STACK.md`](STACK.md): how to build and check it, and its boundaries.
- [`AGENTS.md`](AGENTS.md): rules for whoever works here, with [`RECORD/`](RECORD/) as memory.
