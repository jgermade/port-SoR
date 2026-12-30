//! Checks against the user's ROMs. Ignored, with a reason, when they are not there.
//! They hold no data taken from the ROMs, only checksums and addresses.

use port_sor_core::rom::{Game, Rom};

fn check(path: &str, game: Game) {
    let file = std::fs::read(path).expect("the ROM could be read at build time");
    let rom = Rom::load(&file).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(rom.edition().game, game);
    // The header says where the ROM ends.
    assert_eq!(rom.u32(0x1A4), Some(rom.edition().size as u32 - 1));
}

#[test]
#[cfg_attr(not(has_sor1), ignore = "needs the user's ROM in roms/sor1.zip")]
fn loads_the_first_game() {
    check(env!("PORT_SOR_ROM_1_PATH"), Game::One);
}

#[test]
#[cfg_attr(not(has_sor2), ignore = "needs the user's ROM in roms/sor2.zip")]
fn loads_the_second_game() {
    check(env!("PORT_SOR_ROM_2_PATH"), Game::Two);
}

#[test]
#[cfg_attr(not(has_sor3), ignore = "needs the user's ROM in roms/sor3.zip")]
fn loads_the_third_game() {
    check(env!("PORT_SOR_ROM_3_PATH"), Game::Three);
}
