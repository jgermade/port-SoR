//! Boxes that tell what touches what, in the first game.

use crate::{DataError, rom::Rom};

/// Whose boxes they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// The players, and the objects of kind `$58`.
    Player,
    /// All the others.
    Other,
}

impl Owner {
    /// Where the boxes are.
    fn boxes(self) -> u32 {
        match self {
            Self::Player => 0x1_ABA8,
            Self::Other => 0x1_A68E,
        }
    }
}

/// The depths that boxes choose from.
const DEPTHS: u32 = 0x1_AB8E;

/// Which box. 0 is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoxNumber(pub u8);

/// From where, relative to the object, and how much.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    /// The lowest value.
    pub start: i16,
    /// How far from it the highest value is.
    pub length: i16,
}

/// A box. Two of them touch when their three ranges do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volume {
    /// Along the street.
    pub x: Range,
    /// Across the street.
    pub depth: Range,
    /// Up is negative.
    pub height: Range,
}

impl BoxNumber {
    /// Reads the box, if it is one.
    pub fn read(self, rom: &Rom, owner: Owner) -> Result<Option<Volume>, DataError> {
        if self.0 == 0 {
            return Ok(None);
        }
        let address = owner.boxes() + 5 * u32::from(self.0);
        let range = |address| {
            let word = rom.u16(address).ok_or(DataError { address })?;
            let [start, length] = word.to_be_bytes().map(|byte| i16::from(byte as i8));
            Ok(Range { start, length })
        };
        let depth = rom.u8(address + 2).ok_or(DataError { address })?;
        Ok(Some(Volume {
            x: range(address)?,
            depth: range(DEPTHS + 2 * u32::from(depth))?,
            height: range(address + 3)?,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rom::tests::made_up;

    #[test]
    fn reads_a_box_of_each_owner() {
        let mut data = [0; 0x1_ABA8 + 10];
        data[0x1_A68E + 5..][..5].copy_from_slice(&[0xF8, 16, 1, 0xC4, 60]);
        data[0x1_ABA8 + 5..][..5].copy_from_slice(&[8, 9, 0, 0xFF, 1]);
        data[0x1_AB8E + 2..][..2].copy_from_slice(&[0xF6, 20]);
        let rom = made_up(&data);
        let read = |owner| BoxNumber(1).read(&rom, owner).unwrap().unwrap();
        let other = read(Owner::Other);
        assert_eq!(other.x, Range { start: -8, length: 16 });
        assert_eq!(other.depth, Range { start: -10, length: 20 });
        assert_eq!(other.height, Range { start: -60, length: 60 });
        assert_eq!(read(Owner::Player).x, Range { start: 8, length: 9 });
        assert_eq!(BoxNumber(0).read(&rom, Owner::Player), Ok(None));
        assert!(BoxNumber(2).read(&rom, Owner::Player).is_err());
    }
}
