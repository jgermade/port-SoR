//! The backgrounds of the rounds of the first game.
//!
//! Each round has cells, colors and two planes. A plane is a map of blocks, and a block is 2 by 2 cells. In the ROM the
//! map is cut into pieces of 16 by 16 blocks, with a list of which piece goes where. The program loads them at `$019848`.

use crate::{DataError, pack, palette, rom::Rom};
use alloc::{vec, vec::Vec};

/// How many rounds there are.
pub const ROUNDS: u16 = 8;
/// Side of a block, in cells.
pub const BLOCK: usize = 2;
/// Offsets from here to what each round has.
const TABLE: u32 = 0x5_F5B8;
/// Offsets from here to the map of each plane of each round.
const MAPS: u32 = 0x5_F788;
/// Side of a piece of map, in blocks.
const PIECE: usize = 16;
/// The program copies this from the unpacked cells, or less if it goes over the end of the memory.
const CELL_BYTES: usize = 0x97 * 128;
/// The program of the sound chip. It is unpacked just before the cells and in part at the same place, and what is left
/// of it after them goes to the video chip too. Some trees of the third round have that.
const DRIVER: u32 = 0x7_95A2;
const DRIVER_START: usize = 0x1000;

/// One of the two planes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plane {
    /// In blocks.
    pub width: usize,
    /// In blocks.
    pub height: usize,
    /// Row by row, the number of each block.
    pub map: Vec<u8>,
    /// Cells of each block: the two above and the two below.
    pub blocks: Vec<[u16; 4]>,
    /// Where the camera starts.
    pub start: [u16; 2],
}

impl Plane {
    /// The cell at a place, counted in cells, with its attributes.
    pub fn cell(&self, x: usize, y: usize) -> Option<u16> {
        let (column, row) = (x / BLOCK, y / BLOCK);
        if column >= self.width {
            return None;
        }
        let block = *self.map.get(row * self.width + column)?;
        Some(self.blocks.get(usize::from(block))?[y % BLOCK * BLOCK + x % BLOCK])
    }
}

/// What the program loads when a round starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Round {
    /// Cells: where they go in the memory of the video chip, and their bytes.
    pub cells: Vec<(usize, Vec<u8>)>,
    /// Planes A and B.
    pub planes: [Plane; 2],
    /// Colors, on top of those that are already there.
    colors: u32,
}

impl Round {
    /// Reads a round, from 0 on.
    pub fn read(rom: &Rom, number: u16) -> Result<Self, DataError> {
        if number >= ROUNDS {
            return Err(DataError { address: TABLE });
        }
        let word = |address| rom.u16(address).ok_or(DataError { address });
        let long = |address| rom.u32(address).ok_or(DataError { address });
        let at = TABLE + u32::from(word(TABLE + 2 * u32::from(number))?);
        let mut buffer = pack::bytes(rom, DRIVER)?;
        buffer.drain(..DRIVER_START.min(buffer.len()));
        let mut cells = Vec::new();
        for entry in [at, at + 8] {
            // An order for the video chip to write from an address on.
            let order = long(entry)?;
            let place = (order >> 16 & 0x3FFF | (order & 3) << 14) as usize;
            let data = pack::bytes(rom, long(entry + 4)?)?;
            let covered = data.len().min(buffer.len());
            buffer.splice(..covered, data);
            let size = CELL_BYTES.min(0x1_0000 - place).min(buffer.len());
            cells.push((place, buffer[..size].to_vec()));
        }
        let plane = |index: u32| {
            let blocks = pack::cells(rom, long(at + 16 + 4 * index)?)?;
            let blocks = blocks.as_chunks().0.to_vec();
            let about = at + 32 + 12 * index;
            let (width, height) = (word(about)?.into(), word(about + 2)?.into());
            let entry = MAPS + 4 * u32::from(number) + 2 * index;
            let whole = word(about + 4)? == 2;
            let map = map(rom, MAPS + u32::from(word(entry)?), width, height, whole)?;
            Ok(Plane { width, height, map, blocks, start: [word(about + 6)?, word(about + 8)?] })
        };
        Ok(Self { cells, planes: [plane(0)?, plane(1)?], colors: long(at + 28)? })
    }

    /// The colors of the round with their places.
    pub fn color_places(&self, rom: &Rom) -> Result<Vec<(usize, u16)>, DataError> {
        // No color has this value.
        const NONE: u16 = u16::MAX;
        let mut colors = [NONE; palette::COLORS];
        self.colors(rom, &mut colors)?;
        Ok(colors.into_iter().enumerate().filter(|(_, color)| *color != NONE).collect())
    }

    /// Puts the colors of the round over others.
    pub fn colors(&self, rom: &Rom, colors: &mut [u16; palette::COLORS]) -> Result<(), DataError> {
        palette::load(rom, self.colors, colors)
    }
}

/// The map of the kinds of floor, and how many bytes it has for each 8 pixels across the street. Each byte has two
/// places of 8 pixels along it.
pub fn ground(rom: &Rom, number: u16) -> Result<(Vec<u8>, usize), DataError> {
    let word = |address| rom.u16(address).ok_or(DataError { address });
    let entry = TABLE + 2 * u32::from(number);
    if number >= ROUNDS {
        return Err(DataError { address: entry });
    }
    let at = TABLE + u32::from(word(entry)?);
    let map = rom.u32(at + 24).ok_or(DataError { address: at + 24 })?;
    // It is as wide as plane A, whose blocks have 16 pixels.
    Ok((pack::bytes(rom, map)?, word(at + 32)?.into()))
}

fn map(
    rom: &Rom,
    address: u32,
    width: usize,
    height: usize,
    whole: bool,
) -> Result<Vec<u8>, DataError> {
    let word = |address| rom.u16(address).ok_or(DataError { address });
    let pieces = pack::bytes(rom, rom.u32(address).ok_or(DataError { address })?)?;
    let mut map = vec![0; width * height];
    let mut put = |address, start: usize, piece: u16, rows: usize| {
        for row in 0..rows {
            let from = usize::from(piece) * PIECE * PIECE + row * PIECE;
            let to = start + row * width;
            let (Some(source), Some(target)) =
                (pieces.get(from..from + PIECE), map.get_mut(to..to + PIECE))
            else {
                return Err(DataError { address });
            };
            target.copy_from_slice(source);
        }
        Ok(())
    };
    let mut at = address + 6;
    if whole {
        // The round that goes up has all its pieces, whole.
        at += 8;
        for place in 0..height / PIECE * (width / PIECE) {
            let across = width / PIECE;
            put(at, place / across * PIECE * width + place % across * PIECE, word(at)?, PIECE)?;
            at += 2;
        }
        return Ok(map);
    }
    let mut start = 0;
    // Rows of pieces, which can be cut: rows of blocks less one, 6 bytes about how it moves, and the list.
    while word(at)? & 0x8000 == 0 {
        let rows = usize::from(word(at)?) + 1;
        at += 8;
        let mut place = start;
        while word(at)? & 0x8000 == 0 {
            put(at, place, word(at)?, rows)?;
            place += PIECE;
            at += 2;
        }
        start += usize::from(word(at + 2)?);
        at += 4;
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rom::tests::made_up;

    /// Two pieces of map, of blocks 1 and 2, packed: one loose byte, and long copies of it.
    fn pieces() -> Vec<u8> {
        // Loose, long, loose, long and the end. Orders from the low bit: 1, 01, 1, 01 and 01, read as 1 0 1 1 0 1 0 1.
        vec![0b1010_1101, 0, 1, 0xFF, 0xF8, 254, 2, 0xFF, 0xF8, 254, 0, 0, 0]
    }

    #[test]
    fn puts_the_pieces_in_their_places() {
        // Rows of pieces: the first of 15 rows of blocks with pieces 1 and 0, and the second of one row with 0 and 0.
        let list = [0, 14, 0, 0, 0, 1, 0, 0xFFFF, 15 * 32, 0, 0, 0, 0, 0, 0, 0xFFFF, 0, 0xFFFF];
        let mut data = vec![0, 0, 0, 64];
        data.extend(list.iter().flat_map(|word: &u16| word.to_be_bytes()));
        data.resize(64, 0);
        data.extend(pieces());
        let map = map(&made_up(&data), 0, 32, 16, false).unwrap();
        assert_eq!((map[0], map[16], map[14 * 32]), (2, 1, 2));
        assert_eq!((map[15 * 32], map[511]), (1, 1));
    }

    #[test]
    fn a_whole_map_has_only_the_list() {
        let list = [0, 0, 0, 0, 0, 0, 1];
        let mut data = vec![0, 0, 0, 64];
        data.extend(list.iter().flat_map(|word: &u16| word.to_be_bytes()));
        data.resize(64, 0);
        data.extend(pieces());
        let map = map(&made_up(&data), 0, 16, 32, true).unwrap();
        assert_eq!((map[0], map[255], map[256], map[511]), (1, 1, 2, 2));
    }

    #[test]
    fn finds_a_cell_in_its_block() {
        let plane = Plane {
            width: 2,
            height: 1,
            map: vec![0, 1],
            blocks: vec![[1, 2, 3, 4], [5, 6, 7, 8]],
            start: [0; 2],
        };
        assert_eq!((plane.cell(1, 0), plane.cell(2, 1)), (Some(2), Some(7)));
        assert_eq!((plane.cell(4, 0), plane.cell(0, 2)), (None, None));
    }
}
