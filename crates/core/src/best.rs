//! The table of the best ones, and how a player writes their name in it.
//!
//! The original keeps it at `$FF4A`: ten entries of 12 bytes. It looks at it at `$012730` and adds to it at `$012784`,
//! and the names are written at `$0056E6`.

use crate::{
    DataError, pack,
    player::{Pad, button},
    rom::Rom,
};

/// Where the first table is, packed.
const FIRST: u32 = 0x1_2842;
/// How many there are.
pub const ENTRIES: usize = 10;
const WORDS: usize = 6;
/// The points of an entry. The other bits of the long are the marks.
const POINTS: u32 = 0x3FFF_FFFF;
/// The letters of a name.
pub const LETTERS: usize = 3;
/// What can be chosen for each letter: those from A to Z, and the end of the name.
const CHOICES: u8 = 27;
const END: u8 = CHOICES - 1;
/// Steps that a letter is seen, and not seen.
const BLINK: u8 = 12;

/// A number with a decimal digit in each half byte, as the original counts the points.
pub fn in_decimal(number: u32) -> u32 {
    (0..8).fold(0, |all, i| all | ((number / 10_u32.pow(i) % 10) << (4 * i)))
}

/// Someone in the table.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Entry {
    /// The points, as [`in_decimal`] gives them.
    pub score: u32,
    /// Who has just written it: a bit for each player.
    pub marks: u8,
    /// The round, from 1 on.
    pub round: u16,
    /// 0 is nothing, A is 1, and 27 is the end.
    pub name: [u8; LETTERS],
    /// From 0, the easiest one, to 3.
    pub level: u16,
}

/// The table, from the best one on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Best(pub [Entry; ENTRIES]);

impl Entry {
    /// From the 12 bytes of the original.
    pub fn read(bytes: &[u8; 2 * WORDS]) -> Self {
        let word = |at: usize| u16::from_be_bytes([bytes[at], bytes[at + 1]]);
        Self {
            score: (u32::from(word(0)) << 16 | u32::from(word(2))) & POINTS,
            marks: (bytes[0] >> 7) | (bytes[0] >> 5 & 2),
            round: word(4),
            name: [bytes[7], bytes[8], bytes[9]],
            level: word(10),
        }
    }
}

impl Best {
    /// The table that the game begins with.
    pub fn first(rom: &Rom) -> Result<Self, DataError> {
        let words = pack::cells(rom, FIRST)?;
        let mut best = Self::default();
        for (entry, words) in best.0.iter_mut().zip(words.chunks_exact(WORDS)) {
            let mut bytes = [0; 2 * WORDS];
            for (to, word) in bytes.chunks_exact_mut(2).zip(words) {
                to.copy_from_slice(&word.to_be_bytes());
            }
            *entry = Entry::read(&bytes);
        }
        Ok(best)
    }

    /// Whether a player who has lost the last life goes in the table. What they wrote before is
    /// not marked any more.
    pub fn admits(&mut self, seat: usize, score: u32) -> bool {
        self.forget_marks(seat);
        let last = self.0[ENTRIES - 1];
        // With the same points the original compares half of them, and not the level and the round as it seems to want.
        let half = score as u16;
        (score, half) > (last.score, last.level)
            || (score, half) == (last.score, last.level) && half > last.round
    }

    fn forget_marks(&mut self, seat: usize) {
        self.0.iter_mut().for_each(|entry| entry.marks &= !(1 << seat));
    }

    /// Puts someone in the place of the last one, and then in order.
    pub fn add(&mut self, seat: usize, entry: Entry) {
        self.forget_marks(seat);
        self.0[ENTRIES - 1] = Entry { marks: 1 << seat, ..entry };
        let key = |entry: &Entry| (entry.score, entry.level, entry.round);
        for i in 0..ENTRIES {
            for j in i + 1..ENTRIES {
                if key(&self.0[i]) < key(&self.0[j]) {
                    self.0.swap(i, j);
                }
            }
        }
    }
}

/// A name that is being written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Writing {
    /// The letter that is being chosen, of the three.
    pub at: u8,
    /// What is chosen now: 0 is A, and 26 is the end.
    pub letter: u8,
    /// Those that were chosen, to go back to them.
    pub letters: [u8; LETTERS],
    /// The name, as in the table.
    pub name: [u8; LETTERS],
    /// Steps until the letter changes, and whether it is seen.
    pub blink: (u8, bool),
}

impl Default for Writing {
    fn default() -> Self {
        Self { at: 0, letter: 0, letters: [0; LETTERS], name: [0; LETTERS], blink: (BLINK, false) }
    }
}

impl Writing {
    /// A step. Says whether the name ends. `draw` is told the letters that change, with nothing for one that is not
    /// seen.
    pub fn step(&mut self, pad: Pad, mut draw: impl FnMut(u8, Option<u8>)) -> bool {
        if pad.pressed & button::START != 0 {
            return true;
        }
        if pad.pressed & button::B != 0 && self.at > 0 {
            draw(self.at, Some(self.letter));
            self.letters[usize::from(self.at)] = self.letter;
            self.at -= 1;
            self.letter = self.letters[usize::from(self.at)];
        }
        if pad.pressed & (button::A | button::C) != 0 {
            draw(self.at, Some(self.letter));
            let at = usize::from(self.at);
            (self.letters[at], self.name[at]) = (self.letter, self.letter + 1);
            if self.letter == END || at + 1 == LETTERS {
                return true;
            }
            self.at += 1;
            self.letter = self.letters[at + 1];
        }
        const SIDES: u8 = button::LEFT | button::RIGHT;
        let mut way = pad.pressed & SIDES;
        if way == 0 && self.blink == (1, true) {
            way = pad.held & SIDES;
        }
        if way != 0 {
            let step = if way & button::LEFT != 0 { CHOICES - 1 } else { 1 };
            self.letter = (self.letter + step) % CHOICES;
        }
        self.blink.0 -= 1;
        if self.blink.0 == 0 {
            self.blink = (BLINK, !self.blink.1);
        }
        draw(self.at, self.blink.1.then_some(self.letter));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Best {
        let mut best = Best::default();
        for (i, entry) in best.0.iter_mut().enumerate() {
            *entry =
                Entry { score: 0x1000 - 0x100 * i as u32, round: 1, level: 1, ..Entry::default() };
        }
        best
    }

    #[test]
    fn who_has_more_points_than_the_last_one_goes_in_the_table() {
        let mut best = table();
        let last = best.0[ENTRIES - 1].score;
        assert_eq!(last, 0x700);
        assert!(best.admits(0, last + 1));
        assert!(!best.admits(0, last - 1));
        // Half of the points is compared with the level.
        assert!(best.admits(0, last));
        best.0[ENTRIES - 1].level = 0x700;
        assert!(best.admits(0, last));
        best.0[ENTRIES - 1].round = 0x700;
        assert!(!best.admits(0, last));
        best.0[ENTRIES - 1].level = 0x701;
        assert!(!best.admits(0, last));
    }

    #[test]
    fn a_new_one_goes_to_its_place_with_a_mark() {
        let mut best = table();
        let new = Entry { score: 0xC80, name: [1, 2, 3], round: 2, level: 0, marks: 0 };
        best.add(1, new);
        assert_eq!(best.0[4], Entry { marks: 2, ..new });
        assert_eq!((best.0[3].score, best.0[5].score, best.0[9].score), (0xD00, 0xC00, 0x800));
        best.add(0, Entry { score: 0xC80, level: 1, ..new });
        assert_eq!((best.0[4].marks, best.0[5].marks), (1, 2));
        best.add(1, Entry { score: 0x2000, ..new });
        assert_eq!((best.0[0].marks, best.0[5].marks, best.0[6].marks), (2, 1, 0));
        best.admits(0, 0);
        assert!(best.0.iter().all(|entry| entry.marks & 1 == 0));
    }

    #[test]
    fn a_number_is_written_in_decimal() {
        assert_eq!(in_decimal(123_450), 0x12_3450);
        assert_eq!(in_decimal(0), 0);
    }

    #[test]
    fn an_entry_is_read() {
        let bytes = [0x80, 0x12, 0x34, 0x50, 0, 3, 0, 1, 2, 27, 0, 2];
        let entry = Entry { score: 0x12_3450, marks: 1, round: 3, name: [1, 2, 27], level: 2 };
        assert_eq!(Entry::read(&bytes), entry);
        assert_eq!(Entry::read(&[0x40; 12]).marks, 2);
    }

    fn press(pressed: u8) -> Pad {
        Pad { held: pressed, pressed }
    }

    #[test]
    fn a_name_is_written() {
        let mut writing = Writing::default();
        let mut drawn = alloc::vec::Vec::new();
        assert!(!writing.step(press(button::RIGHT), |at, letter| drawn.push((at, letter))));
        assert_eq!(drawn, [(0, None)]);
        drawn.clear();
        assert!(!writing.step(press(button::A), |at, letter| drawn.push((at, letter))));
        assert_eq!(drawn, [(0, Some(1)), (1, None)]);
        assert_eq!((writing.at, writing.letter, writing.name), (1, 0, [2, 0, 0]));
        // Before A there is the end.
        assert!(!writing.step(press(button::LEFT), |_, _| {}));
        assert_eq!(writing.letter, END);
        // Back to the first one, and what was chosen for the second one is still there.
        assert!(!writing.step(press(button::B), |_, _| {}));
        assert_eq!((writing.at, writing.letter), (0, 1));
        assert!(!writing.step(press(button::C), |_, _| {}));
        assert_eq!((writing.at, writing.letter), (1, END));
        assert!(writing.step(press(button::A), |_, _| {}));
        assert_eq!(writing.name, [2, 27, 0]);
        assert!(Writing::default().step(press(button::START), |_, _| {}));
    }

    #[test]
    fn the_third_letter_is_the_last_one() {
        let mut writing = Writing::default();
        let ends: [bool; 3] = core::array::from_fn(|_| writing.step(press(button::C), |_, _| {}));
        assert_eq!((ends, writing.name), ([false, false, true], [1; 3]));
    }

    #[test]
    fn a_direction_that_is_held_goes_on_when_the_letter_goes_away() {
        let held = Pad { held: button::RIGHT, pressed: 0 };
        let mut writing = Writing::default();
        let mut steps = 0;
        while writing.letter == 0 {
            writing.step(held, |_, _| {});
            steps += 1;
        }
        assert_eq!((steps, writing.blink), (2 * BLINK, (BLINK, false)));
    }
}
