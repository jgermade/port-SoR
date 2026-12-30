//! Where one can stand in a round of the first game, and how high the floor is there.

use crate::{DataError, rom::Rom, round};
use alloc::vec::Vec;

/// Offsets from here to the kinds of floor of each round.
const FLOORS: u32 = 0x1_9C04;
/// The map has places for so many kinds.
const KINDS: usize = 16;

/// What the floor does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Floor {
    /// There is none, or it is further down.
    Air,
    /// A normal one.
    Still,
    /// One that carries to the right.
    ToRight,
    /// One that carries to the left.
    ToLeft,
}

/// The floor of a round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ground {
    /// The number of the round, from 0 on.
    pub round: u16,
    width: usize,
    /// A kind in each half of a byte: 8 pixels along the street, and 8 across it.
    map: Vec<u8>,
    kinds: [(Floor, u16); KINDS],
}

impl Ground {
    /// Reads the one of a round.
    pub fn read(rom: &Rom, number: u16) -> Result<Self, DataError> {
        let (map, width) = round::ground(rom, number)?;
        let word = |address| rom.u16(address).ok_or(DataError { address }).map(u32::from);
        let entry = FLOORS + 2 * u32::from(number);
        let at = FLOORS + word(entry)?;
        let (kinds, heights) = (at + word(at)?, at + word(at + 2)?);
        let mut all = [(Floor::Air, 0); KINDS];
        for (i, kind) in (0..).zip(&mut all) {
            // The lists are shorter than 16, and what follows them has other values.
            let floor = match rom.u8(kinds + i).ok_or(DataError { address: kinds + i })? {
                1 => Floor::Still,
                2 => Floor::ToRight,
                3 => Floor::ToLeft,
                _ => Floor::Air,
            };
            *kind = (floor, word(heights + 2 * i)? as u16);
        }
        Ok(Self { round: number, width, map, kinds: all })
    }

    /// The map as it is in the ROM, and its width.
    pub fn map(&self) -> (&[u8], usize) {
        (&self.map, self.width)
    }

    /// What is under a place, and at which height the floor is. Heights grow downwards.
    pub fn at(&self, x: i16, depth: i16, height: i16) -> (Floor, u16) {
        let [x, depth, height] = [x, depth, height].map(|n| n.max(0) as usize);
        let pair = self.map.get(depth / 8 * self.width + x / 16).copied().unwrap_or(0);
        let kind = if x % 16 < 8 { pair >> 4 } else { pair & 0xF };
        let (floor, level) = self.kinds[usize::from(kind)];
        (if height < usize::from(level) { Floor::Air } else { floor }, level)
    }

    /// A floor of one kind everywhere, for the tests.
    #[cfg(test)]
    pub(crate) fn flat(floor: Floor, level: u16) -> Self {
        Self { round: 0, width: 64, map: alloc::vec![0; 64 * 32], kinds: [(floor, level); KINDS] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_the_floor_from_the_air() {
        let mut ground = Ground::flat(Floor::Still, 160);
        ground.map[64 + 2] = 0x01;
        ground.kinds[1] = (Floor::ToLeft, 100);
        assert_eq!(ground.at(32, 8, 159), (Floor::Air, 160));
        assert_eq!(ground.at(32, 8, 160), (Floor::Still, 160));
        assert_eq!(ground.at(40, 15, 100), (Floor::ToLeft, 100));
        assert_eq!(ground.at(-5, -5, 200), (Floor::Still, 160));
    }
}
