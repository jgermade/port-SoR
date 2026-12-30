//! Colors, as the video chip has them: `0000BBB0GGG0RRR0`.

use crate::{DataError, rom::Rom};

/// Colors in the video chip: 4 palettes of 16.
pub const COLORS: usize = 64;

/// Puts a list of colors of the ROM in its places. Each word has a color, where it goes in the bits that a
/// color leaves free, and a mark in the last one of the list.
pub fn load(rom: &Rom, mut address: u32, colors: &mut [u16; COLORS]) -> Result<(), DataError> {
    // No list is longer than this. It only stops a wrong address.
    for _ in 0..COLORS {
        let word = rom.u16(address).ok_or(DataError { address })?;
        let place = word >> 12 | word & 0x10 | (word & 0x100) >> 3;
        colors[usize::from(place)] = word & 0xEEE;
        if word & 1 != 0 {
            return Ok(());
        }
        address += 2;
    }
    Err(DataError { address })
}

/// Red, green and blue of a color. The steps are not even in the console; these are those of BlastEm.
pub fn rgb(color: u16) -> [u8; 3] {
    const LEVELS: [u8; 8] = [0, 49, 87, 119, 146, 174, 206, 255];
    [1, 5, 9].map(|shift| LEVELS[usize::from(color >> shift & 7)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rom::tests::made_up;

    #[test]
    fn puts_each_color_in_its_place() {
        // Color 2 of palette 0, 15 of palette 3, and the rest is not read.
        let rom = made_up(&[0x22, 0x46, 0xF1, 0x1F, 0x3E, 0xEE]);
        let mut colors = [0xAAA; COLORS];
        load(&rom, 0, &mut colors).unwrap();
        assert_eq!((colors[2], colors[63], colors[3]), (0x246, 0x00E, 0xAAA));
        assert_eq!(load(&rom, 4, &mut colors), Err(DataError { address: 6 }));
    }

    #[test]
    fn turns_colors_into_rgb() {
        assert_eq!(rgb(0x00E), [255, 0, 0]);
        assert_eq!(rgb(0x2E0), [0, 255, 49]);
    }
}
