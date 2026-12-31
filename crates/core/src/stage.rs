//! What happens along a round of the first game: which enemies come, when, and when the picture can go on.
//!
//! The program does it at `$000436`. A round has segments, and in each one there are three lists: the enemies that are
//! already in the street, those that come at some moment when the picture stops, and those that come when others die.

use crate::{
    DataError,
    enemy::{Doing, Enemy, beach, kind, lift, strongman, thing},
    ground::Ground,
    orders::{Orders, noise},
    pack,
    player::set_whole,
    rom::Rom,
    round::ROUNDS,
};
use alloc::vec::Vec;

/// Offsets from here to the lists of each round.
const LISTS: u32 = 0x1_B036;
/// Offsets from here to where each round starts and what it loads.
const STARTS: u32 = 0x1_C1C4;
/// How far one third of a segment is from the next one, and where the first one is.
const THIRDS: u32 = 0x1_C1BC;
/// What is loaded for the end of a round, 6 bytes for each: colors, and the list of cells.
pub(crate) const LAST: u32 = 0x1_C378;
/// The number of the colors of the one of the end, which are not with the others.
pub(crate) const LAST_COLORS: u8 = 15;
/// What the big ones need when they come with the others, 6 bytes for each: the list of cells is the second one, and
/// then where the lists of colors are.
pub(crate) const BIG: u32 = 0x1_C3A8;
const BIG_ONES: usize = 5;
/// Lists of cells to load.
const CELLS: u32 = 0x8672;
const CELL_LISTS: usize = 0x1F;
/// By kind of enemy, from `$20` on: which cells it uses, and which colors.
const LOOKS: u32 = 0xA4E;
const COLORS: u32 = 0xA5A;
/// Kinds in these tables.
const KINDS: usize = 11;
/// What ends a list.
const END: u16 = 0x99;
/// In the kind of those that are only for two players.
const FOR_TWO: u8 = 0x80;
/// Things that a segment can have loaded.
const SETS: usize = 5;
/// Where the cells of the enemy of the end of a round go among them.
const LAST_SET: usize = 3;
/// Segments that a round has before its end.
const fn segments(round: u16) -> u16 {
    if round < crate::camera::SHIP { 3 } else { 5 }
}
/// Cells that are unpacked while there is no picture.
const SPEED: u16 = 5;
/// The places of the enemies among the objects.
const ENEMIES: usize = 32;
/// The cells of the twins are copied in so many steps.
const TWIN_PIECES: u8 = 42;
/// The third round, and where it has things that no other one has.
pub(crate) const BEACH: u16 = 2;
/// The sixth round, whose floor moves in some places.
pub(crate) const FACTORY: u16 = 5;
/// The seventh round, which is a lift. In each of its segments the enemies come when it stops.
pub(crate) const LIFT: u16 = 6;
const GATES: [i16; 2] = [0x288, 0x2B8];
/// Moments of the waves, and steps of each one.
pub(crate) const WAVES: usize = 5;
const WAVE_STEPS: u8 = 5;
/// The colors of the rain. The last one is the one that stays.
pub const RAIN_SHADES: u8 = 5;
/// In a color, the high bit says that it goes to the third set.
const THIRD: u8 = 0x80;

/// What a list says about an enemy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    kind: u8,
    /// It is the end of a list, if it is in one of those that have it.
    ends: bool,
    /// Only when two players have played.
    for_two: bool,
    behavior: u8,
    distances: u8,
    color: u8,
    /// Along the street, or the side from which it comes.
    x: u8,
    /// Its low bits are the level from which it is there.
    depth: u8,
}

/// What each kind of enemy needs to be drawn.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Looks {
    cells: [u8; KINDS],
    colors: [u8; KINDS],
}

impl Looks {
    /// Reads those of all the kinds.
    pub fn read(rom: &Rom) -> Result<Self, DataError> {
        Ok(Self {
            cells: rom.array(LOOKS).ok_or(DataError { address: LOOKS })?,
            colors: rom.array(COLORS).ok_or(DataError { address: COLORS })?,
        })
    }

    /// Which cells a kind of enemy uses, and which colors.
    fn of(&self, kind: u8, color: u8) -> Option<(u8, u8)> {
        let place = usize::from(kind.checked_sub(0x20)?);
        Some((*self.cells.get(place)?, self.colors.get(place)?.wrapping_add(color)))
    }
}

/// What the ROM says about a round.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rules {
    round: u16,
    /// The first position in the list, and then all the lists.
    start: u16,
    list: Vec<u8>,
    /// For each segment, the cells and the colors that are loaded, as the program has them.
    loads: Vec<[u8; 6]>,
    /// Pixels between thirds, and the first one, in units of 256.
    thirds: [u8; 2],
    looks: Looks,
    /// The cells of the enemy of the end.
    last: u8,
    /// The cells of the big ones that come with the others.
    big: [u8; BIG_ONES],
    /// How many cells each piece of each list has.
    cells: Vec<Vec<u16>>,
}

impl Rules {
    /// Reads those of a round, from 0 on.
    pub fn read(rom: &Rom, round: u16) -> Result<Self, DataError> {
        let word = |address| rom.u16(address).ok_or(DataError { address });
        let byte = |address| rom.u8(address).ok_or(DataError { address });
        if round >= ROUNDS {
            return Err(DataError { address: LISTS });
        }
        let round_word = 2 * u32::from(round);
        let list = pack::tiles(rom, LISTS + u32::from(word(LISTS + round_word)?))?;
        let table = STARTS + u32::from(word(STARTS + round_word)?);
        let first = table + u32::from(word(table)?);
        let thirds = THIRDS + u32::from(word(first + 4)?);
        let load = |segment: u32| {
            // The lift does not stop where it begins, and there are the same for the first two.
            let address = match segment {
                0 => first + 6,
                _ => table + u32::from(word(table + 2 * segment)?),
            };
            rom.array(address).ok_or(DataError { address })
        };
        let cells = |number: usize| {
            let at = CELLS + u32::from(word(CELLS + 2 * number as u32)?);
            let count = u32::from(word(at)?) + 1;
            (0..count.min(0x10))
                .map(|i| {
                    let entry = at + 2 + 6 * i;
                    let packed = rom.u32(entry).ok_or(DataError { address: entry })?;
                    Ok(word(packed)? & 0x7FFF)
                })
                .collect::<Result<Vec<_>, _>>()
        };
        let last = LAST + 6 * u32::from(round) + 4;
        let mut big = [0; BIG_ONES];
        for (i, set) in (0..).zip(&mut big) {
            *set = byte(BIG + 6 * i + 1)?;
        }
        Ok(Self {
            round,
            // The program unpacks the lists to an address that ends in $6800.
            start: word(first + 2)?.wrapping_sub(0x6800),
            list,
            loads: (0..=u32::from(segments(round)) + 1).map(load).collect::<Result<_, _>>()?,
            thirds: [word(thirds)? as u8, byte(thirds + 2)?],
            looks: Looks::read(rom)?,
            last: byte(last)?,
            big,
            cells: (0..CELL_LISTS).map(cells).collect::<Result<_, _>>()?,
        })
    }

    fn word(&self, at: u16) -> Option<u16> {
        let bytes = self.list.get(usize::from(at)..usize::from(at) + 2)?;
        Some(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn entry(&self, at: u16) -> Option<Entry> {
        match *self.list.get(usize::from(at)..usize::from(at) + 6)? {
            [kind, behavior, distances, color, fifth, sixth] => {
                let (ends, for_two) = (u16::from(kind) == END, kind & FOR_TWO != 0);
                let kind = kind & !FOR_TWO;
                Some(Entry {
                    kind,
                    ends,
                    for_two,
                    behavior,
                    distances,
                    color,
                    x: sixth,
                    depth: fifth,
                })
            }
            _ => None,
        }
    }
}

/// What the program of the round waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    /// Nothing: the next segment begins.
    #[default]
    Next,
    /// The picture to reach the end of the segment.
    Walk,
    /// The moment of each enemy.
    Timed,
    /// Nothing: it looks at what is left.
    Gather,
    /// An enemy to die, so that another one can come.
    Choose,
    /// The cells of the one that comes.
    Load,
    /// All to die.
    Clear,
    /// The one of the end of the round.
    Last,
    /// The cells of the enemies of the segment.
    Prepare,
    /// The lift to stop.
    Rise,
    /// Something of other rounds, which is not here.
    Other,
}

impl Phase {
    /// What a value of the program is.
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Next,
            2 => Self::Walk,
            4 => Self::Timed,
            6 => Self::Gather,
            8 => Self::Choose,
            0xA => Self::Load,
            0xC => Self::Clear,
            0xE => Self::Last,
            0x10 => Self::Rise,
            0x12 => Self::Prepare,
            _ => Self::Other,
        }
    }
}

/// Bits of [`Stage::flags`].
pub mod flag {
    /// The moment of the next enemy is known.
    pub const TIMED: u8 = 1 << 1;
    /// Enemies come when others die.
    pub const WAVES: u8 = 1 << 2;
    /// All have come: the segment ends when they die.
    pub const ALL: u8 = 1 << 3;
    /// The cells of the next one have been asked for.
    pub const ASKED: u8 = 1 << 4;
    /// This is the end of the round.
    pub const LAST: u8 = 1 << 6;
}

/// Some cells that are ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unpacked {
    /// The number of the list.
    pub list: u8,
    /// The number of the piece in it.
    pub piece: u8,
    /// How many cells of the piece were left before, and are left now.
    pub left: [u16; 2],
}

/// Cells that have to be unpacked.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Loader {
    /// The number of the list and of its piece, and the cells that are left of it.
    pub queue: Vec<(u8, u8, u16)>,
    /// The first one has begun.
    pub begun: bool,
    /// Lists that the objects ask for. They go to the queue when the step ends.
    wanted: Vec<u8>,
}

impl Loader {
    fn ask(&mut self, rules: &Rules, list: u8) {
        let pieces = rules.cells.get(usize::from(list)).map_or(&[][..], Vec::as_slice);
        self.queue.extend((0..).zip(pieces).map(|(piece, cells)| (list, piece, *cells)));
    }

    /// Asks for a list without knowing what it has.
    pub(crate) fn want(&mut self, list: u8) {
        self.wanted.push(list);
    }

    /// Whether there is something to unpack.
    pub(crate) fn is_busy(&self) -> bool {
        !(self.queue.is_empty() && self.wanted.is_empty())
    }

    /// Puts in the queue what the objects have asked for.
    pub(crate) fn take_wanted(&mut self, rules: &Rules) {
        for list in core::mem::take(&mut self.wanted) {
            self.ask(rules, list);
        }
    }

    /// What a step does.
    pub fn begin(&mut self) {
        self.begun |= !self.queue.is_empty();
    }

    /// What is done in each picture. Says which cells are ready.
    pub fn unpack(&mut self) -> Option<Unpacked> {
        let (list, piece, left) = self.queue.first_mut().filter(|_| self.begun)?;
        let before = *left;
        *left = before.saturating_sub(SPEED);
        let ready = Unpacked { list: *list, piece: *piece, left: [before, *left] };
        if *left == 0 {
            self.queue.remove(0);
            self.begun = false;
        }
        Some(ready)
    }
}

/// What a round needs to know of its lift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lift {
    /// It goes up.
    pub moves: bool,
    /// It has begun to move, or to stop.
    pub shook: bool,
}

/// How a round goes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Stage {
    /// What it waits for.
    pub phase: Phase,
    /// What it has already done of that.
    pub done: u8,
    /// The part of the round.
    pub segment: u16,
    /// Bits of [`flag`].
    pub flags: u8,
    /// Enemies that are alive.
    pub alive: u16,
    /// How many can come.
    pub room: u8,
    /// Steps until the next one comes.
    pub steps: u16,
    /// The place in the lists.
    pub at: u16,
    /// Those that come when others die.
    waves: Vec<Entry>,
    /// Which one of them comes now, its sets of cells and colors, and what they have.
    chosen: (usize, [usize; 2], [u8; 2]),
    /// Where the next third of a segment begins, in units of 256 pixels.
    pub third: u8,
    /// The cells that are loaded in each place.
    pub sets: [u8; SETS],
    /// Enemies that use each of them.
    pub users: [u8; SETS],
    /// The colors, and who uses them.
    pub colors: [u8; 3],
    /// Enemies that use each of them.
    pub colored: [u8; 3],
    /// The colors of the big one that has come with the others.
    pub big: Option<u8>,
    /// Set that is being loaded.
    pub preparing: i8,
    /// The street goes on: the arrow appears.
    pub goes_on: bool,
    /// Something heavy has fallen, and the picture will shake.
    pub shaken: bool,
    /// It is already shaking.
    pub shakes: bool,
    /// What the lift does.
    pub lift: Lift,
    /// The players go out of the lift on their own, and the steps that they still have for it.
    pub leaves: Option<u8>,
    /// The one of the end of the round has no energy, and the time does not count.
    pub beaten: bool,
    /// A player has come back, and the one of the end of the round falls when it finds it.
    /// When there are two, each one has a bit. If nobody finds the first, the program looks whether somebody is left.
    pub knocked: u8,
    /// The wind takes papers along the street.
    pub wind: bool,
    /// Which of the pictures of the waves is seen, and the steps that it stays.
    pub wave: u8,
    wave_steps: u8,
    /// The color of the rain, and the steps that are left for the next one.
    pub rain: (u8, u8),
    /// The color of the rain that the picture has to have from now on.
    pub shade: Option<u8>,
    /// The one of the end of the round is there, with its name.
    pub named: bool,
    /// The round has ended.
    pub ends: bool,
    /// What it asks the sound for.
    pub orders: Orders,
    /// The level, from 0.
    pub level: u8,
    /// Two players have played, even if one of them is not here any more.
    pub two: bool,
    /// Both players play now. The next segment has the enemies for two.
    pub both: bool,
    /// What is being loaded.
    pub loader: Loader,
    /// The next piece of the cells of the twins, which are not in lists, while they are being copied.
    pub drawing: Option<u8>,
}

impl Stage {
    /// The start of a round, with the enemies that are already there.
    pub fn start(
        rules: &Rules,
        level: u8,
        two: bool,
        others: &mut [Option<Enemy>],
        ground: &Ground,
        camera: i16,
    ) -> Self {
        let mut stage =
            Self { level, two, at: rules.start, third: rules.thirds[1], ..Self::default() };
        stage.load(rules, 0);
        if rules.round == LIFT {
            for (place, kind) in others.iter_mut().zip(lift::ALL) {
                *place = Some(Enemy::new(kind, Doing::from_code(kind, 0)));
            }
        }
        stage.fill(rules, others, ground, camera);
        if rules.round == BEACH {
            for x in GATES {
                if let Some(free) = others.iter_mut().find(|other| other.is_none()) {
                    let mut object = Enemy::new(beach::GATE, Doing::from_code(beach::GATE, 0));
                    set_whole(&mut object.place[0], x);
                    *free = Some(object);
                }
            }
        }
        (stage.phase, stage.done) = (Phase::Prepare, 1 << 2);
        stage.step(rules, others, ground, camera, 0);
        stage
    }

    /// An enemy dies.
    pub(crate) fn lose(&mut self, looks: &Looks, round: u16, kind: u8, color: u8) {
        self.alive = self.alive.wrapping_sub(1);
        if is_big(kind) {
            return self.lose_big();
        }
        if self.flags & flag::WAVES == 0 {
            return;
        }
        self.room = self.room.wrapping_add(1);
        if let Some((set, colors)) = looks.of(kind, color) {
            let first = usize::from(round == 0);
            let place = (first..3).find(|i| self.sets[*i] == set).unwrap_or(3);
            self.users[place] = self.users[place].wrapping_sub(1);
            let place = if colors & THIRD != 0 {
                Some(2)
            } else {
                (0..2).find(|i| self.colors[*i] == colors)
            };
            if let Some(place) = place {
                self.colored[place] = self.colored[place].wrapping_sub(1);
            }
        }
        if self.flags & (flag::ALL | flag::LAST) == flag::ALL && self.alive == 0 {
            self.end_segment();
        }
    }

    /// What it does for one that needs more than the others.
    fn lose_big(&mut self) {
        self.room = self.room.wrapping_add(1);
        self.users[LAST_SET] = self.users[LAST_SET].wrapping_sub(1);
        if self.users[LAST_SET] == 0 {
            // It took the cells of the others, and now they have to be loaded again.
            self.sets[1..].fill(0);
        }
        self.colored[2] = self.colored[2].wrapping_sub(1);
        if self.flags & flag::ALL != 0 && self.alive == 0 {
            self.end_segment();
        }
    }

    /// Whether a bit of [`Self::knocked`] is there. It is asked once.
    pub(crate) fn knocks(&mut self, bit: u8) -> bool {
        let there = self.knocked & 1 << bit != 0;
        self.knocked &= !(1 << bit);
        there
    }

    /// Nobody else comes, because the round ends.
    pub(crate) fn wait_for_end(&mut self) {
        self.go(Phase::Clear);
    }

    /// The piece of the cells of the twins that has to be copied in this step.
    pub(crate) fn draw(&mut self) -> Option<u8> {
        let piece = self.drawing?;
        self.drawing = (piece < TWIN_PIECES).then_some(piece + 1);
        self.drawing.map(|_| piece)
    }

    /// The rain has another color every four steps.
    pub(crate) fn flash(&mut self) {
        let (shade, left) = &mut self.rain;
        if *left > 0 {
            *left -= 1;
            return;
        }
        (*shade, *left) = ((*shade + 1) % RAIN_SHADES, 3);
        self.shade = Some(*shade);
    }

    /// The waves go on. Says whether there is another picture of them.
    pub(crate) fn roll(&mut self, round: u16) -> bool {
        if round != BEACH {
            return false;
        }
        self.wave_steps += 1;
        let next = self.wave_steps == WAVE_STEPS;
        if next {
            (self.wave, self.wave_steps) = ((self.wave + 1) % WAVES as u8, 0);
        }
        next
    }

    fn end_segment(&mut self) {
        self.flags = 0;
        self.go(Phase::Next);
    }

    fn go(&mut self, phase: Phase) {
        (self.phase, self.done) = (phase, 0);
    }

    /// Sets a bit of what it has done. Says whether it was not set.
    fn first(&mut self, bit: u8) -> bool {
        let before = self.done;
        self.done |= 1 << bit;
        before & 1 << bit == 0
    }

    /// What it does in a step, after all the objects. The numbers are where the picture is, and how much further it can
    /// go. Says whether the picture has just stopped, and then those that are behind come back.
    pub fn step(
        &mut self,
        rules: &Rules,
        others: &mut [Option<Enemy>],
        ground: &Ground,
        camera: i16,
        ahead: u16,
    ) -> bool {
        match self.phase {
            Phase::Next => {
                self.two |= self.both;
                self.room = 0;
                self.load(rules, self.segment + 1);
                if self.segment >= segments(rules.round) {
                    if rules.round == LIFT {
                        // Nobody waits at the end of this one.
                        (self.beaten, self.leaves) = (true, self.leaves.or(Some(0)));
                        self.go(Phase::Clear);
                    } else {
                        self.go(Phase::Last);
                    }
                } else {
                    self.fill(rules, others, ground, camera);
                    self.go(Phase::Prepare);
                }
            }
            Phase::Walk => {
                if ahead < 4 {
                    self.flags &= !flag::TIMED;
                    self.go(Phase::Timed);
                    return true;
                }
            }
            Phase::Rise => {
                const STEPS: u16 = 16;
                if self.first(0) {
                    self.steps = STEPS;
                }
                if self.done & 1 << 1 == 0 {
                    self.steps -= 1;
                    if self.steps != 0 {
                        return false;
                    }
                    self.done |= 1 << 1;
                    self.lift.shook = false;
                }
                if self.lift.shook {
                    self.flags &= !flag::TIMED;
                    self.go(Phase::Timed);
                }
            }
            Phase::Timed => self.time(rules, others, ground, camera),
            Phase::Gather => self.gather(rules, others),
            Phase::Choose => self.choose(rules),
            Phase::Load => self.bring(rules, others, ground, camera),
            Phase::Clear => {
                let left = |other: &Option<Enemy>| other.is_some_and(|enemy| enemy.is_common());
                // The program has only one bit for this and for the one that falls when a player comes back.
                if self.knocks(0)
                    && self.flags & flag::LAST == 0
                    && !others.iter().take(ENEMIES).any(left)
                {
                    self.end_segment();
                }
            }
            Phase::Other => {}
            Phase::Last => {
                if self.flags & flag::LAST == 0 {
                    self.flags |= flag::LAST;
                    self.colors[0] = LAST_COLORS;
                    (self.sets[LAST_SET], self.steps) = (rules.last, 32);
                    self.loader.ask(rules, rules.last);
                    self.orders.ask(noise::HUSH);
                }
                if self.loader.queue.is_empty() {
                    self.steps -= 1;
                    if self.steps == 0 {
                        self.orders.ask(noise::BOSS_MUSIC);
                        self.go(Phase::Prepare);
                    }
                }
            }
            Phase::Prepare => self.prepare(rules),
        }
        false
    }

    /// What is loaded for a segment.
    fn load(&mut self, rules: &Rules, segment: u16) {
        let Some([sets @ .., first, second]) = rules.loads.get(usize::from(segment)) else {
            return;
        };
        self.sets[..4].copy_from_slice(sets);
        [self.colors[0], self.colors[1]] = [first & 15, *second];
        if first & THIRD == 0 && first >> 4 != 0 {
            self.colors[2] = (first >> 4) + 8;
        }
    }

    /// Asks for the cells of the next set. When there are no more, the picture can go on.
    fn prepare(&mut self, rules: &Rules) {
        if self.first(0) {
            self.preparing = 3;
        }
        if self.first(1) {
            self.preparing -= 1;
            if let Ok(place) = usize::try_from(self.preparing) {
                if self.sets[place] == 0 {
                    self.done &= !(1 << 1);
                    return;
                }
                self.loader.ask(rules, list(self.sets[place], place));
            } else {
                if self.first(3) && self.sets[LAST_SET] != 0 {
                    self.preparing += 1;
                    self.loader.ask(rules, self.sets[LAST_SET]);
                } else {
                    if self.flags & flag::LAST != 0 {
                        self.flags &= !flag::TIMED;
                        self.go(Phase::Timed);
                    } else {
                        self.goes_on |= self.done & 1 << 2 == 0;
                        self.go(if rules.round == LIFT { Phase::Rise } else { Phase::Walk });
                    }
                    return;
                }
            }
        }
        if self.loader.queue.is_empty() {
            self.done &= !(1 << 1);
        }
    }

    /// Whether an enemy of the lists is there in this level.
    fn counts(&self, entry: &Entry) -> bool {
        entry.depth & 3 <= self.level && (self.two || !entry.for_two)
    }

    /// Puts the enemies of a segment in the street, in its three parts.
    fn fill(&mut self, rules: &Rules, others: &mut [Option<Enemy>], ground: &Ground, camera: i16) {
        for _ in 0..3 {
            let count = rules.word(self.at).unwrap_or(u16::MAX);
            self.at += 2;
            if count & 0x8000 == 0 {
                for _ in 0..=count {
                    let Some(entry) = rules.entry(self.at) else { return };
                    self.at += 6;
                    // Here the place goes before the depth.
                    let entry = Entry { x: entry.depth, depth: entry.x, ..entry };
                    let free = others.iter_mut().take(ENEMIES).find(|other| other.is_none());
                    let (true, Some(free)) = (self.counts(&entry), free) else { continue };
                    let is_enemy = (0x20..0x2B).contains(&entry.kind);
                    let x = i16::from_be_bytes([self.third, entry.x]);
                    *free = Some(Enemy { stays: is_enemy, ..put(&entry, x, ground, camera) });
                    self.alive += u16::from(is_enemy);
                }
            }
            self.third = self.third.wrapping_add(rules.thirds[0]);
        }
    }

    /// Brings an enemy from a side of the picture, if there is a place for it.
    fn come(
        &mut self,
        entry: &Entry,
        others: &mut [Option<Enemy>],
        ground: &Ground,
        camera: i16,
    ) -> bool {
        let Some(free) = others.iter_mut().take(ENEMIES).find(|other| other.is_none()) else {
            return false;
        };
        let x = if entry.x == 0 { camera + 328 } else { camera - 8 };
        *free = Some(put(entry, x, ground, camera));
        self.alive = self.alive.wrapping_add(1);
        true
    }

    /// Those that come at some moment.
    fn time(&mut self, rules: &Rules, others: &mut [Option<Enemy>], ground: &Ground, camera: i16) {
        if self.flags & flag::TIMED == 0 {
            self.flags |= flag::TIMED;
            loop {
                let steps = rules.word(self.at).unwrap_or(END);
                self.at += 2;
                if steps == END {
                    return self.go(Phase::Gather);
                }
                let Some(entry) = rules.entry(self.at) else { return self.go(Phase::Gather) };
                if self.counts(&entry) {
                    self.steps = steps & 0x7FFF;
                    break;
                }
                self.at += 6;
            }
        }
        self.steps = self.steps.wrapping_sub(1);
        if self.steps == 0 {
            self.steps = 1;
            let entry = rules.entry(self.at);
            if entry.is_some_and(|entry| self.come(&entry, others, ground, camera)) {
                self.flags &= !flag::TIMED;
                self.at += 6;
            }
        }
    }

    /// Looks at who is there and at who has to come.
    fn gather(&mut self, rules: &Rules, others: &[Option<Enemy>]) {
        self.flags |= flag::WAVES;
        for enemy in others.iter().take(ENEMIES).flatten() {
            let Some((set, _)) = rules.looks.of(enemy.kind, 0) else { continue };
            // Those with the high bit are not counted.
            if set & 0x80 != 0 {
                continue;
            }
            if let Some(place) = self.sets.iter().position(|other| *other == set) {
                self.users[place] = self.users[place].wrapping_add(1);
                let place = match enemy.attributes & 0xF000 {
                    0x4000 => 1,
                    0x2000 if matches!(enemy.kind, 0x26 | 0x27) => 2,
                    0x2000 => 0,
                    _ => continue,
                };
                self.colored[place] = self.colored[place].wrapping_add(1);
            }
        }
        let start = self.at + 2;
        self.at = start + rules.word(self.at).unwrap_or(0);
        self.waves = (start..)
            .step_by(6)
            .map_while(|at| rules.entry(at).filter(|entry| !entry.ends))
            .filter(|entry| self.counts(entry))
            .collect();
        let empty = rules.list.get(usize::from(start)).is_none_or(|kind| u16::from(*kind) == END);
        if !empty && self.alive == 0 {
            self.room = 2;
        }
        if self.waves.is_empty() { self.all_came() } else { self.go(Phase::Choose) }
    }

    /// Nobody else comes in this segment.
    fn all_came(&mut self) {
        if self.alive == 0 && self.flags & flag::LAST == 0 {
            return self.end_segment();
        }
        self.flags |= flag::ALL;
        self.go(Phase::Clear);
    }

    /// Looks for the first one whose cells and colors have a place.
    fn choose(&mut self, rules: &Rules) {
        if self.room == 0 {
            return;
        }
        let chosen = self.waves.iter().enumerate().find_map(|(index, entry)| {
            if is_big(entry.kind) {
                let set = rules.big.get(usize::from(entry.color & 0xF)).copied()?;
                let fits = self.fits_big(set, entry.color);
                return fits.then_some((index, [LAST_SET, 2], [set, entry.color]));
            }
            let (set, colors) = rules.looks.of(entry.kind, entry.color)?;
            let set = (set, self.place_for_cells(rules, set)?);
            let colors = (colors & !THIRD, self.place_for_colors(colors)?);
            Some((index, [set.1, colors.1], [set.0, colors.0]))
        });
        if let Some(chosen) = chosen {
            self.chosen = chosen;
            if let (_, [LAST_SET, _], [_, color]) = chosen {
                (self.colors[0], self.big) = (color, Some(color));
            }
            self.go(Phase::Load);
        }
    }

    /// A big one needs the cells of two of the others, and also of their colors.
    fn fits_big(&self, set: u8, colors: u8) -> bool {
        (self.sets[LAST_SET] == set || self.users[1..=LAST_SET] == [0; 3])
            && (self.colors[2] == colors || self.colored[0] == 0 && self.colored[2] == 0)
    }

    fn is_last(&self) -> bool {
        self.flags & flag::LAST != 0 || self.sets[LAST_SET] != 0
    }

    fn place_for_cells(&self, rules: &Rules, set: u8) -> Option<usize> {
        /// The one that needs all the places.
        const HUGE: u8 = 0x1E;
        if self.is_last() {
            let fits = self.sets[LAST_SET] != HUGE && (self.sets[0] == set || self.users[0] == 0);
            return fits.then_some(0);
        }
        let mut places = usize::from(rules.round == 0)..3;
        places
            .clone()
            .find(|place| self.sets[*place] == set)
            .or_else(|| places.find(|place| self.users[*place] == 0))
    }

    fn place_for_colors(&self, colors: u8) -> Option<usize> {
        let fits = |place: &usize| self.colors[*place] == colors & !THIRD;
        let free = |place: &usize| self.colored[*place] == 0;
        match (colors & THIRD != 0, self.is_last()) {
            (true, true) => None,
            (true, false) => Some(2).filter(|place| fits(place) || free(place)),
            (false, true) => Some(1).filter(|place| fits(place) || free(place)),
            (false, false) => (0..2).find(fits).or_else(|| (0..2).find(free)),
        }
    }

    /// Loads what the chosen one needs, and brings it.
    fn bring(&mut self, rules: &Rules, others: &mut [Option<Enemy>], ground: &Ground, camera: i16) {
        let (index, [place, colors], [set, color]) = self.chosen;
        if self.flags & flag::ASKED == 0 {
            self.flags |= flag::ASKED;
            if place != LAST_SET {
                // The program loads them again even if they are there.
                self.loader.ask(rules, list(set, place));
            } else if self.sets[place] != set {
                self.loader.ask(rules, set);
            }
        }
        let Some(entry) = self.waves.get(index).copied() else { return };
        if !self.loader.queue.is_empty() || !self.come(&entry, others, ground, camera) {
            return;
        }
        self.room = self.room.wrapping_sub(1);
        self.waves.remove(index);
        (self.sets[place], self.colors[colors]) = (set, color);
        self.users[place] = self.users[place].wrapping_add(1);
        self.colored[colors] = self.colored[colors].wrapping_add(1);
        if self.waves.is_empty() {
            return self.all_came();
        }
        self.flags &= !flag::ASKED;
        self.go(Phase::Choose);
    }

    /// The colors that the video chip has. Those of who comes next are there before the enemy, as its cells are asked for.
    pub(crate) fn colors_in_chip(&self) -> [u8; 3] {
        let mut colors = self.colors;
        if self.phase == Phase::Load && self.flags & flag::ASKED != 0 {
            let (_, [_, place], [_, color]) = self.chosen;
            colors[place] = color;
        }
        colors
    }

    /// How many are still to come when others die.
    pub fn waiting(&self) -> usize {
        self.waves.len()
    }

    /// Where the cells and the colors of a new enemy are, as the video chip needs them.
    pub(crate) fn attributes(&self, looks: &Looks, kind: u8, color: u8) -> u16 {
        const FIRST: u16 = 0x130;
        const CELLS: u16 = 0x12C;
        let Some((set, colors)) = looks.of(kind, color) else { return 0 };
        let place = self.sets.iter().position(|other| *other == set & 0x7F).unwrap_or(0) as u16;
        let first = colors & THIRD != 0 || self.colors[0] == colors;
        FIRST + CELLS * place + if first { 0x2000 } else { 0x4000 }
    }
}

/// Whether a kind needs more than the others to come with them.
fn is_big(kind: u8) -> bool {
    !matches!(kind, 0x20..=0x27 | 0x2A)
}

/// The list of cells of a set in a place.
fn list(set: u8, place: usize) -> u8 {
    const FIRST: u8 = 0xB;
    (set - 1) * 3 + (2 - place as u8) + FIRST
}

/// An object of a list, on the floor.
fn put(entry: &Entry, x: i16, ground: &Ground, camera: i16) -> Enemy {
    /// The round where the objects are in front of the street.
    const IN_FRONT: u16 = 4;
    let depth = i16::from(entry.depth);
    let height = if ground.round == LIFT { 0x88 } else { ground.at(x, depth, 0).1 as i16 };
    let mut object = Enemy::new(entry.kind, Doing::from_code(entry.kind, 0));
    let place = [x, depth, height];
    for (part, value) in object.place.iter_mut().zip(place) {
        set_whole(part, value);
    }
    let is_thing = !matches!(entry.kind, kind::KNIFER..=0x2A);
    object.in_front = ground.round == IN_FRONT;
    object.behavior = entry.behavior;
    if entry.kind == beach::RAIN {
        object.pace = camera as u16;
    }
    if is_thing {
        // Of two that end a round, this says which one it is.
        let is_one = entry.kind == strongman::KIND;
        *(if is_one { &mut object.distances } else { &mut object.drop }) = entry.distances;
        object.color = if is_one || entry.kind == thing::kind::LAMP { entry.color } else { 0 };
    } else {
        (object.distances, object.color) = (entry.distances, entry.color);
    }
    object
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ground::Floor, player::whole};
    use alloc::vec;

    /// One already in the street, and one more for two players only. Another one comes in 3 steps, and one that is not
    /// there in this level. Then come two when others die, and there is nobody in the next segment.
    fn rules() -> Rules {
        let list = [
            &[0, 1, 0x22, 5, 1, 0, 0x40, 0x30, 0xA2, 0, 0, 0, 0x50, 0x30][..],
            &[0xFF, 0xFF, 0xFF, 0xFF],
            &[0, 1, 0x22, 0, 0, 0, 0x33, 0],
            &[0, 3, 0x22, 0, 0, 0, 0x30, 1, 0, 0x99],
            &[0, 14, 0x22, 0, 0, 1, 0x30, 0, 0x24, 0, 0, 0, 0x30, 0, 0x99, 0],
            &[0xFF; 6],
        ];
        Rules {
            list: list.concat(),
            loads: vec![[0, 1, 2, 0, 0, 3], [0, 1, 3, 0, 0, 3], [0; 6], [0; 6], [0; 6]],
            thirds: [1, 2],
            looks: Looks { cells: [1, 1, 1, 1, 2, 3, 4, 5, 0x85, 0x81, 3], colors: [0; KINDS] },
            last: 0x1C,
            cells: vec![vec![12]; CELL_LISTS],
            ..Rules::default()
        }
    }

    struct Street {
        rules: Rules,
        stage: Stage,
        others: Vec<Option<Enemy>>,
        ground: Ground,
    }

    impl Street {
        fn new() -> Self {
            let (rules, ground) = (rules(), Ground::flat(Floor::Still, 160));
            let mut others = vec![None; 40];
            let stage = Stage::start(&rules, 0, false, &mut others, &ground, 0x200);
            Self { rules, stage, others, ground }
        }

        fn step(&mut self, ahead: u16) -> bool {
            self.stage.loader.unpack();
            self.stage.loader.begin();
            let Self { rules, stage, others, ground } = self;
            let stops = stage.step(rules, others, ground, 0x200, ahead);
            stage.loader.unpack();
            stops
        }

        fn until(&mut self, phase: Phase) -> u32 {
            let steps = (1..100).find(|_| {
                self.step(100);
                self.stage.phase == phase
            });
            steps.expect("it never does that")
        }

        fn kill(&mut self, index: usize) {
            let enemy = self.others[index].take().unwrap();
            self.stage.lose(&self.rules.looks, 0, enemy.kind, enemy.color);
        }

        fn count(&self) -> usize {
            self.others.iter().flatten().count()
        }
    }

    #[test]
    fn a_round_starts_with_the_enemies_of_its_list() {
        let street = Street::new();
        let enemy = street.others[0].unwrap();
        assert_eq!((street.count(), street.stage.alive), (1, 1));
        assert_eq!((enemy.kind, enemy.behavior, enemy.doing), (0x22, 5, Doing::Arrive));
        assert_eq!(enemy.place.map(whole), [0x240, 0x30, 160]);
        assert!(enemy.stays);
        assert_eq!((street.stage.third, street.stage.phase), (5, Phase::Prepare));
    }

    #[test]
    fn the_picture_waits_for_the_cells_and_the_first_time_there_is_no_arrow() {
        let mut street = Street::new();
        // Two lists of 12 cells: each one needs three pictures, and there are two in a step.
        assert!(street.until(Phase::Walk) > 4);
        assert!(!street.stage.goes_on);
        assert_eq!(street.stage.loader, Loader::default());
        assert!(!street.step(4));
        assert_eq!(street.stage.phase, Phase::Walk);
        assert!(street.step(3));
        assert_eq!(street.stage.phase, Phase::Timed);
    }

    /// The street when the two that have their moment have come.
    fn stopped() -> Street {
        let mut street = Street::new();
        street.until(Phase::Walk);
        street.step(0);
        street
    }

    #[test]
    fn an_enemy_comes_at_its_moment_from_its_side() {
        let mut street = stopped();
        // The first of the list is only for harder levels.
        assert_eq!(
            [0; 2].map(|_| {
                street.step(0);
                street.count()
            }),
            [1; 2]
        );
        street.step(0);
        let enemy = street.others[1].unwrap();
        assert_eq!((street.count(), street.stage.alive), (2, 2));
        assert_eq!((enemy.place.map(whole)[0], enemy.stays), (0x200 - 8, false));
    }

    #[test]
    fn nobody_comes_without_a_place() {
        let mut street = stopped();
        let enemy = street.others[0];
        street.others[..32].fill(enemy);
        for _ in 0..5 {
            street.step(0);
        }
        assert_eq!((street.stage.phase, street.stage.alive), (Phase::Timed, 1));
        street.others[7] = None;
        street.step(0);
        assert_eq!((street.stage.alive, street.others[7].is_some()), (2, true));
    }

    #[test]
    fn the_others_come_when_somebody_dies_and_the_segment_ends_with_them() {
        let mut street = stopped();
        for _ in 0..3 {
            street.step(0);
        }
        // Both have the first colors.
        for enemy in street.others.iter_mut().flatten() {
            enemy.attributes = 0x2000;
        }
        street.until(Phase::Choose);
        assert_eq!((street.stage.waiting(), street.stage.users), (2, [0, 2, 0, 0, 0]));
        for _ in 0..5 {
            street.step(0);
        }
        assert_eq!(street.count(), 2);
        street.kill(0);
        street.until(Phase::Load);
        street.until(Phase::Choose);
        // Its colors are others, and it comes in the place of the one that died.
        assert_eq!(street.others[0].map(|enemy| enemy.color), Some(1));
        assert_eq!((street.stage.waiting(), street.stage.colors), (1, [0, 1, 0]));
        street.kill(1);
        street.until(Phase::Clear);
        assert_eq!(street.others[1].map(|enemy| enemy.kind), Some(0x24));
        assert_eq!(street.stage.users, [0, 1, 1, 0, 0]);
        street.kill(0);
        assert_eq!(street.stage.phase, Phase::Clear);
        street.kill(1);
        assert_eq!((street.stage.phase, street.stage.flags), (Phase::Next, 0));
        street.until(Phase::Walk);
        assert!(street.stage.goes_on);
        assert_eq!(street.stage.sets, [0, 1, 3, 0, 0]);
    }

    #[test]
    fn a_player_who_comes_back_to_an_empty_street_goes_on() {
        let after = |flags, enemies| {
            let mut street = stopped();
            street.others.iter_mut().skip(enemies).for_each(|other| *other = None);
            street.stage.wait_for_end();
            street.stage.flags = flags;
            street.step(0);
            assert_eq!(street.stage.phase, Phase::Clear);
            street.stage.knocked = 3;
            street.step(0);
            street.stage.phase
        };
        assert_eq!(after(0, 0), Phase::Next);
        // Somebody is left, or the one of the end was there.
        assert_eq!(after(0, 1), Phase::Clear);
        assert_eq!(after(flag::LAST, 0), Phase::Clear);
    }

    #[test]
    fn the_last_segment_loads_the_one_of_the_end() {
        let mut street = stopped();
        (street.stage.segment, street.stage.flags) = (segments(0), 0);
        street.stage.go(Phase::Next);
        street.step(0);
        assert_eq!(street.stage.phase, Phase::Last);
        assert!(street.until(Phase::Prepare) > 32);
        assert_eq!((street.stage.sets, street.stage.flags), ([0, 0, 0, 0x1C, 0], flag::LAST));
        // It does not wait for the picture.
        street.until(Phase::Timed);
        assert!(!street.stage.goes_on);
    }

    #[test]
    fn says_where_the_cells_and_the_colors_are() {
        let stage = Stage { sets: [0, 1, 2, 0, 0], colors: [4, 3, 0], ..Stage::default() };
        let looks = rules().looks;
        assert_eq!(stage.attributes(&looks, 0x24, 4), 0x130 + 2 * 0x12C + 0x2000);
        assert_eq!(stage.attributes(&looks, 0x22, 3), 0x130 + 0x12C + 0x4000);
        assert_eq!(stage.attributes(&looks, 0x10, 0), 0);
    }

    #[test]
    fn some_come_only_for_two_players() {
        let (rules, ground) = (rules(), Ground::flat(Floor::Still, 160));
        let there = [false, true].map(|two| {
            let mut others = vec![None; 40];
            let stage = Stage::start(&rules, 0, two, &mut others, &ground, 0x200);
            (others.iter().flatten().count(), stage.alive)
        });
        assert_eq!(there, [(1, 1), (2, 2)]);
    }

    #[test]
    fn who_comes_in_later_counts_from_the_next_segment_on() {
        let (rules, ground) = (rules(), Ground::flat(Floor::Still, 160));
        let mut others = vec![None; 40];
        let mut stage = Stage::start(&rules, 0, false, &mut others, &ground, 0x200);
        stage.both = true;
        stage.go(Phase::Walk);
        stage.step(&rules, &mut others, &ground, 0, 100);
        assert!(!stage.two);
        stage.go(Phase::Next);
        stage.step(&rules, &mut others, &ground, 0, 100);
        assert!(stage.two);
        // It stays so when one of them goes.
        stage.both = false;
        stage.go(Phase::Next);
        stage.step(&rules, &mut others, &ground, 0, 100);
        assert!(stage.two);
    }

    #[test]
    fn the_cells_of_the_twins_are_copied_in_pieces() {
        let mut stage = Stage { drawing: Some(0), ..Stage::default() };
        let pieces: Vec<u8> = core::iter::from_fn(|| stage.draw()).collect();
        assert_eq!(pieces, (0..TWIN_PIECES).collect::<Vec<_>>());
        assert_eq!((stage.drawing, stage.draw()), (None, None));
    }

    #[test]
    fn in_the_lift_they_come_when_it_stops_and_nobody_waits_at_the_end() {
        let rules = Rules { round: LIFT, ..rules() };
        let mut others = vec![None; 40];
        let mut ground = Ground::flat(Floor::Still, 160);
        ground.round = LIFT;
        let stage = Stage::start(&rules, 0, false, &mut others, &ground, 0x300);
        let mut street = Street { rules, stage, others, ground };
        let kinds: Vec<_> = street.others.iter().flatten().map(|other| other.kind).collect();
        assert_eq!(kinds[..4], lift::ALL);
        street.until(Phase::Rise);
        assert!(!street.stage.goes_on);
        // It does not look at how it began to move, for some steps.
        street.stage.lift.shook = true;
        (0..16).for_each(|_| assert!(!street.step(0)));
        assert_eq!((street.stage.phase, street.stage.lift.shook), (Phase::Rise, false));
        street.stage.lift.shook = true;
        street.step(0);
        assert_eq!(street.stage.phase, Phase::Timed);

        (street.stage.phase, street.stage.segment) = (Phase::Next, 5);
        street.step(0);
        assert_eq!((street.stage.phase, street.stage.leaves), (Phase::Clear, Some(0)));
        assert!(street.stage.beaten && street.stage.flags & flag::LAST == 0);
    }

    #[test]
    fn the_colors_of_who_comes_are_loaded_before() {
        let mut stage = Stage { colors: [1, 2, 0], ..Stage::default() };
        (stage.phase, stage.chosen) = (Phase::Load, (0, [0, 1], [1, 7]));
        assert_eq!(stage.colors_in_chip(), [1, 2, 0]);
        stage.flags |= flag::ASKED;
        assert_eq!((stage.colors_in_chip(), stage.colors), ([1, 7, 0], [1, 2, 0]));
        // Between one and the next the sign may stay.
        stage.phase = Phase::Clear;
        assert_eq!(stage.colors_in_chip(), [1, 2, 0]);
    }
}
