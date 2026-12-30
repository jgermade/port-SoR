//! The scene after a round, which counts the points that it gives.
//!
//! The program prepares it at `$0181EA` and does a step at `$01833C`, once in each picture. Here it is a list of the things
//! that it does, one after another.

use crate::{DataError, orders::Orders, orders::noise, rom::Rom, screen::Screen};

/// Pictures that are black while the program prepares the scene. It depends on how long the cells take to be unpacked.
const BLACK: u16 = 19;
/// Pictures that the colors take to come and to go.
const FADE: u16 = 64;
/// Pictures between two of the other things.
const PAUSE: u16 = 33;
/// Points that are given in each picture, and for each unit of time.
const EACH: u32 = 100;
/// The points of a round without calls to the police left, and those for each one that is left.
const CLEAR: u32 = 10_000;
/// The points for each level.
const LEVEL: u32 = 10_000;

/// The kinds of points: for the round, for the time and for the level.
const KINDS: usize = 3;

/// Texts: where they are, and how they are written.
const TITLE: u32 = 0x1_8468;
const TITLE_LENGTH: usize = 13;
const LINES: [u32; KINDS] = [0x1_8564, 0x1_8580, 0x1_859C];
const COLORS: u32 = 0x1_DC0A;
const CELLS: u32 = 0x20;

/// What the scene does in a picture, or in some of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Nothing, for some pictures.
    Wait(u16),
    /// The colors come.
    Come,
    /// The name of the round is written.
    Title,
    /// One of the kinds of points is written, and whether it is the one that is counted.
    Write(usize, bool),
    /// The points are counted.
    Count(usize),
    /// The colors go.
    Go,
}

use Part::{Come, Count as Counting, Go, Title, Wait, Write};

const PARTS: [Part; 26] = [
    Wait(BLACK),
    Come,
    Title,
    Wait(PAUSE),
    Write(0, false),
    Write(1, false),
    Write(2, false),
    Wait(PAUSE),
    // The first one does not wait to be counted.
    Write(0, true),
    Counting(0),
    Wait(PAUSE),
    Write(0, false),
    Write(1, true),
    Wait(PAUSE),
    Counting(1),
    Wait(PAUSE),
    Write(1, false),
    Write(2, true),
    Wait(PAUSE),
    Counting(2),
    Wait(PAUSE),
    Write(2, false),
    Wait(PAUSE),
    Wait(PAUSE),
    Go,
    // The program chooses the next round.
    Wait(1),
];
/// What a player can skip: from the first pause after the texts to the last count.
const SKIPPED: core::ops::Range<usize> = 7..22;

/// How the count goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Count {
    /// The place in the list of parts, and the pictures that this one has had.
    part: usize,
    pictures: u16,
    /// Points that are left of each kind.
    pub left: [u32; KINDS],
}

/// What the count changes outside of the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Given {
    /// Points for the player.
    pub points: u32,
    /// Units of time that have been counted.
    pub time: u8,
    /// The player has skipped the rest, and the time is seen as if it were over.
    pub skipped: bool,
    /// The scene has ended.
    pub ends: bool,
}

impl Count {
    /// Begins it with the calls that are left, the time and the level.
    pub fn new(calls: u8, time: u8, level: u8) -> Self {
        let left =
            [CLEAR * (u32::from(calls) + 1), EACH * u32::from(time), LEVEL * u32::from(level)];
        Self { part: 0, pictures: 0, left }
    }

    /// Whether nothing has happened yet.
    pub fn begins(&self) -> bool {
        (self.part, self.pictures) == (0, 0)
    }

    /// Whether the colors have not begun to come.
    pub fn is_black(&self) -> bool {
        self.part == 0 || (self.part, self.pictures) == (1, 0)
    }

    /// Clears the picture, and loads what the scene has.
    pub fn prepare(rom: &Rom, screen: &mut Screen) -> Result<(), DataError> {
        screen.clear_street(rom, CELLS, COLORS)
    }

    /// What happens in a picture. A player can skip the count.
    pub fn step(
        &mut self,
        rom: &Rom,
        round: u16,
        skips: bool,
        screen: &mut Screen,
        orders: &mut Orders,
    ) -> Result<Given, DataError> {
        let mut given = Given::default();
        if skips && SKIPPED.contains(&self.part) {
            for (kind, line) in LINES.into_iter().enumerate() {
                screen.write_line(rom, line, false)?;
                screen.write_points(kind, 0, false);
            }
            (given.points, given.skipped) = (self.left.iter().sum(), true);
            (self.part, self.pictures) = (SKIPPED.end, 0);
        }
        self.pictures += 1;
        let ends = match PARTS[self.part] {
            Wait(pictures) => self.pictures == pictures,
            Come => {
                screen.brighten(FADE + 1 - self.pictures);
                self.pictures == FADE
            }
            Title => {
                screen.write_title(rom, TITLE, TITLE_LENGTH, round)?;
                true
            }
            Write(kind, counted) => {
                screen.write_line(rom, LINES[kind], counted)?;
                screen.write_points(kind, self.left[kind], counted);
                true
            }
            Counting(kind) if self.left[kind] == 0 => true,
            Counting(kind) => {
                self.left[kind] -= EACH;
                screen.write_points(kind, self.left[kind], true);
                (given.points, given.time) = (EACH, u8::from(kind == 1));
                orders.ask(noise::COUNT);
                false
            }
            Go => {
                screen.darken(FADE + 1 - self.pictures);
                self.pictures == FADE
            }
        };
        if ends {
            (self.part, self.pictures) = (self.part + 1, 0);
        }
        given.ends = self.part == PARTS.len();
        Ok(given)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rom::tests::made_up;

    /// With one call left, 3 units of time and the second level. Says the points, the time, the pictures and the sounds.
    fn play(skips_at: Option<u32>) -> (u32, u8, u32, usize) {
        let rom = made_up(&[0; 0x8_0000]);
        let mut screen = Screen::blank();
        let mut count = Count::new(1, 3, 1);
        assert!(count.begins() && count.is_black());
        let (mut points, mut time, mut sounds) = (0, 0, 0);
        for picture in 1..2000 {
            let mut orders = Orders::default();
            let skips = skips_at.is_some_and(|at| picture >= at);
            let given = count.step(&rom, 1, skips, &mut screen, &mut orders).unwrap();
            assert!(!count.begins());
            assert_eq!(count.is_black(), picture <= u32::from(BLACK));
            assert!(!given.skipped || skips);
            (points, time) = (points + given.points, time + given.time);
            sounds += orders.iter().count();
            if given.ends {
                return (points, time, picture, sounds);
            }
        }
        panic!("it does not end");
    }

    #[test]
    fn gives_the_points_for_the_round_the_time_and_the_level() {
        let (points, time, _, sounds) = play(None);
        assert_eq!((points, time, sounds), (20_000 + 300 + 10_000, 3, 303));
    }

    #[test]
    fn who_skips_it_has_the_same_points() {
        let (all, _, pictures, _) = play(None);
        // It cannot be skipped before the texts are there.
        for at in [1, 200] {
            let (points, _, fewer, _) = play(Some(at));
            assert_eq!(points, all);
            assert!(fewer < pictures);
        }
        assert_eq!(play(Some(1)).3, 0);
    }
}
