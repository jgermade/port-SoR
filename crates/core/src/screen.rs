//! What the program gives to the video chip while a round is played: cells, colors, planes, sprites and the bar at the
//! top. See [`crate::video`] for the chip.

use crate::{
    DataError,
    camera::{Camera, SHIP, STRIPS},
    cast::{self, PLAYERS},
    enemy::{self, Enemy},
    pack,
    palette::{self, COLORS},
    player::{Fighter, whole},
    police,
    rom::Rom,
    round::{BLOCK, Plane, Round},
    sprite::Animation,
    stage::{self, Stage, Unpacked},
    video::{HEIGHT, Unsupported, Video, WIDTH},
    world::{IN_ROW, ROWS, Shown, World},
};
use alloc::{
    collections::btree_map::{BTreeMap, Entry},
    vec,
    vec::Vec,
};
use core::ops::Range;

/// Lists of cells to unpack in the video memory: an order for the chip, and an address.
const PACKED: u32 = 0xA662;
/// Those that a round loads, from 1 on. The one of the round itself comes after them.
const ALWAYS: [u32; 8] = [0x34, 0x21, 0x04, 0x03, 0x38, 0x36, 5, 0];
/// The first round does not have it.
const OTHER_ROUNDS: u32 = 0x39;
const OF_ROUND: u32 = 0xC;
/// Lists of cells that are unpacked as they are needed: see [`crate::stage::Loader`].
const LATER: u32 = 0x8672;
/// The bar at the top, and what is added to its cells.
const BAR: u32 = 0x6_F51C;
const BAR_CELL: u16 = 0x6BF;
/// Its cells go after its place and its size.
const BAR_HEAD: u32 = 8;
/// Cells that the program makes, with three lines of one color and then five of another one.
const SOLID: [(usize, [u8; 4]); 4] =
    [(0xDF40, [0x33; 4]), (0xDF60, [0xEE; 4]), (0xD7C0, [0xFF; 4]), (0xFE40, [0x11; 4])];
/// The lines of a cell of lost energy.
const EMPTY: [u8; 4] = [0x11; 4];
const BAR_COLORS: u32 = 0x6_F2F0;
/// Those of the bar in a black picture.
const BLACK_COLORS: u32 = 0x1_15AC;
const PLAYER_COLORS: u32 = 0x1_15AC;
/// Digits: small ones, and tall ones that have two cells.
const DIGITS: u16 = 0x7DB;
const TALL_DIGITS: u16 = 0x6C0;
/// The cell of the energy that is neither full nor empty, and its lines.
const PART: u16 = 0x6DA;
/// Where the bar has the calls of each player, in bytes from its first cell.
const CALLS_AT: [usize; 2] = [0x22, 0x32];
const PARTS: u32 = 0x4F2C;
/// The bar of the one of the end of a round: its name; the cells of a full piece, of the one that is neither full nor
/// empty and of an empty one; those of all the pieces when it has more than that; the lines of the second one; and
/// the frame. The energy fits in it four times.
const BOSS_NAME: u32 = 0x1_197E;
const BOSS_CELLS: [u16; 2] = [0x86BE, 0x87F2];
/// The cell that is partly full of each one, and where they are in their line.
const BOSS_BARS: [(u16, usize); 2] = [(0x86FC, 1), (0x86FD, 27)];
const BOSS_FULL: [(u16, u16); 2] = [(0x61, 0x86FB), (0x51, 0x86FA)];
const BOSS_PARTS: u32 = 0x1_1930;
const BOSS_FRAME: [u16; 3] = [0x86D6, 0x86D7, 0x8ED6];
/// The register with the lines that the bar has.
const BAR_LINES: usize = 0x12;
/// Those of how lines move, and of how big the planes are. In the lift, which goes up a lot, they are others.
const LINES: usize = 0x0B;
const SIZES: usize = 0x10;
/// Colors of the enemies, by number.
const ENEMY_COLORS: u32 = 0x1_FACC;
/// Colors that change with time, by round.
const CYCLES: u32 = 0x1_C400;
/// The two sprites that hide the others behind the bar.
const COVER: u32 = 0xAF36;
/// How the chip is set.
const REGISTERS: [u8; 24] = [
    0x04, 0x74, 0x30, 0x34, 0x07, 0x78, 0, 0, 0, 0, 0, 0x03, 0x81, 0x3D, 0, 0x02, 0x11, 0, 0x04, 0,
    0, 0, 0, 0,
];
/// The colors of the bar and the players are there from before.
const BAR_LINE: usize = 16;
/// No kind of enemy has these colors.
const NO_COLORS: u8 = 0xFF;
/// The call to the second player: how long it stays, its letters, and the cells of the letters and of nothing.
const CALL_STEPS: u8 = 8;
const SECOND: [u16; 15] =
    [0x10, 0x12, 5, 0x13, 0x13, 0, 0x1D, 0x15, 0x10, 0, 0x13, 0x14, 1, 0x12, 0x14];
const LETTERS: u16 = 0x7C0;
/// Two words, and how many letters they have.
const GAME: (u32, usize) = (0x1_1758, 4);
const OVER: (u32, usize) = (0x1_1760, 4);
/// The letter that ends a name.
const END_OF_NAME: u16 = 0x28;
const NOTHING: u16 = 0x6D7;
/// Sprites that say which round it is, and that the time is over.
const ROUND_LETTERS: (u32, usize) = (0x1_079A, 11);
const TIME_LETTERS: (u32, usize) = (0x1_0A6E, 8);
const END_LETTERS: (u32, usize) = (0x1_0BB8, 8);
const PLANES: [usize; 2] = [0xC000, 0xE000];
const WINDOW: usize = 0xD000;
const SPRITES: usize = 0xF000;
const SCROLL: usize = 0xF400;
/// Sprites that the program puts at most, without the two that hide.
const MOST: usize = 0x4F - 2;

/// The waves of the third round: the packed cells of all their pictures, which one each moment has, and its colors.
const WAVES: u32 = 0x6_5976;
const WAVE_PICTURES: u32 = 0x1_1398;
const WAVE_COLORS: u32 = 0x1_139E;
/// The size of a picture in cells, and its first row in the far plane.
const WAVE_SIZE: [usize; 2] = [32, 6];
const WAVE_ROW: usize = 23;
/// The colors of the rain, one after the other.
const RAIN_COLORS: u32 = 0x70BA;

type Colors = [u16; COLORS];

/// Colors that change with time.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Cycle {
    left: u16,
    steps: u16,
    now: usize,
    /// Places and colors for each moment.
    all: Vec<Vec<(usize, u16)>>,
}

/// An object that will be drawn.
#[derive(Debug, Clone, Copy)]
struct Drawn {
    depth: i16,
    /// It goes behind another one at the same depth.
    behind: bool,
    /// From the start of the list, where the players are the first ones.
    index: usize,
}

/// What the program remembers of the video chip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// The chip.
    pub video: Video,
    /// The colors that there will be when the picture has come from black.
    goal: Colors,
    planes: [Plane; 2],
    round: u16,
    cycles: Vec<Cycle>,
    /// The colors of the enemies that are there.
    enemies: [u8; 3],
    /// Those that there were before the police.
    kept: Colors,
    /// The cells of the waves, and where those that are seen begin.
    waves: (Vec<u16>, Option<usize>),
    /// The moment of the water below the bridge.
    ripple: usize,
    /// The cells of the lamps of the presses that have been written, by where they are in the near plane.
    lamps: BTreeMap<(usize, usize), u16>,
    /// The list and the piece that are being unpacked, and its cells.
    unpacking: Option<((u8, u8), Vec<u8>)>,
    /// Steps until the call to the second player changes, and whether it is seen.
    calling: (u8, bool),
    /// Whether each player has their name in the bar.
    named: [bool; 2],
    /// Steps until the words for a player who has no lives left come or go, and whether they are seen.
    over: [(u8, bool); 2],
    /// Animations by table and place, as they are needed.
    animations: BTreeMap<(u32, u8), Option<Animation>>,
    covers: [[u16; 4]; 2],
    /// Which round it is, and that the time is over.
    pub(crate) letters: [Vec<[u16; 4]>; 3],
}

fn word_at(rom: &Rom, address: u32) -> Result<u16, DataError> {
    rom.u16(address).ok_or(DataError { address })
}

/// The place where an order for the chip has it write.
fn place_of(order: u32) -> usize {
    (order >> 16 & 0x3FFF | (order & 3) << 14) as usize
}

/// The colors of the texts of the points: those of the one that is counted are others.
fn palette_of(counted: bool) -> u16 {
    if counted { 0x4000 } else { 0x2000 }
}

fn long_at(rom: &Rom, address: u32) -> Result<u32, DataError> {
    rom.u32(address).ok_or(DataError { address })
}

/// The columns of the near plane that the program has in the chip for a place of the picture.
fn columns(x: i16) -> Range<usize> {
    /// Those that are to the left of the picture, by pairs.
    const BEFORE: usize = 11;
    let first = 2 * (x.max(0) as usize / 16).saturating_sub(BEFORE);
    first..first + 64
}

impl Screen {
    /// What a round has at its start, still in black.
    pub fn new(rom: &Rom, number: u16, round: Round, stage: &Stage) -> Result<Self, DataError> {
        let mut goal = [0; COLORS];
        round.colors(rom, &mut goal)?;
        for list in [BAR_COLORS, PLAYER_COLORS] {
            palette::load(rom, list, &mut goal)?;
        }
        let video = Video {
            memory: vec![0; 0x1_0000],
            colors: core::array::from_fn(|i| if i < BAR_LINE { goal[i] } else { 0 }),
            columns: [0; 40],
            registers: core::array::from_fn(|i| match i {
                LINES if number == stage::LIFT => 0,
                SIZES if number == stage::LIFT => 1,
                _ => REGISTERS[i],
            }),
        };
        let cover = |at| {
            Ok([
                word_at(rom, at)?,
                word_at(rom, at + 2)?,
                word_at(rom, at + 4)?,
                word_at(rom, at + 6)?,
            ])
        };
        let letters = |(at, count): (u32, usize)| {
            (at..).step_by(8).take(count).map(cover).collect::<Result<Vec<_>, _>>()
        };
        // They have already gone a step to each side, or up, and stay out of the picture. They still hide others.
        let mut round_letters = letters(ROUND_LETTERS)?;
        for [top, _, _, left] in &mut round_letters {
            match *left {
                ..0x100 => *left -= 4,
                0x100..0x140 => *top -= 4,
                _ => *left += 4,
            }
        }
        let mut screen = Self {
            video,
            goal,
            planes: round.planes,
            round: number,
            cycles: cycles(rom, number)?,
            enemies: [NO_COLORS, NO_COLORS, 0],
            kept: [0; COLORS],
            waves: (Vec::new(), None),
            ripple: 0,
            lamps: BTreeMap::new(),
            unpacking: None,
            calling: (CALL_STEPS, false),
            named: [false; 2],
            over: [(CALL_STEPS, false); 2],
            animations: BTreeMap::new(),
            covers: [cover(COVER)?, cover(COVER + 8)?],
            letters: [round_letters, letters(TIME_LETTERS)?, letters(END_LETTERS)?],
        };
        for (place, data) in &round.cells {
            screen.put(*place, data);
        }
        let other = if number == 0 { 0 } else { OTHER_ROUNDS };
        for list in ALWAYS.into_iter().chain([other, OF_ROUND + u32::from(number)]) {
            if list != 0 {
                screen.put_list(rom, list)?;
            }
        }
        screen.put_font(rom)?;
        screen.put_bar(rom)?;
        for (place, line) in SOLID {
            for i in 0..8 {
                screen.put(place + 4 * i, if i < 3 { &[0x22; 4] } else { &line });
            }
        }
        screen.enemy_colors(rom, stage, true)?;
        Ok(screen)
    }

    /// Puts one of the lists of cells that are always unpacked at once.
    fn put_list(&mut self, rom: &Rom, list: u32) -> Result<(), DataError> {
        let entry = PACKED + 8 * (list - 1);
        self.put(place_of(long_at(rom, entry)?), &pack::tiles(rom, long_at(rom, entry + 4)?)?);
        Ok(())
    }

    /// Without any round.
    #[cfg(test)]
    pub(crate) fn blank() -> Self {
        let video = Video {
            memory: vec![0; 0x1_0000],
            colors: [0; COLORS],
            columns: [0; 40],
            registers: REGISTERS,
        };
        Self {
            video,
            goal: [0; COLORS],
            planes: [Plane::default(), Plane::default()],
            round: 0,
            cycles: Vec::new(),
            enemies: [NO_COLORS; 3],
            kept: [0; COLORS],
            waves: (Vec::new(), None),
            ripple: 0,
            lamps: BTreeMap::new(),
            unpacking: None,
            calling: (0, false),
            named: [false; 2],
            over: [(CALL_STEPS, false); 2],
            animations: BTreeMap::new(),
            covers: [[0; 4]; 2],
            letters: [Vec::new(), Vec::new(), Vec::new()],
        }
    }

    /// The picture without the street and all that is in it, but with the bar, and with other cells and colors.
    pub(crate) fn clear_street(
        &mut self,
        rom: &Rom,
        cells: u32,
        colors: u32,
    ) -> Result<(), DataError> {
        const PLANE: usize = 0x1000;
        for plane in PLANES {
            self.video.memory[plane..plane + PLANE].fill(0);
        }
        self.video.memory[SPRITES..SPRITES + 8 * (MOST + 2)].fill(0);
        self.video.memory[SCROLL..SCROLL + 4 * HEIGHT].fill(0);
        self.video.columns = [0; 40];
        for i in [BAR_LINES, LINES, SIZES] {
            self.video.registers[i] = REGISTERS[i];
        }
        self.put_list(rom, cells)?;
        self.put_bar(rom)?;
        (self.goal, self.video.colors) = ([0; COLORS], [0; COLORS]);
        for list in [BLACK_COLORS, colors] {
            palette::load(rom, list, &mut self.goal)?;
        }
        Ok(())
    }

    /// Writes the name of a round, in big letters.
    pub(crate) fn write_title(
        &mut self,
        rom: &Rom,
        text: u32,
        length: usize,
        round: u16,
    ) -> Result<(), DataError> {
        const CELLS: u32 = 0x6_EE4E;
        const FIRST: u16 = 0x2100;
        const NUMBER: u16 = 0x26C2;
        const PLACE: usize = 0xC38E;
        const NUMBER_AT: usize = 13;
        for i in 0..length {
            let address = text + i as u32;
            let [letter] = rom.array(address).ok_or(DataError { address })?;
            if letter == 0 {
                continue;
            }
            let address = CELLS + 4 * u32::from(letter);
            // Up and down, from left to right.
            let cells: [u8; 4] = rom.array(address).ok_or(DataError { address })?;
            for (cell, at) in cells.into_iter().zip([0, 128, 2, 130]) {
                self.put_word(PLACE + 4 * i + at, FIRST | u16::from(cell));
            }
        }
        for down in 0..2 {
            let at = PLACE + 2 * NUMBER_AT + 128 * usize::from(down);
            self.put_word(at, NUMBER + 2 * round + down);
        }
        Ok(())
    }

    /// Writes one of the texts of the points: an order with its place, and letters until `$FF`.
    pub(crate) fn write_line(
        &mut self,
        rom: &Rom,
        address: u32,
        counted: bool,
    ) -> Result<(), DataError> {
        let place = place_of(long_at(rom, address)?);
        for i in 0..64 {
            let address = address + 4 + i;
            let [letter] = rom.array(address).ok_or(DataError { address })?;
            if letter == 0xFF {
                break;
            }
            let cell = LETTERS + u16::from(letter);
            self.put_word(place + 2 * i as usize, cell | palette_of(counted));
        }
        Ok(())
    }

    /// Writes the points of one of those texts.
    pub(crate) fn write_points(&mut self, line: usize, mut points: u32, counted: bool) {
        const PLACE: usize = 0xC62A;
        const DIGIT: u16 = LETTERS + 0x1B;
        for i in (0..6).rev() {
            let cell = DIGIT + (points % 10) as u16;
            self.put_word(PLACE + 256 * line + 2 * i, cell | palette_of(counted));
            points /= 10;
        }
    }

    fn put(&mut self, place: usize, data: &[u8]) {
        let end = (place + data.len()).min(self.video.memory.len());
        self.video.memory[place..end].copy_from_slice(&data[..end - place]);
    }

    fn put_word(&mut self, place: usize, word: u16) {
        self.video.memory[place..place + 2].copy_from_slice(&word.to_be_bytes());
    }

    /// The big letters, with one color only. Each one has four cells.
    fn put_font(&mut self, rom: &Rom) -> Result<(), DataError> {
        const FONT: u32 = 0x1_D0DA;
        const LETTERS: u32 = 0x1_0F5C;
        const CELLS: u32 = 0x6_EE52;
        const PLACES: [(usize, usize); 2] = [(0xD240, 11), (0xFE80, 3)];
        let font: Vec<u8> = pack::tiles(rom, FONT)?.into_iter().map(|two| two & 0x11).collect();
        let mut letters = LETTERS..;
        for (start, count) in PLACES {
            for (place, address) in (start..).step_by(4 * 32).zip(letters.by_ref().take(count)) {
                let [letter] = rom.array(address).ok_or(DataError { address })?;
                let address = CELLS + 4 * u32::from(letter);
                let cells: [u8; 4] = rom.array(address).ok_or(DataError { address })?;
                for (i, cell) in cells.into_iter().enumerate() {
                    let at = usize::from(cell) * 32;
                    self.put(place + 32 * i, font.get(at..at + 32).unwrap_or(&[0; 32]));
                }
            }
        }
        Ok(())
    }

    /// The bar without what changes.
    fn put_bar(&mut self, rom: &Rom) -> Result<(), DataError> {
        for (i, cell) in pack::cells(rom, BAR + BAR_HEAD)?.into_iter().enumerate() {
            self.put_word(WINDOW + 128 * (i / 40) + 2 * (i % 40), cell.wrapping_add(BAR_CELL));
        }
        self.named = [false; 2];
        Ok(())
    }

    fn write_name(&mut self, seat: usize) {
        const FIRST: [usize; 2] = [0x02, 0x36];
        const CELLS: [[u16; 4]; 2] = [[0x7DC, 0x7D5, 0x7D0, 0x7E6], [0x7DD, 0x7D5, 0x7D0, 0x7E6]];
        for (i, cell) in CELLS[seat].into_iter().enumerate() {
            self.put_word(WINDOW + 128 + FIRST[seat] + 2 * i, cell);
        }
    }

    /// The name of a player, what goes before the lives and the calls, and the drawing of the calls.
    fn put_name(&mut self, seat: usize) {
        const LIVES: [usize; 2] = [0x66, 0x9A];
        self.write_name(seat);
        let calls = CALLS_AT[seat];
        let calls =
            [(calls - 6, 0x6DC), (calls - 4, 0x6DD), (calls + 74, 0x6DE), (calls + 76, 0x6DF)]
                .into_iter()
                .chain([(calls + 78, 0x7E5)]);
        for (at, cell) in [(LIVES[seat], 0x7E5)].into_iter().chain(calls) {
            self.put_word(WINDOW + 128 * (1 + at / 80) + at % 80, cell);
        }
    }

    /// Clears what the bar has of a player.
    fn clear_name(&mut self, seat: usize) {
        const FIRST: [usize; 2] = [0x02, 0x2A];
        const LENGTH: usize = 18;
        for row in [0, 80] {
            for i in 0..LENGTH {
                let at = FIRST[seat] + row + 2 * i;
                self.put_word(WINDOW + 128 * (1 + at / 80) + at % 80, NOTHING);
            }
        }
    }

    /// Puts some cells that are ready.
    pub fn unpacked(&mut self, rom: &Rom, ready: Unpacked) -> Result<(), DataError> {
        let Unpacked { list, piece, left } = ready;
        let at = LATER + u32::from(word_at(rom, LATER + 2 * u32::from(list))?);
        let entry = at + 2 + 6 * u32::from(piece);
        let cells = match self.unpacking.take() {
            Some((which, cells)) if which == (list, piece) => cells,
            _ => pack::tiles(rom, long_at(rom, entry)?)?,
        };
        let [from, to] = left.map(|left| cells.len().saturating_sub(32 * usize::from(left)));
        self.put(usize::from(word_at(rom, entry + 4)?) + from, &cells[from..to]);
        if to < cells.len() {
            self.unpacking = Some(((list, piece), cells));
        }
        Ok(())
    }

    /// Copies a piece of the cells of the twins. Their cells are those of Blaze.
    pub fn draw_twins(&mut self, rom: &Rom, piece: u8) -> Result<(), DataError> {
        /// Which part of the cells of the players goes in each step, and orders for the video chip: how much, and where.
        const PIECES: u32 = 0x1_8018;
        /// From this piece on they are in the table of the second halves.
        const SECOND: u8 = 36;
        let address = PIECES + 10 * u32::from(piece);
        let [_, part, _, low, _, high, to @ .., _, bank] =
            rom.array::<10>(address).ok_or(DataError { address })?;
        let words = usize::from(high) << 8 | usize::from(low);
        let place = usize::from(bank & 3) << 14 | usize::from(u16::from_be_bytes(to) & 0x3FFF);
        let from = cast::source(rom, usize::from(piece >= SECOND), part)?;
        for (at, to) in (from..).zip(place..).take(2 * words) {
            self.video.memory[to] = rom.u8(at).ok_or(DataError { address: at })?;
        }
        Ok(())
    }

    /// Loads the colors of the enemies that come.
    pub fn enemy_colors(&mut self, rom: &Rom, stage: &Stage, start: bool) -> Result<(), DataError> {
        for (place, number) in stage.colors_in_chip().into_iter().enumerate() {
            if self.enemies[place] != number && place != 1 && stage.big == Some(number) {
                self.enemies[place] = number;
                let list = long_at(rom, stage::BIG + 6 * u32::from(number & 0xF) + 2)?;
                let list = long_at(rom, list + 4 * u32::from(number >> 4))?;
                palette::load(rom, list, &mut self.video.colors)?;
                continue;
            }
            // The last place has none until it is needed.
            if self.enemies[place] == number || place == 2 && number == 0 {
                continue;
            }
            self.enemies[place] = number;
            if number == stage::LAST_COLORS {
                let list = long_at(rom, stage::LAST + 6 * u32::from(self.round))?;
                palette::load(rom, list, &mut self.video.colors)?;
                continue;
            }
            let mut list =
                ENEMY_COLORS + u32::from(word_at(rom, ENEMY_COLORS + 2 * u32::from(number))?);
            if place < 2 {
                list += u32::from(word_at(rom, list + 2 * place as u32)?);
            }
            palette::load(rom, list, &mut self.goal)?;
            if !start {
                palette::load(rom, list, &mut self.video.colors)?;
            }
        }
        Ok(())
    }

    /// The picture comes from black: a color goes up every three steps of four. The number goes down to 1.
    pub fn brighten(&mut self, left: u16) {
        let Some(shift) = [Some(0), Some(4), Some(8), None][usize::from(left & 3)] else { return };
        for (color, goal) in self.video.colors.iter_mut().zip(self.goal) {
            let more = (*color >> shift & 0xF) + 2;
            if more <= goal >> shift & 0xF {
                *color = *color & !(0xF << shift) | more << shift;
            }
        }
    }

    /// The picture goes to black, in the same way.
    pub fn darken(&mut self, left: u16) {
        let Some(shift) = [Some(0), Some(4), Some(8), None][usize::from(left & 3)] else { return };
        for color in &mut self.video.colors {
            if *color >> shift & 0xF >= 2 {
                *color -= 2 << shift;
            }
        }
    }

    /// The police come, and the car will have other colors.
    pub fn keep_colors(&mut self) {
        /// The sand, which the rain changes. The program keeps it as it is after the rain.
        const SAND: (usize, u16) = (45, 0x668);
        self.kept = self.video.colors;
        if self.round == crate::stage::BEACH {
            self.kept[SAND.0] = SAND.1;
        }
    }

    /// Changes the colors in the scene of the police.
    pub fn police_colors(&mut self, rom: &Rom, colors: police::Colors) -> Result<(), DataError> {
        match colors {
            police::Colors::Car => palette::load(rom, police::COLORS, &mut self.video.colors),
            police::Colors::Street => {
                self.video.colors = self.kept;
                Ok(())
            }
        }
    }

    /// The next picture of the waves, with its colors.
    pub(crate) fn roll(&mut self, rom: &Rom, moment: u8) -> Result<(), DataError> {
        let (cells, seen) = &mut self.waves;
        if cells.is_empty() {
            *cells = pack::cells(rom, WAVES)?;
        }
        let address = WAVE_PICTURES + u32::from(moment);
        let picture = rom.u8(address).ok_or(DataError { address })?;
        *seen = Some(usize::from(picture) * WAVE_SIZE[0] * WAVE_SIZE[1]);
        palette::load(rom, WAVE_COLORS + 8 * u32::from(moment), &mut self.video.colors)
    }

    /// Changes the color of the rain.
    pub(crate) fn shade_rain(&mut self, rom: &Rom, shade: u8) -> Result<(), DataError> {
        palette::load(rom, RAIN_COLORS + 2 * u32::from(shade), &mut self.video.colors)
    }

    /// The colors that change with time.
    pub fn cycle(&mut self) {
        for cycle in &mut self.cycles {
            cycle.left -= 1;
            if cycle.left == 0 {
                cycle.left = cycle.steps;
                cycle.now = (cycle.now + 1) % cycle.all.len();
                for (place, color) in &cycle.all[cycle.now] {
                    self.video.colors[*place] = *color;
                }
            }
        }
    }

    /// The call to the second player comes and goes.
    /// Not while the first one is asked whether they go on.
    pub fn call_second(&mut self, asked: bool, joins: bool) -> bool {
        if asked {
            self.clear_name(1);
            return false;
        }
        let (left, seen) = &mut self.calling;
        *left -= 1;
        if *left != 0 {
            return false;
        }
        *left = CALL_STEPS;
        *seen ^= !joins;
        let seen = *seen && !joins;
        for (i, letter) in SECOND.into_iter().enumerate().filter(|(_, letter)| *letter != 0) {
            let cell = if seen { LETTERS + letter } else { NOTHING };
            self.put_word(WINDOW + 128 + 0x30 + 2 * i, cell);
        }
        true
    }

    /// Puts the planes where the camera is. What is far goes at some quarters of its speed.
    pub fn move_planes(&mut self, camera: &Camera) {
        let [x, y] = camera.pixels();
        const NEAR: (usize, i32) = (0, 4);
        let bands = match self.round {
            0 => [&[NEAR][..], &[NEAR]],
            2 => [&[(0, 2), (96, 4)][..], &[(0, 1), (96, 2), (144, 4)]],
            SHIP => [&[NEAR][..], &[]],
            crate::police::BRIDGE => [&[NEAR][..], &[(0, 2)]],
            stage::FACTORY => [&[NEAR][..], &[(0, 3), (64, 1)]],
            _ => [&[NEAR][..], &[(0, 1)]],
        };
        // Where the far plane has the ground too, both of them shake.
        let shakes = if matches!(self.round, stage::BEACH | stage::FACTORY) { y } else { 0 };
        let start = self.planes[1].start[1] as i16 + shakes;
        for (number, (bands, y)) in bands.into_iter().zip([y, start]).enumerate() {
            self.video.columns[number] = y as u16;
            for (i, (from, quarters)) in bands.iter().enumerate() {
                let line = |row: usize| row.saturating_add_signed(-isize::from(shakes));
                let end = bands.get(i + 1).map_or(HEIGHT, |(next, _)| line(*next));
                self.move_band(number, line(*from)..end, (i32::from(x) * quarters / 4) as i16, y);
            }
        }
        if let Some(lift) = &camera.lift {
            let [x, y] = lift.far;
            self.video.columns[1] = y as u16;
            self.move_band(1, 0..HEIGHT, x, y);
        }
        if let Some(ship) = &camera.ship {
            // Nothing of the far plane is seen below, as in the round before.
            const SEA_ENDS: usize = 160;
            let ends = STRIPS.into_iter().skip(1).map(|(line, ..)| line).chain([SEA_ENDS]);
            for ((from, end), far) in
                STRIPS.map(|(line, ..)| line).into_iter().zip(ends).zip(ship.far)
            {
                self.move_band(1, from..end, far, start);
            }
            for line in SEA_ENDS..HEIGHT {
                self.put_word(SCROLL + 4 * line + 2, 0);
            }
        }
        debug_assert_eq!(BLOCK, 2);
        self.draw_lamps(x);
        if self.round == crate::police::BRIDGE {
            self.move_water(-x >> 1);
        }
    }

    /// The lamp of one of the presses of the sixth round, which is part of the street. What the program writes stays
    /// until the picture has gone on, and not all the lamps are where the program thinks.
    pub fn light(&mut self, rom: &Rom, number: u8, lit: bool, x: i16) -> Result<(), DataError> {
        /// Orders for the chip with the place of each of them.
        const LAMPS: u32 = 0x7B28;
        const CELLS: [[u16; 2]; 2] = [[0x6004, 0x6005], [0x9C, 0x9D]];
        let place = place_of(long_at(rom, LAMPS + 4 * u32::from(number))?) - PLANES[0];
        let first = columns(x).start;
        for (i, cell) in CELLS[usize::from(lit)].into_iter().enumerate() {
            let (across, down) = (place / 2 % 64 + i, place / 128);
            let across = first + (across + 64 - first % 64) % 64;
            self.lamps.insert((across, down), cell);
        }
        Ok(())
    }

    /// Those that are still there.
    fn draw_lamps(&mut self, x: i16) {
        let seen = columns(x);
        self.lamps.retain(|(across, _), _| seen.contains(across));
        for ((across, down), cell) in self.lamps.clone() {
            self.put_word(PLANES[0] + 2 * (down * 64 + across % 64), cell);
        }
    }

    /// The far plane of the fourth round has water, whose lines go to one side and the other.
    fn move_water(&mut self, x: i16) {
        const SHORE: usize = 98;
        const LINES: usize = 32;
        /// Those that are further move the half.
        const FAR: usize = 8;
        for line in 0..SHORE {
            self.put_word(SCROLL + 4 * line + 2, x as u16);
        }
        for line in 0..LINES {
            let moment = (self.ripple + line) % LINES;
            // In quarters of a pixel. The last line does not move.
            let ahead = match moment {
                _ if line == LINES - 1 => 0,
                ..16 => 8 + moment,
                _ => 38 - moment,
            } as i16
                / 4;
            let ahead = if line < FAR { -ahead >> 1 } else { -ahead };
            self.put_word(SCROLL + 4 * (SHORE + line) + 2, (x + ahead) as u16);
        }
        self.ripple = (self.ripple + 1) % LINES;
        // Nothing of the far plane is seen below.
        for line in SHORE + LINES..HEIGHT {
            self.put_word(SCROLL + 4 * line + 2, 0);
        }
    }

    /// Puts some lines of a plane where they are seen.
    fn move_band(&mut self, number: usize, lines: Range<usize>, x: i16, y: i16) {
        for line in lines.clone() {
            self.put_word(SCROLL + 4 * line + 2 * number, x.wrapping_neg() as u16);
        }
        let plane = &self.planes[number];
        // The sea has no end: what the chip has at the start is seen again and again.
        let around = (number, self.round) == (1, SHIP);
        let [left, top] =
            [x, y].map(|at| usize::from(if around { at as u16 } else { at.max(0) as u16 }));
        for down in (top + lines.start) / 8..=(top + lines.end - 1) / 8 {
            // One more, because some lines of the far plane may move to it.
            for across in left / 8..=left / 8 + WIDTH / 8 + 1 {
                let from = if around { across % 64 } else { across };
                let mut cell = plane.cell(from, down).unwrap_or(0);
                if let (1, (cells, Some(from))) = (number, &self.waves)
                    && let Some(row) = (down % 32).checked_sub(WAVE_ROW)
                    && row < WAVE_SIZE[1]
                {
                    let place = from + row * WAVE_SIZE[0] + across % WAVE_SIZE[0];
                    cell = cells.get(place).copied().unwrap_or(cell);
                }
                let at = PLANES[number] + 2 * (down % 32 * 64 + across % 64);
                self.video.memory[at..at + 2].copy_from_slice(&cell.to_be_bytes());
            }
        }
    }

    /// Writes the points, the energy, the lives, the calls and the time.
    pub fn write_bar(&mut self, rom: &Rom, players: [&Fighter; 2], scores: [u32; 2], time: u8) {
        // The original counts bytes from the first cell of the second row.
        let place = |at: usize| WINDOW + 128 * (1 + at / 80) + at % 80;
        // The bar does not know yet that a player has gone in this step.
        let players_seen = players.into_iter().enumerate();
        for (seat, player) in players_seen.filter(|(_, player)| player.here || !player.counted) {
            if player.here != self.named[seat] {
                self.named[seat] = player.here;
                if player.here {
                    self.put_name(seat);
                } else {
                    self.clear_name(seat);
                }
            }
        }
        // From the things of one player to those of the other one.
        const OTHER: usize = 0x34;
        let here = |seat: usize| players[seat].here;
        for (seat, score) in scores.into_iter().enumerate().filter(|(seat, _)| here(*seat)) {
            self.write_score(seat, score);
        }
        let mut tall = |at: usize, digit: u8| {
            let cell = TALL_DIGITS + 2 * u16::from(digit);
            self.put_word(place(at), cell);
            self.put_word(place(at + 80), cell + 1);
        };
        let digit = |count: u8| if count < 0x10 { count } else { 9 };
        // They are not the same way round.
        const LIVES_AT: [usize; 2] = [0x18, 0x4C];
        for (seat, player) in players.into_iter().enumerate().filter(|(_, player)| player.here) {
            tall(LIVES_AT[seat], digit(player.lives));
            tall(CALLS_AT[seat], digit(player.calls));
        }
        tall(0x26, time >> 4);
        tall(0x28, time & 0xF);
        for (seat, player) in players.into_iter().enumerate().filter(|(_, player)| player.here) {
            self.write_energy(rom, seat, player.energy, 0x52 + OTHER * seat);
        }
    }

    fn write_score(&mut self, seat: usize, mut score: u32) {
        const FIRST: [usize; 2] = [0x0A, 0x3E];
        for i in (0..6).rev() {
            self.put_word(WINDOW + 128 + FIRST[seat] + 2 * i, DIGITS + (score % 10) as u16);
            score /= 10;
        }
    }

    /// The name and the points of those who have no lives left, and some words that come and go under them.
    pub fn call_gone(
        &mut self,
        rom: &Rom,
        players: [&Fighter; 2],
        scores: [u32; 2],
    ) -> Result<(), DataError> {
        /// Between them there is a cell with nothing.
        const WORDS: [(u32, usize); 2] = [(GAME.0, 0), (OVER.0, 5)];
        const WORDS_AT: [usize; 2] = [0x02, 0x36];
        for (seat, _) in
            players.into_iter().enumerate().filter(|(_, player)| player.gone && !player.counted)
        {
            self.write_name(seat);
            self.write_score(seat, scores[seat]);
            let (left, seen) = &mut self.over[seat];
            *left -= 1;
            if *left != 0 {
                continue;
            }
            (*left, *seen) = (CALL_STEPS, !*seen);
            let seen = *seen;
            for (address, first) in WORDS {
                let letters = rom.array::<4>(address).ok_or(DataError { address })?;
                for (i, letter) in (first..).zip(letters) {
                    let cell = if seen { LETTERS + u16::from(letter) } else { NOTHING };
                    self.put_word(WINDOW + 128 * 2 + WORDS_AT[seat] + 2 * i, cell);
                }
            }
        }
        Ok(())
    }

    /// Takes everything of a player out of the bar.
    pub fn forget(&mut self, seat: usize) {
        self.named[seat] = false;
        self.clear_name(seat);
    }

    /// Some letters of the ROM in the bar, counting bytes from the first cell of the second row.
    fn write_word(&mut self, rom: &Rom, at: usize, word: (u32, usize)) -> Result<(), DataError> {
        for (i, address) in (word.0..).take(word.1).enumerate() {
            let [letter] = rom.array::<1>(address).ok_or(DataError { address })?;
            let at = at + 2 * i;
            self.put_word(WINDOW + 128 * (1 + at / 80) + at % 80, LETTERS + u16::from(letter));
        }
        Ok(())
    }

    /// The words that say that a player does not go on.
    pub fn say_over(&mut self, rom: &Rom, seat: usize) -> Result<(), DataError> {
        const FIRST: [usize; 2] = [0x52, 0x86];
        self.write_word(rom, FIRST[seat], GAME)?;
        self.write_word(rom, FIRST[seat] + 10, OVER)
    }

    /// Asks a player for their name, next to their points.
    pub fn ask_name(&mut self, rom: &Rom, seat: usize, score: u32) -> Result<(), DataError> {
        const WHO: [(u32, usize); 2] = [(0x57C6, 4), (0x57CE, 4)];
        const NAME: [u16; 4] = [14, 1, 13, 5];
        const FIRST: usize = 0x02;
        const OTHER: usize = 0x34;
        let first = FIRST + OTHER * seat;
        self.write_word(rom, first, WHO[seat])?;
        for i in 0..6 {
            let digit = (score >> (20 - 4 * i) & 0xF) as u16;
            self.put_word(WINDOW + 128 + first + 8 + 2 * i, DIGITS + digit);
        }
        for (i, letter) in NAME.into_iter().enumerate() {
            self.put_word(WINDOW + 128 * 2 + first + 2 * i, LETTERS + letter);
        }
        self.put_word(WINDOW + 128 * 2 + first + 0x10, LETTERS + END_OF_NAME);
        self.write_letter(seat, 0, Some(0));
        Ok(())
    }

    /// A letter of the name of a player: 0 is A, and 26 is the end. Without it, nothing.
    pub fn write_letter(&mut self, seat: usize, at: u8, letter: Option<u8>) {
        const FIRST: [usize; 2] = [0x0C, 0x40];
        const Z: u8 = 25;
        let cell = letter.map_or(NOTHING, |letter| {
            LETTERS + if letter > Z { END_OF_NAME } else { u16::from(letter) + 1 }
        });
        self.put_word(WINDOW + 128 * 2 + FIRST[seat] + 2 * usize::from(at), cell);
    }

    /// Asks a player without lives whether they go on, so many times yet. The other answer is a new game if there has
    /// only been one player.
    pub fn ask(&mut self, rom: &Rom, seat: usize, times: u8, new: bool) -> Result<(), DataError> {
        const FIRST: [usize; 2] = [0x06, 0x3A];
        const CONTINUE: (u32, usize) = (0x54EC, 8);
        const NEW: (u32, usize) = (0x54F8, 3);
        let first = FIRST[seat];
        self.write_word(rom, first, CONTINUE)?;
        self.put_word(WINDOW + 128 + first + 0x12, DIGITS + u16::from(times));
        if new {
            self.write_word(rom, first + 80, NEW)?;
            self.write_word(rom, first + 88, GAME)
        } else {
            self.write_word(rom, first + 80, GAME)?;
            self.write_word(rom, first + 90, OVER)
        }
    }

    /// The mark next to the answer that is chosen.
    pub fn mark_answer(&mut self, seat: usize, no: bool, hidden: bool) {
        const FIRST: [usize; 2] = [0x02, 0x36];
        const MARK: u16 = 0x7E7;
        for (row, chosen) in [(1, !no), (2, no)] {
            let cell = if chosen && !hidden { MARK } else { NOTHING };
            self.put_word(WINDOW + 128 * row + FIRST[seat], cell);
        }
    }

    /// The energy of a player. The cell that is partly full is another one for each of them.
    fn write_energy(&mut self, rom: &Rom, seat: usize, energy: i16, first: usize) {
        let place = |at: usize| WINDOW + 128 * (1 + at / 80) + at % 80;
        let energy = energy.clamp(0, 80) as u16;
        let some = PART + seat as u16;
        let (full, part) = (usize::from(energy / 8), u32::from(energy % 8));
        for i in 0..10 {
            let cell = match i {
                _ if i < full => PART - 2,
                _ if i == full => some,
                _ => PART - 1,
            };
            self.put_word(place(first + 2 * i), cell);
        }
        let line = rom.array::<4>(PARTS + 4 * part).unwrap_or(EMPTY);
        for (cell, line) in [(some, line), (PART - 1, EMPTY)] {
            let at = usize::from(cell) * 32;
            for i in 0..8 {
                let line = if (1..6).contains(&i) { line } else { [0x22; 4] };
                self.put(at + 4 * i, &line);
            }
        }
    }

    /// Puts the energy of those of the end of the round under that of the players, in a line that is not there before.
    pub fn write_bosses(&mut self, rom: &Rom, energies: [Option<i16>; 2]) -> Result<(), DataError> {
        if energies == [None; 2] {
            return Ok(());
        }
        const ROW: usize = WINDOW + 128 * 3;
        const NEXT: usize = ROW + 128;
        const NAME_AT: usize = 17;
        const WIDE: usize = WIDTH / 8;
        if self.video.registers[BAR_LINES] == REGISTERS[BAR_LINES] {
            self.video.registers[BAR_LINES] += 1;
            self.video.memory.copy_within(ROW..ROW + 2 * WIDE, NEXT);
            let [left, middle, right] = BOSS_FRAME;
            for i in 0..WIDE {
                let side = if i == 0 { left } else { right };
                let cell = if (1..WIDE - 1).contains(&i) { middle } else { side };
                self.put_word(ROW + 2 * i, cell);
            }
            for (i, address) in (BOSS_NAME..).step_by(2).enumerate().take(10) {
                self.put_word(ROW + 2 * (NAME_AT + i), word_at(rom, address)?);
            }
        }
        for (energy, (some, first)) in energies.into_iter().zip(BOSS_BARS) {
            let Some(energy) = energy else { continue };
            let energy = 4 * energy.max(0) as u16;
            let (full, part) = (usize::from(energy / 8), u32::from(energy % 8));
            let more = BOSS_FULL.iter().find(|(least, _)| energy >= *least);
            for i in 0..10 {
                let [whole, empty] = BOSS_CELLS;
                let cell = match more {
                    Some((_, cell)) => *cell,
                    None if i < full => whole,
                    None if i == full => some,
                    None => empty,
                };
                self.put_word(ROW + 2 * (first + i), cell);
            }
            if more.is_none() {
                let address = BOSS_PARTS + 4 * part;
                let line = rom.array::<4>(address).ok_or(DataError { address })?;
                let at = usize::from(some & 0x7FF) * 32;
                for i in 0..8 {
                    self.put(at + 4 * i, &if i < 3 { [0x22; 4] } else { line });
                }
            }
        }
        Ok(())
    }

    /// Makes the list of sprites. The player's cells go with it.
    pub fn put_sprites(
        &mut self,
        rom: &Rom,
        rules: &enemy::Rules,
        letters: &[[u16; 4]],
        world: &World,
        camera: &Camera,
    ) -> Result<(), DataError> {
        let World { others, frames, players_behind, player_rows, .. } = world;
        let players = [&world.player, &world.mate];
        let mut rows = vec![Vec::new(); ROWS];
        for (index, player) in players.iter().enumerate().filter(|(_, player)| player.here) {
            let depth = whole(player.place[1]).clamp(0, 0xF0);
            rows[player_rows[index]].push(Drawn { depth, behind: players_behind[index], index });
        }
        for (i, (other, frame)) in (players.len()..).zip(others.iter().zip(frames)) {
            let (Some(other), Some(Shown { behind, row, .. })) = (other, *frame) else { continue };
            let depth = whole(other.place[1]).clamp(0, 0xF0);
            let row = &mut rows[row];
            if row.len() < IN_ROW {
                row.push(Drawn { depth, behind, index: i });
            }
        }
        let mut sprites = self.covers.to_vec();
        sprites.extend_from_slice(letters);
        for mut row in rows.into_iter().rev() {
            sort(&mut row);
            for drawn in row {
                let new = if let Some(player) = players.get(drawn.index) {
                    self.player(rom, player, drawn.index, camera)?
                } else {
                    let index = drawn.index - players.len();
                    let (Some(other), Some(Shown { frame, .. })) = (&others[index], frames[index])
                    else {
                        continue;
                    };
                    self.other(rom, rules, other, frame)?
                };
                sprites.extend(new);
            }
        }
        sprites.truncate(MOST + self.covers.len());
        let count = sprites.len();
        for (i, mut sprite) in sprites.into_iter().enumerate() {
            sprite[1] = sprite[1] & 0xFF00 | if i + 1 < count { i as u16 + 1 } else { 0 };
            for (n, word) in sprite.into_iter().enumerate() {
                self.put_word(SPRITES + 8 * i + 2 * n, word);
            }
        }
        Ok(())
    }

    fn player(
        &mut self,
        rom: &Rom,
        player: &Fighter,
        seat: usize,
        camera: &Camera,
    ) -> Result<Vec<[u16; 4]>, DataError> {
        const EACH: u16 = 0x40;
        const SPECIAL: u16 = 0x580;
        let first = EACH * seat as u16;
        let table = PLAYERS[usize::from(player.number) % PLAYERS.len()].animations;
        let place = player.animation;
        let frames = animation(&mut self.animations, rom, table, place, true)?;
        let Some(frame) = frames.and_then(|all| all.frames.get(usize::from(player.frame))) else {
            return Ok(Vec::new());
        };
        let [x, depth, height] = player.place.map(whole);
        let [left, up] = camera.pixels();
        let sprites =
            frame.sprites(x - left + 128, (depth >> 1) + height - up + 128, first, player.in_front);
        for number in SPECIAL..SPECIAL + EACH {
            if let Some(cell) = cast::cell(rom, frame, number)? {
                let at = usize::from(first + number) * 32;
                self.video.memory[at..at + 32].copy_from_slice(&cell.0);
            }
        }
        Ok(sprites)
    }

    fn other(
        &mut self,
        rom: &Rom,
        rules: &enemy::Rules,
        other: &Enemy,
        frame: u8,
    ) -> Result<Vec<[u16; 4]>, DataError> {
        let Some((table, attributes)) = rules.drawing(other) else { return Ok(Vec::new()) };
        let frames = animation(&mut self.animations, rom, table, other.animation, false)?;
        let frame = frames.and_then(|all| all.frames.get(usize::from(frame)));
        let [x, y] = other.screen.map(|at| at as i16);
        Ok(frame.map_or(Vec::new(), |frame| frame.sprites(x, y, attributes, other.in_front)))
    }

    /// The picture.
    pub fn draw(&self) -> Result<Vec<u16>, Unsupported> {
        self.video.draw()
    }
}

fn animation<'a>(
    all: &'a mut BTreeMap<(u32, u8), Option<Animation>>,
    rom: &Rom,
    table: u32,
    place: u8,
    player: bool,
) -> Result<Option<&'a Animation>, DataError> {
    match all.entry((table, place)) {
        Entry::Occupied(there) => Ok(there.into_mut().as_ref()),
        Entry::Vacant(free) => {
            let empty = word_at(rom, table + u32::from(place))? == 0;
            let read = |()| Animation::read(rom, table, place.into(), player);
            Ok(free.insert((!empty).then_some(()).map(read).transpose()?).as_ref())
        }
    }
}

/// The program puts those that are nearer first, exchanging each one with those that go after it.
fn sort(row: &mut [Drawn]) {
    for here in 0..row.len() {
        for next in here + 1..row.len() {
            let (first, second) = (row[here], row[next]);
            let goes_after = first.behind && !second.behind;
            if first.depth < second.depth || first.depth == second.depth && goes_after {
                row.swap(here, next);
            }
        }
    }
}

fn cycles(rom: &Rom, round: u16) -> Result<Vec<Cycle>, DataError> {
    let table = CYCLES + u32::from(word_at(rom, CYCLES + 2 * u32::from(round))?);
    let mut all = Vec::new();
    for entry in (table..).step_by(2) {
        let offset = word_at(rom, entry)?;
        if offset & 0x8000 != 0 {
            break;
        }
        let at = table + u32::from(offset);
        let (steps, moments) = (word_at(rom, at)?, word_at(rom, at + 2)?);
        let count = usize::from(word_at(rom, at + 4)?);
        let mut colors = Vec::new();
        for i in 0..usize::from(moments) * count {
            let word = word_at(rom, at + 6 + 2 * i as u32)?;
            let place = word >> 12 | word & 0x10 | (word & 0x100) >> 3;
            colors.push((usize::from(place), word & 0xEEE));
        }
        let all_moments = colors.chunks(count.max(1)).map(<[_]>::to_vec).collect();
        all.push(Cycle { left: steps, steps, now: 0, all: all_moments });
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(row: &[(i16, bool)]) -> Vec<usize> {
        let drawn = |(index, &(depth, behind))| Drawn { depth, behind, index };
        let mut row: Vec<_> = row.iter().enumerate().map(drawn).collect();
        sort(&mut row);
        row.into_iter().map(|drawn| drawn.index).collect()
    }

    #[test]
    fn those_that_are_nearer_go_first() {
        assert_eq!(order(&[(10, false), (30, false), (20, false)]), [1, 2, 0]);
        // With the same depth they stay as they are, unless one goes behind.
        assert_eq!(order(&[(10, false), (10, false)]), [0, 1]);
        assert_eq!(order(&[(10, true), (10, false)]), [1, 0]);
        assert_eq!(order(&[(10, true), (10, true)]), [0, 1]);
        assert_eq!(order(&[(20, true), (10, false)]), [0, 1]);
    }
}
