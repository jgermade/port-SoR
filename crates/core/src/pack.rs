//! The two ways in which the first game packs its data.

use crate::{DataError, rom::Rom};
use alloc::vec::Vec;

/// Nothing packed is longer. It only stops wrong data.
const LONGEST: usize = 0x1_0000;

/// Reads the ROM in order.
struct Source<'a> {
    rom: &'a Rom,
    address: u32,
}

impl Source<'_> {
    fn byte(&mut self) -> Result<u8, DataError> {
        let byte = self.rom.u8(self.address).ok_or(DataError { address: self.address })?;
        self.address += 1;
        Ok(byte)
    }

    fn word(&mut self) -> Result<u16, DataError> {
        Ok(u16::from_be_bytes([self.byte()?, self.byte()?]))
    }
}

/// Unpacks bytes that repeat others before them, as the program does at `$0085A2`.
pub fn bytes(rom: &Rom, address: u32) -> Result<Vec<u8>, DataError> {
    let mut source = Source { rom, address };
    let mut out: Vec<u8> = Vec::new();
    // Orders of one bit, in words with the low byte first and from the low bit. The next word is read as soon as
    // the last bit of one is taken, which is before the bytes that follow that bit.
    let mut orders = source.word()?.swap_bytes();
    let mut left = 16;
    let mut order = |source: &mut Source| -> Result<bool, DataError> {
        let bit = orders & 1 != 0;
        orders >>= 1;
        left -= 1;
        if left == 0 {
            orders = source.word()?.swap_bytes();
            left = 16;
        }
        Ok(bit)
    };
    loop {
        if order(&mut source)? {
            out.push(source.byte()?);
            continue;
        }
        let (back, count) = if order(&mut source)? {
            let (low, high) = (source.byte()?, source.byte()?);
            let back = 0x2000 - (usize::from(high & 0xF8) << 5 | usize::from(low));
            let count = match high & 7 {
                0 => match source.byte()? {
                    0 => return Ok(out),
                    1 => continue,
                    long => usize::from(long) + 1,
                },
                short => usize::from(short) + 2,
            };
            (back, count)
        } else {
            let count = usize::from(order(&mut source)?) << 1 | usize::from(order(&mut source)?);
            (0x100 - usize::from(source.byte()?), count + 2)
        };
        let wrong = DataError { address: source.address };
        let from = out.len().checked_sub(back).ok_or(wrong)?;
        if out.len() + count > LONGEST {
            return Err(wrong);
        }
        for i in from..from + count {
            out.push(out[i]);
        }
    }
}

/// Unpacks pictures of cells: runs of equal pixels with codes of several lengths. The program does it at `$0081A4`, and
/// at `$008510` little by little.
pub fn tiles(rom: &Rom, address: u32) -> Result<Vec<u8>, DataError> {
    /// The codes from here on are not in the table: the run follows them.
    const LOOSE: u8 = 0xFC;
    let mut source = Source { rom, address };
    let wrong = DataError { address };
    let header = source.word()?;
    let (mixed, size) = (header & 0x8000 != 0, usize::from(header & 0x7FFF) * 32);
    // For each value of the next 8 bits: length of the code, how many pixels, and which.
    let mut codes = [(0, 0, 0); 256];
    let mut pixel = 0;
    loop {
        let byte = source.byte()?;
        if byte == 0xFF {
            break;
        }
        if byte & 0x80 != 0 {
            pixel = byte & 15;
            continue;
        }
        let (count, length) = (byte >> 4, byte & 15);
        let code = usize::from(source.byte()?);
        let room = 1 << 8_u32.checked_sub(length.into()).ok_or(wrong)?;
        let places = codes.get_mut(code * room..(code + 1) * room).ok_or(wrong)?;
        places.fill((length, count + 1, pixel));
    }
    let (mut bits, mut left) = (0_u32, 0);
    let mut out = Vec::with_capacity(size);
    let mut half = None;
    while out.len() < size {
        while left < 16 {
            // After the end there is nothing that matters.
            bits = bits << 8 | u32::from(source.byte().unwrap_or(0));
            left += 8;
        }
        let next = (bits >> (left - 8)) as u8;
        let (length, count, pixel) = if next >= LOOSE {
            let run = (bits >> (left - 13)) as u8;
            (13, (run >> 4 & 7) + 1, run & 15)
        } else {
            codes[usize::from(next)]
        };
        if length == 0 {
            return Err(DataError { address: source.address });
        }
        left -= u32::from(length);
        for _ in 0..count {
            match half.take() {
                None => half = Some(pixel),
                Some(first) => out.push(first << 4 | pixel),
            }
        }
    }
    out.truncate(size);
    if mixed {
        // Each line has only what changes from the one above.
        for i in 4..out.len() {
            out[i] ^= out[i - 4];
        }
    }
    Ok(out)
}

/// Unpacks words that are cells of the video chip with their attributes, as the program does at `$0082D6`.
pub fn cells(rom: &Rom, address: u32) -> Result<Vec<u16>, DataError> {
    let mut source = Source { rom, address };
    let width = u32::from(source.byte()?);
    let flags = source.byte()?;
    let mut rising = source.word()?;
    let common = source.word()?;
    if width > 11 {
        return Err(DataError { address });
    }
    let (mut bits, mut held) = (0_u32, 0);
    let mut take = |source: &mut Source, count: u32| -> Result<u16, DataError> {
        while held < count {
            bits = bits << 8 | u32::from(source.byte()?);
            held += 8;
        }
        held -= count;
        Ok((bits >> held & ((1 << count) - 1)) as u16)
    };
    // Only the attributes that the data uses have a bit: priority, palette (two) and mirrors.
    let value = |source: &mut Source,
                 take: &mut dyn FnMut(&mut Source, u32) -> Result<u16, DataError>| {
        let mut value = 0;
        for bit in (0..5).rev() {
            if flags >> bit & 1 != 0 {
                value |= take(source, 1)? << (11 + bit);
            }
        }
        Ok::<_, DataError>(value | take(source, width)?)
    };
    let mut out = Vec::new();
    while out.len() < LONGEST {
        // The orders that begin with 0 have 6 bits, and those that begin with 1 have 7.
        let kind = if take(&mut source, 1)? == 0 {
            take(&mut source, 1)?
        } else {
            2 + take(&mut source, 2)?
        };
        let count = take(&mut source, 4)? + 1;
        match kind {
            0 => {
                for _ in 0..count {
                    out.push(rising);
                    rising = rising.wrapping_add(1);
                }
            }
            1 => out.extend((0..count).map(|_| common)),
            2..=4 => {
                let first = value(&mut source, &mut take)?;
                let step = [0, 1, u16::MAX][usize::from(kind) - 2];
                out.extend((0..count).map(|i| first.wrapping_add(i.wrapping_mul(step))));
            }
            _ if count == 16 => return Ok(out),
            _ => {
                for _ in 0..count {
                    out.push(value(&mut source, &mut take)?);
                }
            }
        }
    }
    Err(DataError { address: source.address })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rom::tests::made_up;
    use alloc::vec;

    #[test]
    fn unpacks_cells_with_codes_of_several_lengths() {
        // One cell. Code 0, of one bit, is a run of 8 pixels 2, and code 10, of two bits, is one pixel 5.
        let table = [0, 1, 0x82, 0x71, 0, 0x85, 0x02, 0b10, 0xFF];
        // Six runs of 8, then eight loose fives, and a run of 8 pixels 7 that is not in the table: 111111 111 0111.
        let bits = [0b0000_0010, 0b1010_1010, 0b1010_1011, 0b1111_1110, 0b1110_0000];
        let cell = tiles(&made_up(&[&table[..], &bits].concat()), 0).unwrap();
        assert_eq!(
            (&cell[..24], &cell[24..28], &cell[28..]),
            (&[0x22; 24][..], &[0x55; 4][..], &[0x77; 4][..])
        );
        // With the other way, each line is mixed with the one above.
        let mixed = [0x80, 1, 0x82, 0x71, 0, 0xFF, 0, 0];
        let cell = tiles(&made_up(&mixed), 0).unwrap();
        assert_eq!(
            (&cell[..4], &cell[4..8], &cell[8..12]),
            (&[0x22; 4][..], &[0; 4][..], &[0x22; 4][..])
        );
        // No code has more than 8 bits.
        assert!(tiles(&made_up(&[0, 1, 0x09, 0, 0xFF]), 0).is_err());
    }

    #[test]
    fn unpacks_bytes() {
        // `7`, `8`, three from two back, three from five back (far), four from one back (long), and the end.
        // Orders, from the low bit: 1, 1, 00 with 01, 01, 01 and 01.
        let data = [0b1010_0011, 0b1010, 7, 8, 0xFE, 0xFB, 0xF9, 0xFF, 0xF8, 3, 0, 0, 0];
        assert_eq!(bytes(&made_up(&data), 0), Ok(Vec::from([7, 8, 7, 8, 7, 7, 8, 7, 7, 7, 7, 7])));
    }

    #[test]
    fn unpacks_bytes_across_words_of_orders() {
        // 16 loose bytes: the second word of orders comes before the last of them.
        let mut data = vec![0xFF, 0xFF];
        data.extend(0..15);
        data.extend([0b10, 0, 15, 0, 0, 0]);
        assert_eq!(bytes(&made_up(&data), 0), Ok((0..16).collect()));
    }

    #[test]
    fn does_not_copy_from_before_the_start() {
        assert!(bytes(&made_up(&[0; 8]), 0).is_err());
    }

    /// Puts numbers of so many bits after the header: width 4, with a bit for the priority.
    fn packed(fields: &[(u32, u32)]) -> Vec<u8> {
        let bits: Vec<_> =
            fields.iter().flat_map(|(n, size)| (0..*size).rev().map(move |i| n >> i & 1)).collect();
        let mut data = vec![4, 0x10, 0, 9, 0, 5];
        data.extend(bits.chunks(8).map(|byte| {
            byte.iter().enumerate().fold(0, |sum, (i, bit)| sum | (*bit as u8) << (7 - i))
        }));
        data.push(0);
        data
    }

    #[test]
    fn unpacks_cells() {
        let data = packed(&[
            (0b00_0001, 6), // two that rise from 9
            (0b01_0000, 6), // the common one
            (0b100_0001, 7),
            (1, 1),
            (3, 4), // the same twice, with priority
            (0b101_0001, 7),
            (0, 1),
            (3, 4), // up
            (0b110_0001, 7),
            (0, 1),
            (3, 4), // down
            (0b111_0001, 7),
            (0, 1),
            (6, 4),
            (1, 1),
            (7, 4), // two loose ones
            (0b111_1111, 7),
        ]);
        let expected = [9, 10, 5, 0x8003, 0x8003, 3, 4, 3, 2, 6, 0x8007];
        assert_eq!(cells(&made_up(&data), 0), Ok(Vec::from(expected)));
    }
}
