//! Platform-independent core of the engine.
//!
//! This crate does no I/O: callers hand it the bytes of the user's ROM. It is `no_std`
//! so that the compiler enforces that.
#![no_std]

extern crate alloc;

pub mod best;
pub mod boxes;
pub mod camera;
pub mod cast;
pub mod checksum;
pub mod count;
pub mod enemy;
pub mod game;
pub mod ground;
pub mod inflate;
pub mod last;
pub mod orders;
pub mod pack;
pub mod palette;
pub mod player;
pub mod police;
pub mod rom;
pub mod round;
pub mod screen;
pub mod sound;
pub mod sprite;
pub mod stage;
pub mod video;
pub mod world;
pub mod zip;

use core::fmt;

/// The ROM does not hold what the engine expects at this address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataError {
    /// Where the unexpected data is.
    pub address: u32,
}

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unexpected game data at {:#08x}", self.address)
    }
}

impl core::error::Error for DataError {}
