//! Command-line tools to look at what the core reads from a ROM.

use port_sor_core::rom::Rom;
use std::{env, error::Error, fs, process::ExitCode};

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["info", path] => {
            let file = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
            let rom = Rom::load(&file).map_err(|error| format!("{path}: {error}"))?;
            println!("{}", rom.edition().name);
            Ok(())
        }
        _ => Err("usage: port-sor-viewer info ROM".into()),
    }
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
