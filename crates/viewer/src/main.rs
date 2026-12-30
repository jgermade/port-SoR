//! Command-line tools to look at what the core reads from a ROM.

mod compare;
mod game;
mod html;
mod progress;
mod simulate;
mod sound;

use port_sor_core::rom::Rom;
use std::{env, error::Error, fs, process::ExitCode};

const USAGE: &str = "usage: port-sor-viewer info ROM
       port-sor-viewer players ROM OUT.html
       port-sor-viewer rounds ROM OUT.html
       port-sor-viewer drawings ROM
       port-sor-viewer sprites ROM STEPS.wram
       port-sor-viewer pictures ROM SCENES
       port-sor-viewer backgrounds ROM SCENES
       port-sor-viewer play ROM STEPS.wram
       port-sor-viewer chip WRITES
       port-sor-viewer driver ROM TURNS
       port-sor-viewer record ROM OUT.wav [PICTURE:ORDER ...] PICTURES";

fn load(path: &str) -> Result<Rom, Box<dyn Error>> {
    let file = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    Ok(Rom::load(&file).map_err(|error| format!("{path}: {error}"))?)
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["info", path] => println!("{}", load(path)?.edition().name),
        ["players", rom, out] => fs::write(out, html::players(&load(rom)?)?)?,
        ["rounds", rom, out] => fs::write(out, html::rounds(&load(rom)?)?)?,
        ["drawings", rom] => compare::drawings(&load(rom)?)?,
        ["sprites", rom, steps] => compare::sprites(&load(rom)?, steps)?,
        ["backgrounds", rom, scenes] => compare::backgrounds(&load(rom)?, scenes)?,
        ["play", rom, steps] => simulate::play(&load(rom)?, steps)?,
        ["game", rom, steps] => game::follow(load(rom)?, steps, None)?,
        ["game", rom, steps, scenes] => game::follow(load(rom)?, steps, Some(scenes))?,
        ["pictures", rom, scenes] => compare::pictures(&load(rom)?, scenes)?,
        ["chip", writes] => sound::chip(writes)?,
        ["driver", rom, turns] => sound::driver(&load(rom)?, turns)?,
        ["record", rom, out, ref orders @ ..] => sound::record(&load(rom)?, out, orders)?,
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
