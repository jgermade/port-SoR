//! Checks against the user's ROMs. Ignored, with a reason, when they are not there.
//! They hold no data taken from the ROMs, only checksums and addresses.

use port_sor_core::{
    rom::{Game, Rom},
    sound::Sound,
};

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

/// What was compared with the consoles of BlastEm and MAME: if this changes, tools/compare_audio.sh and
/// tools/compare_sound.sh have to say again that it is right.
#[test]
#[cfg_attr(not(has_sor1), ignore = "needs the user's ROM in roms/sor1.zip")]
fn the_first_game_sounds() {
    let file = std::fs::read(env!("PORT_SOR_ROM_1_PATH")).unwrap();
    let rom = Rom::load(&file).unwrap();
    let mut sound = Sound::new(&rom).unwrap();
    let mut sum = 0xCBF2_9CE4_8422_2325_u64;
    let mut loudest = [0; 4];
    // Silence, music, a hit on it, and a shout.
    for (part, order) in [None, Some(0x81), Some(0xA0), Some(0xD4)].into_iter().enumerate() {
        order.into_iter().for_each(|order| sound.order(order));
        for sample in (0..60).flat_map(|_| sound.picture()).flatten() {
            loudest[part] = loudest[part].max(sample.unsigned_abs());
            for byte in sample.to_le_bytes() {
                sum = (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01B3);
            }
        }
    }
    assert!(loudest[0] < 1000 && loudest[1..].iter().all(|most| *most > 3000), "{loudest:?}");
    assert_eq!(sum, 0xED1F_6EA5_EF3C_B625, "{sum:#x}");
}
