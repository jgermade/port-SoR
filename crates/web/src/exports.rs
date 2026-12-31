//! The functions that the page calls. It reads and writes what they point to in the memory of the module.

use crate::Player;
use port_sor_core::{
    cast::PLAYERS,
    game::{Setup, Start},
    sound,
};
use std::cell::RefCell;

/// Times that each player may go on when they have no lives left, as in the original.
const CONTINUES: u8 = 3;

thread_local! {
    static PLAYER: RefCell<Player> = RefCell::default();
}

macro_rules! exports {
    ($($(#[$doc:meta])* fn $name:ident($($argument:ident: $type:ty),*) -> $result:ty { |$player:ident| $body:expr })*) => {
        $(
            $(#[$doc])*
            // The name is ours alone, so it is not mixed up with that of another function.
            #[allow(unsafe_code)]
            #[unsafe(no_mangle)]
            pub extern "C" fn $name($($argument: $type),*) -> $result {
                PLAYER.with_borrow_mut(|$player| $body)
            }
        )*
    };
}

exports! {
    /// A place for a file of this size.
    fn file(size: usize) -> *mut u8 { |player| {
        player.file = vec![0; size];
        player.file.as_mut_ptr()
    } }
    /// Takes the ROM that is in the last [`file`].
    fn load() -> bool { |player| player.load() }
    /// Begins a round with one player, or with two: the second one is not here if there is no such character. Lives
    /// are in decimal.
    fn start(round: u16, first: u8, second: u8, level: u8, lives: u8, random: u32) -> bool { |player| {
        let start = |character| Start { player: character, lives, score: 0, calls: 1, extra: 0 };
        let players = [Some(first), (usize::from(second) < PLAYERS.len()).then_some(second)].map(|it| it.map(start));
        let (gone, continues, lives_again) = ([None; 2], [CONTINUES; 2], lives);
        player.start(Setup { round, level, random, steps: 0, players, gone, joins: Some(lives), continues, lives_again, best: player.best })
    } }
    /// A step: see [`Player::step`].
    fn step(first: u8, second: u8) -> u8 { |player| player.step([first, second]) }
    /// Whether there are two players: the second one can come in with START.
    fn two() -> bool { |player| player.has_two() }
    /// The picture, with four bytes for each pixel.
    fn picture() -> *const u8 { |player| player.picture.as_ptr() }
    /// Makes the sound of the next picture. Says how many numbers there are, for left and right.
    fn play() -> usize { |player| {
        player.play();
        player.samples.len()
    } }
    /// The last sound.
    fn samples() -> *const i16 { |player| player.samples.as_ptr() }
    /// Samples in a second.
    fn rate() -> u32 { |_player| sound::SAMPLE_RATE }
    /// What went wrong: its size, and its text in UTF-8.
    fn message_size() -> usize { |player| player.message.len() }
    /// See [`message_size`].
    fn message() -> *const u8 { |player| player.message.as_ptr() }
}
