//! What the video chip of the Mega Drive draws from its memory, in the mode of the first game: 320 by 224.
//!
//! It draws a whole picture from one state. What the program changes while the picture is being drawn is not here.

use alloc::{vec, vec::Vec};

/// Width of the picture.
pub const WIDTH: usize = 320;
/// Height of the picture.
pub const HEIGHT: usize = 224;
/// Bytes of a cell of 8 by 8 pixels.
pub const CELL_BYTES: usize = 32;

/// A cell of 8 by 8 pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell(pub [u8; CELL_BYTES]);

impl Cell {
    /// A pixel, from 0 to 15. 0 is transparent.
    pub fn pixel(&self, x: usize, y: usize) -> u8 {
        let byte = self.0[4 * y + x / 2];
        if x.is_multiple_of(2) { byte >> 4 } else { byte & 0xF }
    }
}

/// The memory of the chip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Video {
    /// 64 KiB.
    pub memory: Vec<u8>,
    /// Colors.
    pub colors: [u16; 64],
    /// How much each column of the planes goes up.
    pub columns: [u16; 40],
    /// Its registers.
    pub registers: [u8; 24],
}

/// Something of the chip that this does not do, because the first game does not use it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsupported(pub &'static str);

/// A pixel of a layer: its color among the 64, and whether it goes in front.
type Pixel = Option<(u8, bool)>;

impl Video {
    fn word(&self, address: usize) -> u16 {
        let at = address & 0xFFFE;
        u16::from_be_bytes([self.memory[at], self.memory[at + 1]])
    }

    fn cell(&self, number: usize) -> Cell {
        let at = (number & 0x7FF) * CELL_BYTES;
        Cell(core::array::from_fn(|i| self.memory[at + i]))
    }

    /// A pixel of a cell with its attributes.
    fn pixel(&self, attributes: u16, x: usize, y: usize) -> Pixel {
        let x = if attributes & 0x800 != 0 { 7 - x } else { x };
        let y = if attributes & 0x1000 != 0 { 7 - y } else { y };
        let at = usize::from(attributes & 0x7FF) * CELL_BYTES + 4 * y + x / 2;
        let byte = self.memory[at];
        let pen = if x.is_multiple_of(2) { byte >> 4 } else { byte & 0xF };
        let palette = (attributes >> 9 & 0x30) as u8;
        (pen != 0).then_some((palette | pen, attributes & 0x8000 != 0))
    }

    /// Draws the picture: a color for each pixel.
    pub fn draw(&self) -> Result<Vec<u16>, Unsupported> {
        let r = &self.registers;
        for (wrong, what) in [
            (r[0x0C] & 0x81 != 0x81, "a width other than 320"),
            (r[0x01] & 0x08 != 0, "a height other than 224"),
            (r[0x0C] & 0x0E != 0, "shadows or interlaced pictures"),
            (r[0x10] & 0x22 != 0, "planes of that size"),
        ] {
            if wrong {
                return Err(Unsupported(what));
            }
        }
        let back = self.colors[usize::from(r[7] & 0x3F)];
        let mut picture = vec![back; WIDTH * HEIGHT];
        if r[1] & 0x40 == 0 {
            return Ok(picture);
        }
        let sprites = self.sprite_layer();
        for (y, row) in picture.chunks_exact_mut(WIDTH).enumerate() {
            for (x, color) in row.iter_mut().enumerate() {
                let front =
                    if self.in_window(x, y) { self.window(x, y) } else { self.plane(0, x, y) };
                let layers = [sprites[y * WIDTH + x], front, self.plane(1, x, y)];
                let found = layers.iter().flatten();
                let on_top = found.clone().find(|pixel| pixel.1).or_else(|| found.clone().next());
                if let Some((number, _)) = on_top {
                    *color = self.colors[usize::from(*number)];
                }
            }
        }
        Ok(picture)
    }

    /// A pixel of plane A (0) or B (1).
    fn plane(&self, plane: usize, x: usize, y: usize) -> Pixel {
        let r = &self.registers;
        let map =
            if plane == 0 { usize::from(r[2] & 0x38) << 10 } else { usize::from(r[4] & 7) << 13 };
        let [across, down] =
            [r[0x10] & 3, r[0x10] >> 4 & 3].map(|size| 32 * (usize::from(size) + 1));
        let line = match r[0x0B] & 3 {
            0 => 0,
            1 => y & 7,
            2 => y & !7,
            _ => y,
        };
        let left = self.word((usize::from(r[0x0D] & 0x3F) << 10) + 4 * line + 2 * plane);
        let column = if r[0x0B] & 4 != 0 { x / 16 * 2 } else { 0 };
        let x = x.wrapping_sub(usize::from(left)) & (8 * across - 1);
        let y = (y + usize::from(self.columns[column + plane])) & (8 * down - 1);
        self.pixel(self.word(map + 2 * (y / 8 * across + x / 8)), x & 7, y & 7)
    }

    fn in_window(&self, x: usize, y: usize) -> bool {
        let inside = |register: u8, unit: usize, at: usize| {
            let edge = usize::from(register & 0x1F) * unit;
            if register & 0x80 != 0 { at >= edge } else { at < edge }
        };
        inside(self.registers[0x11], 16, x) || inside(self.registers[0x12], 8, y)
    }

    /// The window does not move, and takes the place of plane A.
    fn window(&self, x: usize, y: usize) -> Pixel {
        let map = usize::from(self.registers[3] & 0x3C) << 10;
        self.pixel(self.word(map + 2 * (y / 8 * 64 + x / 8)), x & 7, y & 7)
    }

    /// All the sprites, with the limits of the chip for each line.
    fn sprite_layer(&self) -> Vec<Pixel> {
        const SPRITES: usize = 80;
        const IN_A_LINE: usize = 20;
        let table = usize::from(self.registers[5] & 0x7E) << 9;
        let mut order = Vec::new();
        let mut next = 0;
        while order.len() < SPRITES {
            let at = table + 8 * next;
            order.push([0, 2, 4, 6].map(|offset| self.word(at + offset)));
            next = usize::from(order[order.len() - 1][1] & 0x7F);
            if next == 0 || next >= SPRITES {
                break;
            }
        }
        let mut layer = vec![None; WIDTH * HEIGHT];
        let mut full_before = false;
        for (y, row) in layer.chunks_exact_mut(WIDTH).enumerate() {
            let (mut count, mut room, mut something) = (0, WIDTH, full_before);
            full_before = false;
            for [top, size, attributes, left] in &order {
                let [across, down] =
                    [size >> 10 & 3, size >> 8 & 3].map(|cells| usize::from(cells) + 1);
                let Some(inside) = (y + 128).checked_sub(usize::from(top & 0x1FF)) else {
                    continue;
                };
                if inside >= 8 * down {
                    continue;
                }
                count += 1;
                if count > IN_A_LINE {
                    break;
                }
                let left = usize::from(left & 0x1FF);
                // A sprite there hides the ones that follow, if it is not the first one.
                if left == 0 && something {
                    break;
                }
                something |= left != 0;
                let cell_y =
                    if attributes & 0x1000 != 0 { down - 1 - inside / 8 } else { inside / 8 };
                let mirrored = attributes & 0x800 != 0;
                for step in 0..8 * across {
                    // The cells of a mirrored one go from right to left, and that says which ones have no room.
                    let x = if mirrored { 8 * (across - 1 - step / 8) + step % 8 } else { step };
                    if room == 0 {
                        full_before = true;
                        break;
                    }
                    room -= 1;
                    let Some(place) = (left + x).checked_sub(128).filter(|x| *x < WIDTH) else {
                        continue;
                    };
                    let cell_x = if mirrored { across - 1 - x / 8 } else { x / 8 };
                    let number = attributes.wrapping_add((cell_x * down + cell_y) as u16) & 0x7FF;
                    if row[place].is_none() {
                        row[place] = self.pixel(attributes & 0xF800 | number, x & 7, inside & 7);
                    }
                }
                if room == 0 {
                    break;
                }
            }
        }
        layer
    }

    /// A cell of the memory, to compare it with one of the ROM.
    pub fn cell_at(&self, number: u16) -> Cell {
        self.cell(usize::from(number))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plane A in `$C000`, the window in `$D000`, B in `$E000`, the sprites in `$F000` and the scroll in `$F400`.
    fn video() -> Video {
        let mut registers = [0; 24];
        for (register, value) in [
            (1, 0x40),
            (2, 0x30),
            (3, 0x34),
            (4, 7),
            (5, 0x78),
            (0x0C, 0x81),
            (0x0D, 0x3D),
            (0x10, 1),
        ] {
            registers[register] = value;
        }
        let mut video = Video {
            memory: vec![0; 0x1_0000],
            colors: core::array::from_fn(|i| i as u16),
            columns: [0; 40],
            registers,
        };
        // Cell 1 is of pen 1, cell 2 of pen 2, and cell 3 has only its first pixel.
        video.memory[32..64].fill(0x11);
        video.memory[64..96].fill(0x22);
        video.memory[96] = 0x30;
        video
    }

    fn put(video: &mut Video, address: usize, words: &[u16]) {
        for (i, word) in words.iter().enumerate() {
            video.memory[address + 2 * i..][..2].copy_from_slice(&word.to_be_bytes());
        }
    }

    fn at(video: &Video, x: usize, y: usize) -> u16 {
        video.draw().unwrap()[y * WIDTH + x]
    }

    #[test]
    fn planes_move_and_go_in_order() {
        let mut video = video();
        put(&mut video, 0xE000, &[1]);
        assert_eq!((at(&video, 0, 0), at(&video, 8, 0)), (1, 0));
        put(&mut video, 0xC000, &[2]);
        assert_eq!(at(&video, 0, 0), 2);
        put(&mut video, 0xE000, &[0xA001]);
        assert_eq!(at(&video, 0, 0), 0x11);
        // B goes 16 pixels to the right, and 8 up.
        put(&mut video, 0xF402, &[16]);
        put(&mut video, 0xE000 + 128, &[0xA001]);
        video.columns[1] = 8;
        assert_eq!((at(&video, 0, 0), at(&video, 16, 0), at(&video, 16, 8)), (2, 0x11, 0));
    }

    #[test]
    fn the_window_takes_the_place_of_plane_a() {
        let mut video = video();
        put(&mut video, 0xC000, &[2]);
        put(&mut video, 0xC000 + 128, &[2]);
        video.registers[0x12] = 1;
        assert_eq!((at(&video, 0, 0), at(&video, 0, 8)), (0, 2));
    }

    #[test]
    fn sprites_are_mirrored_and_the_first_one_is_in_front() {
        let mut video = video();
        put(&mut video, 0xF000, &[128, 1, 3, 128]);
        put(&mut video, 0xF008, &[128, 0x0402, 2, 128]);
        put(&mut video, 0xF010, &[136, 0, 0x1803, 128]);
        assert_eq!((at(&video, 0, 0), at(&video, 1, 0)), (3, 2));
        // The second cell of the second one is cell 3.
        assert_eq!((at(&video, 8, 0), at(&video, 9, 0)), (3, 0));
        assert_eq!((at(&video, 0, 8), at(&video, 7, 15)), (0, 3));
    }

    #[test]
    fn a_sprite_at_the_edge_hides_the_rest() {
        let mut video = video();
        put(&mut video, 0xF000, &[128, 1, 1, 0x40]);
        put(&mut video, 0xF008, &[128, 2, 1, 0]);
        put(&mut video, 0xF010, &[128, 0x0100, 1, 128]);
        assert_eq!((at(&video, 0, 0), at(&video, 0, 8)), (0, 2));
    }

    #[test]
    fn a_line_has_room_for_320_pixels() {
        let mut video = video();
        for i in 0..11 {
            // All of them are 32 pixels wide, and the last one does not fit.
            let x = if i < 10 { 128 } else { 200 };
            put(&mut video, 0xF000 + 8 * i, &[128, 0x0C00 | ((i as u16 + 1) % 11), 1, x]);
        }
        assert_eq!((at(&video, 0, 0), at(&video, 72, 0)), (1, 0));
    }

    #[test]
    fn says_what_it_does_not_do() {
        let mut video = video();
        video.registers[0x0C] = 0;
        assert_eq!(video.draw(), Err(Unsupported("a width other than 320")));
    }
}
