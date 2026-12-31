//! Where the ROM of the first game has each character.

use crate::{
    DataError, palette,
    rom::Rom,
    sprite::{Animation, Frame},
    video::{CELL_BYTES, Cell},
};
use alloc::vec::Vec;

/// The first cell of player 1 in the video chip. The numbers in the frames of the players start here.
const FIRST_CELL: u16 = 0x580;
/// The second half of the cells of a player goes from here on.
const SECOND_CELL: u16 = 0x5A0;
/// Cells that are copied for each half. The first one has two more, which the second one covers.
const CELLS: [u16; 2] = [0x22, 0x20];
/// Tables with where the graphics of each half are, as orders for the video chip.
const PARTS: [u32; 2] = [0x1_A160, 0x1_A53E];
/// Lists with the duration of each frame of a player.
const DURATIONS: u32 = 0x3A30;
/// The colors that are always there: those of the players and of the bar at the top.
const COMMON_COLORS: u32 = 0x1_15AC;

/// A character that can be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Player {
    /// Name.
    pub name: &'static str,
    /// Table of animations.
    pub animations: u32,
    /// How many there are, one after another for each side.
    pub actions: u16,
}

/// Those that can be chosen, by the number that the program gives them.
pub const PLAYERS: [Player; 3] = [
    Player { name: "Axel", animations: 0x4_9AE0, actions: 40 },
    Player { name: "Adam", animations: 0x5_3EFE, actions: 40 },
    Player { name: "Blaze", animations: 0x5_E90A, actions: 40 },
];

impl Player {
    /// One of the animations, to the right or to the left. Some places of the table have none.
    pub fn animation(
        &self,
        rom: &Rom,
        action: u16,
        left: bool,
    ) -> Result<Option<Animation>, DataError> {
        let place = 4 * action + 2 * u16::from(left);
        let address = self.animations + u32::from(place);
        if rom.u16(address).ok_or(DataError { address })? == 0 {
            return Ok(None);
        }
        Animation::read(rom, self.animations, place, true).map(Some)
    }
}

/// The steps of the game that each frame of an animation of a player lasts. The program can hold a frame for longer.
/// It uses 100 for the frames that last until something happens.
pub fn durations(rom: &Rom, animation: &Animation) -> Result<Vec<u8>, DataError> {
    let address = DURATIONS + 2 * u32::from(animation.duration);
    let list = DURATIONS + u32::from(rom.u16(address).ok_or(DataError { address })?);
    (list..)
        .take(animation.frames.len())
        .map(|address| rom.u8(address).ok_or(DataError { address }))
        .collect()
}

/// The colors that are always in the video chip.
pub fn common_colors(rom: &Rom) -> Result<[u16; palette::COLORS], DataError> {
    let mut colors = [0; palette::COLORS];
    palette::load(rom, COMMON_COLORS, &mut colors)?;
    Ok(colors)
}

/// Where the cells of a part of a frame of a player are, by the table that has it.
pub(crate) fn source(rom: &Rom, half: usize, part: u8) -> Result<u32, DataError> {
    let entry = PARTS[half] + 6 * u32::from(part);
    // The orders are `$95`, `$96` and `$97`, each with a byte of the address in words.
    let byte = |at| rom.u8(entry + at).map(u32::from).ok_or(DataError { address: entry + at });
    if [byte(0)?, byte(2)?, byte(4)?] != [0x95, 0x96, 0x97] {
        return Err(DataError { address: entry });
    }
    Ok((byte(5)? << 16 | byte(3)? << 8 | byte(1)?) * 2)
}

/// A cell of a frame of a player, by the number that its pieces have. There is none if the frame does not bring it.
pub fn cell(rom: &Rom, frame: &Frame, number: u16) -> Result<Option<Cell>, DataError> {
    // The program copies the second half after the first one, so it wins where both have the cell.
    for (half, first) in [(1, SECOND_CELL), (0, FIRST_CELL)] {
        let part = frame.parts[half];
        let Some(offset) = number.checked_sub(first).filter(|offset| *offset < CELLS[half]) else {
            continue;
        };
        if part == 0 {
            continue;
        }
        let address = source(rom, half, part)? + u32::from(offset) * CELL_BYTES as u32;
        return rom.array(address).map(|cell| Some(Cell(cell))).ok_or(DataError { address });
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{boxes::BoxNumber, rom::tests::made_up};
    use alloc::vec;

    fn frame(parts: [u8; 2]) -> Frame {
        let none = BoxNumber(0);
        Frame { address: 0, mirrored: false, attack: none, body: none, parts, pieces: Vec::new() }
    }

    #[test]
    fn finds_the_cells_of_a_frame() {
        let mut data = vec![0; 0x3_0000];
        // Part 1 of the first half is at `$020000`, and of the second half at `$021000`.
        data[0x1_A166..][..6].copy_from_slice(&[0x95, 0, 0x96, 0, 0x97, 1]);
        data[0x1_A544..][..6].copy_from_slice(&[0x95, 0, 0x96, 8, 0x97, 1]);
        data[0x2_0020] = 1;
        data[0x2_0400] = 2;
        data[0x2_1000] = 3;
        let rom = made_up(&data);
        let first =
            |parts, number| cell(&rom, &frame(parts), number).unwrap().map(|cell| cell.0[0]);
        assert_eq!(first([1, 0], 0x581), Some(1));
        assert_eq!(first([1, 0], 0x5A0), Some(2));
        assert_eq!(first([1, 1], 0x5A0), Some(3));
        assert_eq!(first([1, 0], 0x5A2), None);
        assert_eq!(first([0, 1], 0x581), None);
        assert!(cell(&rom, &frame([2, 0]), 0x580).is_err());
    }

    #[test]
    fn reads_the_durations_of_a_player() {
        let mut data = vec![0; 0x3A40];
        data[0x3A33] = 4;
        data[0x3A34..0x3A37].copy_from_slice(&[7, 8, 9]);
        let animation = Animation { duration: 1, frames: vec![frame([0; 2]), frame([0; 2])] };
        assert_eq!(durations(&made_up(&data), &animation), Ok(vec![7, 8]));
    }
}
