//! Checks against the user's ROMs. Ignored, with a reason, when they are not there.
//! They hold no data taken from the ROMs, only checksums and addresses.

use port_sor_core::{
    best::Best,
    game,
    last::Left,
    player::{Pad, button},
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

/// What was compared with BlastEm: if this changes, `port-sor-viewer game` with a recording has to say again that it
/// is right.
#[test]
#[cfg_attr(not(has_sor1), ignore = "needs the user's ROM in roms/sor1.zip")]
fn the_first_round_is_played() {
    let file = std::fs::read(env!("PORT_SOR_ROM_1_PATH")).unwrap();
    let rom = Rom::load(&file).unwrap();
    let sums = [0, 1, 2].map(|player| {
        let setup = game::Setup {
            round: 0,
            level: 1,
            random: 0,
            steps: 0,
            players: [Some(game::Start { player, lives: 3, score: 0, calls: 1, extra: 0 }), None],
            gone: [None; 2],
            joins: Some(3),
            continues: [0; 2],
            lives_again: 3,
            best: None,
        };
        let mut game = game::Game::new(rom.clone(), setup).unwrap();
        let mut sum = 0xCBF2_9CE4_8422_2325_u64;
        let mut sounds = 0;
        for step in 0..1500 {
            // To the right, with a hit now and then.
            let pressed = if step % 8 == 0 { button::B } else { 0 };
            let held = pressed | if step % 200 < 100 { button::RIGHT } else { 0 };
            game.step([Pad { held, pressed }, Pad::default()]).unwrap();
            for number in game.orders.iter() {
                sounds += 1;
                sum = (sum ^ u64::from(number)).wrapping_mul(0x100_0000_01B3);
            }
            if step % 50 == 0 {
                for color in game.draw().unwrap() {
                    sum = (sum ^ u64::from(color)).wrapping_mul(0x100_0000_01B3);
                }
            }
        }
        assert!(sounds > 50);
        sum
    });
    let right = [0xFE8F_ED9E_01FA_AC21, 0x8C0E_AE1F_768D_2ADF, 0xD908_FD0B_465B_F79B];
    assert_eq!(sums, right, "{sums:#x?}");
}

fn start(player: u8, lives: u8) -> Option<game::Start> {
    Some(game::Start { player, lives, score: 0, calls: 1, extra: 0 })
}

fn setup(round: u16, level: u8, players: [Option<game::Start>; 2], times: u8) -> game::Setup {
    let (gone, continues) = ([None; 2], [times; 2]);
    game::Setup {
        round,
        level,
        random: 0,
        steps: 0,
        players,
        gone,
        joins: None,
        continues,
        lives_again: 3,
        best: None,
    }
}

fn mix(sum: &mut u64, number: u32) {
    *sum = (*sum ^ u64::from(number)).wrapping_mul(0x100_0000_01B3);
}

/// The same with two, in the rounds that there are.
#[test]
#[cfg_attr(not(has_sor1), ignore = "needs the user's ROM in roms/sor1.zip")]
fn two_play() {
    let file = std::fs::read(env!("PORT_SOR_ROM_1_PATH")).unwrap();
    let rom = Rom::load(&file).unwrap();
    let sums =
        [(0, [0, 1]), (1, [1, 2]), (2, [2, 0]), (3, [0, 2]), (4, [1, 0]), (5, [2, 1]), (6, [0, 1])]
            .map(|(round, players)| {
                let players = players.map(|player| start(player, 3));
                let setup = setup(round, 1, players, 0);
                let mut game = game::Game::new(rom.clone(), setup).unwrap();
                let mut sum = 0xCBF2_9CE4_8422_2325_u64;
                for step in 0..1500 {
                    let pads = [(8, 200), (10, 170)].map(|(hits, walks)| {
                        let pressed = if step % hits == 0 { button::B } else { 0 };
                        let held = pressed | if step % walks < 100 { button::RIGHT } else { 0 };
                        Pad { held, pressed }
                    });
                    game.step(pads).unwrap();
                    game.orders.iter().for_each(|number| mix(&mut sum, number.into()));
                    if step % 50 == 0 {
                        game.draw()
                            .unwrap()
                            .into_iter()
                            .for_each(|color| mix(&mut sum, color.into()));
                    }
                }
                sum
            });
    let right = [
        0xE9BE_5A99_BADC_8823,
        0x3FF3_A907_2FD6_5E86,
        0xB7DE_E3B8_EA4A_4552,
        0x5951_5F9C_A94A_14A2,
        0x2ABE_6C70_4E82_8611,
        0x7B18_12D5_EB78_007E,
        0x1F23_E13C_4A3C_E312,
    ];
    assert_eq!(sums, right, "{sums:#x?}");
}

/// The table of the best ones before anybody plays, the same as in the RAM of the original.
#[test]
#[cfg_attr(not(has_sor1), ignore = "needs the user's ROM in roms/sor1.zip")]
fn the_first_best_ones_are_read() {
    let file = std::fs::read(env!("PORT_SOR_ROM_1_PATH")).unwrap();
    let best = Best::first(&Rom::load(&file).unwrap()).unwrap();
    let mut sum = 0xCBF2_9CE4_8422_2325_u64;
    for entry in best.0 {
        mix(&mut sum, entry.score);
        entry.name.into_iter().for_each(|letter| mix(&mut sum, letter.into()));
        mix(&mut sum, entry.round.into());
    }
    assert!(best.0.is_sorted_by(|one, next| one.score > next.score));
    assert_eq!(sum, 0x5259_D6EC_6D1F_F6FD, "{sum:#x}");
}

/// Nobody plays: they lose their lives one after another, and it goes on until both have none left.
#[test]
#[cfg_attr(not(has_sor1), ignore = "needs the user's ROM in roms/sor1.zip")]
fn it_is_over_when_both_have_no_lives_left() {
    let file = std::fs::read(env!("PORT_SOR_ROM_1_PATH")).unwrap();
    let rom = Rom::load(&file).unwrap();
    let players = [start(0, 1), start(2, 4)];
    let mut game = game::Game::new(rom, setup(0, 3, players, 0)).unwrap();
    let mut here = vec![[true; 2]];
    for _ in 0..60_000 {
        game.step([Pad::default(); 2]).unwrap();
        let now = [game.world.player.here, game.world.mate.here];
        if here.last() != Some(&now) {
            here.push(now);
        }
        if game.moment == game::Moment::Over {
            break;
        }
    }
    assert_eq!(game.moment, game::Moment::Over);
    assert_eq!(here[..2], [[true; 2], [false, true]]);
}

/// Nobody plays, and who is asked whether they go on says yes, then changes the answer.
#[test]
#[cfg_attr(not(has_sor1), ignore = "needs the user's ROM in roms/sor1.zip")]
fn who_has_no_lives_left_may_go_on() {
    let file = std::fs::read(env!("PORT_SOR_ROM_1_PATH")).unwrap();
    let rom = Rom::load(&file).unwrap();
    let mut game = game::Game::new(rom, setup(0, 3, [start(0, 0), None], 2)).unwrap();
    let press = |pressed| [Pad { held: pressed, pressed }, Pad::default()];
    let wait = |game: &mut game::Game, found: fn(&game::Game) -> bool| {
        for _ in 0..30_000 {
            if found(game) {
                return;
            }
            game.step([Pad::default(); 2]).unwrap();
        }
        panic!("it never comes");
    };
    let is_asked = |game: &game::Game| matches!(game.left[0], Left::Asked(_));
    wait(&mut game, is_asked);
    assert!(!game.world.player.here && !game.world.player.gone);
    let time = game.time.0;
    for _ in 0..500 {
        game.step([Pad::default(); 2]).unwrap();
    }
    assert_eq!((is_asked(&game), game.time.0), (true, time), "it waits for as long as it takes");
    game.step(press(button::B)).unwrap();
    game.step([Pad::default(); 2]).unwrap();
    assert_eq!((game.left[0], game.continues), (Left::Nothing, [1, 2]));
    let player = &game.world.player;
    assert_eq!((player.here, player.lives, player.score), (true, 3, 0));
    wait(&mut game, is_asked);
    game.step(press(button::DOWN)).unwrap();
    game.step(press(button::START)).unwrap();
    game.step([Pad::default(); 2]).unwrap();
    assert!(game.world.player.gone);
    let mut steps = 0;
    while game.moment != game::Moment::Over {
        game.step(press(button::B)).unwrap();
        steps += 1;
    }
    assert_eq!((steps, game.continues), (258, [0, 2]));
}
