//! Animations of the first game: their frames, the pieces of each one, and how they become sprites.
//!
//! An object has the address of a table with its animations at `+$04`, and which one it is
//! doing at `+$08`. An animation is a list of frames. A frame is a list of pieces, and each piece is a
//! sprite of the video chip. The program draws them at `$00AF46`.

use crate::{DataError, boxes::BoxNumber, rom::Rom};
use alloc::vec::Vec;

/// The animation of a player who is thrown over a shoulder.
const OVER_SHOULDER: u16 = 0x92;
/// The size of a cell of the video chip, in pixels.
pub const CELL: i16 = 8;
/// Bit of the attributes of a sprite that mirrors it from left to right.
pub const MIRRORED: u16 = 0x800;

/// Bit of the attributes of a sprite that turns it upside down.
pub const UPSIDE_DOWN: u16 = 0x1000;

/// A piece of a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    /// Left side, from the position of the object.
    pub x: i16,
    /// Top, from the position of the object. Up is negative.
    pub y: i16,
    /// Size as the video chip has it: cells across less one in bits 2 and 3, and down in 0 and 1.
    pub size: u8,
    /// Priority, palette, mirrors and number of the first cell.
    pub attributes: u16,
}

impl Piece {
    /// Cells across and down.
    pub fn cells(&self) -> (i16, i16) {
        (i16::from(self.size >> 2 & 3) + 1, i16::from(self.size & 3) + 1)
    }
}

/// A frame of an animation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Where it is in the ROM.
    pub address: u32,
    /// Whether it is stored for the other side.
    pub mirrored: bool,
    /// Where it hits, or 0.
    pub attack: BoxNumber,
    /// Where it can be hit, or 0.
    pub body: BoxNumber,
    /// The graphics that a player needs in the video chip for this frame. See [`crate::cast`].
    pub parts: [u8; 2],
    /// The first ones are in front.
    pub pieces: Vec<Piece>,
}

/// An animation. It goes back to its first frame at the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Animation {
    /// Steps of the game that each frame lasts. For a player it is which list of durations to use instead: see
    /// [`crate::cast::durations`].
    pub duration: u8,
    /// In order.
    pub frames: Vec<Frame>,
}

impl Animation {
    /// Reads an animation: the one at `place` bytes from the start of the table. The frames of the players have
    /// two bytes more, with their graphics.
    pub fn read(rom: &Rom, table: u32, place: u16, player: bool) -> Result<Self, DataError> {
        let missing = |address| move || DataError { address };
        let entry = table + u32::from(place);
        let start = table + u32::from(rom.u16(entry).ok_or_else(missing(entry))?);
        let count = rom.u8(start).ok_or_else(missing(start))?;
        let duration = rom.u8(start + 1).ok_or_else(missing(start))?;
        // Axel has a frame more than what is written when he is thrown over a shoulder, and it is seen.
        let least = if player && place == OVER_SHOULDER { 2 } else { 0 };
        let frames = (0..u32::from(count.max(least)))
            .map(|n| {
                let entry = start + 2 + 2 * n;
                let word = rom.u16(entry).ok_or_else(missing(entry))?;
                Frame::read(rom, start + u32::from(word & 0x7FFF), word & 0x8000 != 0, player)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { duration, frames })
    }
}

impl Frame {
    fn read(rom: &Rom, address: u32, mirrored: bool, player: bool) -> Result<Self, DataError> {
        let byte = |offset: u32| {
            let address = address + offset;
            rom.u8(address).ok_or(DataError { address })
        };
        // A frame without pieces has a negative number here, and nothing else is read.
        let count = (byte(0)? as i8 + 1).max(0) as u32;
        // Each side has its boxes.
        let boxes = if mirrored { 3 } else { 1 };
        let (parts, first) = if player { ([byte(5)?, byte(6)?], 7) } else { ([0; 2], 5) };
        let pieces = (0..count)
            .map(|n| {
                let at = first + 5 * n;
                let signed = |offset| Ok(i16::from(byte(at + offset)? as i8));
                let attributes = u16::from_be_bytes([byte(at + 2)?, byte(at + 3)?]);
                let mut piece =
                    Piece { x: signed(4)?, y: signed(0)?, size: byte(at + 1)?, attributes };
                if mirrored {
                    let width = piece.cells().0 * CELL;
                    // The program does it with a byte.
                    piece.x = i16::from((piece.x + width).wrapping_neg() as i8);
                    piece.attributes ^= MIRRORED;
                }
                Ok(piece)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            address,
            mirrored,
            attack: BoxNumber(byte(boxes)?),
            body: BoxNumber(byte(boxes + 1)?),
            parts,
            pieces,
        })
    }

    /// The sprites of the video chip for this frame, as four words each, but without the link of the second one.
    /// `x` and `y` are those of the object in the chip, where the picture starts at 128.
    /// What is added to the attributes chooses the place of the graphics and the palette.
    pub fn sprites(&self, x: i16, y: i16, added: u16, in_front: bool) -> Vec<[u16; 4]> {
        let place = |piece: &Piece| {
            let (x, y) = (x.wrapping_add(piece.x) as u16, y.wrapping_add(piece.y) as u16);
            // The program does not draw the pieces that are out of here.
            let seen = (0x60..0x1E0).contains(&x) && (0x60..0x180).contains(&y);
            let attributes = piece.attributes.wrapping_add(added) | u16::from(in_front) << 15;
            seen.then(|| [y, u16::from(piece.size) << 8, attributes, x])
        };
        self.pieces.iter().filter_map(place).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rom::tests::made_up;

    /// A table with one animation, of the same frame for both sides: a piece of 2 by 3 cells.
    const TABLE: [u8; 20] = [
        0, 2, // The animation starts at 2.
        2, 9, 0, 6, 0x80, 6, // Two frames of 9 steps.
        0, 1, 2, 3, 4, 5, 6, // One piece, the boxes and the graphics.
        0xF0, 0x06, 0x05, 0x80, 0xFC, // y -16, x -4
    ];

    #[test]
    fn reads_both_sides_of_a_frame() {
        let animation = Animation::read(&made_up(&TABLE), 0, 0, true).unwrap();
        assert_eq!(animation.duration, 9);
        let [right, left] = &animation.frames[..] else { panic!() };
        assert_eq!((right.attack, right.body), (BoxNumber(1), BoxNumber(2)));
        assert_eq!((left.attack, left.body), (BoxNumber(3), BoxNumber(4)));
        assert_eq!(right.parts, [5, 6]);
        assert_eq!(right.pieces, [Piece { x: -4, y: -16, size: 6, attributes: 0x580 }]);
        assert_eq!(left.pieces, [Piece { x: -12, y: -16, size: 6, attributes: 0xD80 }]);
        assert_eq!(right.pieces[0].cells(), (2, 3));
    }

    #[test]
    fn leaves_out_what_is_not_seen() {
        let animation = Animation::read(&made_up(&TABLE), 0, 0, true).unwrap();
        let frame = &animation.frames[0];
        assert_eq!(frame.sprites(0x100, 0x100, 0x2000, true), [[0xF0, 0x600, 0xA580, 0xFC]]);
        assert!(frame.sprites(0x63, 0x100, 0, false).is_empty());
        assert!(frame.sprites(0x100, 0x190, 0, false).is_empty());
        assert!(frame.sprites(-0x100, 0x100, 0, false).is_empty());
    }

    #[test]
    fn says_where_the_data_ends() {
        let error = Animation::read(&made_up(&TABLE[..18]), 0, 0, true);
        assert_eq!(error, Err(DataError { address: 18 }));
    }
}
