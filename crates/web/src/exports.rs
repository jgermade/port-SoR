//! The functions that the page calls. It reads and writes what they point to in the memory of the module.

use crate::Player;
use port_sor_core::{game::Setup, sound};
use std::cell::RefCell;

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
    /// Begins a round. Lives are in decimal.
    fn start(round: u16, character: u8, level: u8, lives: u8, random: u32) -> bool { |player| {
        player.start(Setup { round, player: character, level, lives, random, steps: 0, score: 0, calls: 1, extra: 0 })
    } }
    /// A step: see [`Player::step`].
    fn step(held: u8) -> u8 { |player| player.step(held) }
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
