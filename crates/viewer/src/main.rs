//! Command-line tools to look at what the core reads from a ROM.

mod compare;
mod html;

use port_sor_core::{cast::AXEL, rom::Rom};
use std::{env, error::Error, fs, process::ExitCode};

const USAGE: &str = "usage: port-sor-viewer info ROM
       port-sor-viewer html ROM OUT.html
       port-sor-viewer drawings ROM
       port-sor-viewer sprites ROM STEPS.wram
       port-sor-viewer pictures ROM SCENES";

fn load(path: &str) -> Result<Rom, Box<dyn Error>> {
    let file = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    Ok(Rom::load(&file).map_err(|error| format!("{path}: {error}"))?)
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["info", path] => println!("{}", load(path)?.edition().name),
        ["html", rom, out] => fs::write(out, html::page(&load(rom)?, &AXEL, &html::AXEL_ACTIONS)?)?,
        ["drawings", rom] => compare::drawings(&load(rom)?)?,
        ["sprites", rom, steps] => compare::sprites(&load(rom)?, steps)?,
        ["pictures", rom, scenes] => compare::pictures(&load(rom)?, scenes)?,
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
