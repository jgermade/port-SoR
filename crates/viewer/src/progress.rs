//! Compares how a round goes with a recording of the original: the picture, and which enemies come and when.

use crate::{
    compare::{PLAYER, word},
    simulate::read_other,
};
use port_sor_core::{
    DataError,
    camera::{Camera, Stops},
    enemy::{Doing, Enemy},
    ground::Ground,
    rom::Rom,
    stage::{self, Phase, Stage},
    world::OBJECTS,
};

const CAMERA: usize = 0xE000;
/// How the picture moves: the first values are those of a street.
const STREET: u16 = 2;
const SHIP: u16 = 4;
const SEGMENT: usize = 0xFF04;
/// Who has played, a bit for each player. With both, nothing changes it.
pub const TWO: usize = 0xFF38;
const LEVEL: usize = 0xFFC6;
/// Where the program unpacks the lists, in the low half of its addresses.
const LISTS: u16 = 0x6800;
/// The cells that are left of a piece, and the pieces: an address and a place for each.
const CELLS_LEFT: usize = 0xDD28;
/// The set of cells that is being prepared.
const PREPARING: usize = 0xFA4E;
pub const PIECES: usize = 0xDCD0;
/// The police, the fade out, the end of the time and the pause: then the round does not go on.
const POLICE: usize = 0xFA1A;
const OTHERS: [usize; 3] = [0xFA71, 0xFA49, 0xFA46];
const SHAKES: [usize; 2] = [0xFA44, 0xFA45];

fn long(data: &[u8], at: usize) -> i32 {
    i32::from(word(data, at)) << 16 | i32::from(word(data, at + 2))
}

/// What can be compared of a [`Stage`].
#[derive(Debug, PartialEq)]
struct Seen {
    phase: Phase,
    done: u8,
    segment: u16,
    flags: u8,
    alive: u16,
    room: u8,
    /// Only when something waits for them.
    steps: u16,
    at: u16,
    third: u8,
    sets: [u8; 5],
    users: [u8; 5],
    colors: [u8; 3],
    colored: [u8; 3],
    goes_on: bool,
    pieces: usize,
    cells_left: u16,
}

fn read_camera(ram: &[u8]) -> Camera {
    Camera {
        place: [CAMERA + 2, CAMERA + 0xE].map(|at| long(ram, at)),
        limits: [CAMERA + 0x1E, CAMERA + 0x1A].map(|at| long(ram, at)),
        shakes: if ram[SHAKES[0]] != 0 { ram[SHAKES[1]] } else { 0 },
        ship: None,
        lift: None,
    }
}

fn waits(phase: Phase, flags: u8) -> bool {
    phase == Phase::Last || phase == Phase::Timed && flags & stage::flag::TIMED != 0
}

impl Seen {
    fn ours(stage: &Stage) -> Self {
        let loader = &stage.loader;
        Self {
            phase: stage.phase,
            done: stage.done,
            segment: stage.segment,
            flags: stage.flags,
            alive: stage.alive,
            room: stage.room,
            steps: if waits(stage.phase, stage.flags) { stage.steps } else { 0 },
            at: stage.at,
            third: stage.third,
            sets: stage.sets,
            users: stage.users,
            colors: stage.colors,
            colored: stage.colored,
            goes_on: stage.goes_on,
            pieces: loader.queue.len(),
            cells_left: loader.queue.first().filter(|_| loader.begun).map_or(0, |(.., left)| *left),
        }
    }

    fn theirs(ram: &[u8]) -> Self {
        let (phase, flags) = (Phase::from_code(ram[0xFB15]), ram[0xFA05]);
        Self {
            phase,
            done: ram[0xFB14],
            segment: word(ram, SEGMENT),
            flags,
            alive: word(ram, 0xFB1E),
            room: ram[0xFA70],
            steps: if waits(phase, flags) { word(ram, 0xFB16) } else { 0 },
            at: word(ram, 0xFC16).wrapping_sub(LISTS),
            third: ram[0xFB12],
            sets: std::array::from_fn(|i| ram[0xFA60 + i]),
            users: std::array::from_fn(|i| ram[0xFA65 + i]),
            colors: std::array::from_fn(|i| ram[0xFA6A + i]),
            colored: std::array::from_fn(|i| ram[0xFA6D + i]),
            goes_on: ram[0xFA0D] != 0,
            pieces: (0..12).take_while(|i| long(ram, PIECES + 6 * i) != 0).count(),
            cells_left: word(ram, CELLS_LEFT),
        }
    }

    /// Goes on from here.
    fn give(self, stage: &mut Stage) {
        (stage.phase, stage.done, stage.segment) = (self.phase, self.done, self.segment);
        (stage.flags, stage.alive, stage.room) = (self.flags, self.alive, self.room);
        (stage.steps, stage.at, stage.third) = (self.steps, self.at, self.third);
        (stage.sets, stage.users) = (self.sets, self.users);
        (stage.colors, stage.colored) = (self.colors, self.colored);
        stage.goes_on = self.goes_on;
    }
}

/// What does not change in a round, and where ours is.
pub struct Progress {
    round: u16,
    rules: stage::Rules,
    stops: Stops,
    /// How the round goes.
    pub stage: Stage,
    camera: Camera,
    steps: u32,
    /// How many were not the same.
    pub wrong: u32,
    left_out: u32,
    /// The police has come, and other cells are being unpacked.
    adrift: bool,
}

impl Progress {
    /// The start of a round, as soon as the original has it. There is nothing if the enemies are not those of the ROM.
    pub fn new(rom: &Rom, ram: &[u8], ground: &Ground) -> Result<Option<Self>, DataError> {
        let round = ground.round;
        let rules = stage::Rules::read(rom, round)?;
        let start = word(ram, CAMERA + 2) as i16;
        let mut others = [None; OBJECTS];
        let stage = Stage::start(&rules, ram[LEVEL + 1], ram[TWO] == 3, &mut others, ground, start);
        let mut progress = Self {
            round,
            rules,
            stops: Stops::read(rom, round)?,
            stage,
            camera: read_camera(ram),
            steps: 0,
            wrong: 0,
            left_out: 0,
            adrift: false,
        };
        // Some things have already gone to another height.
        let known = |other: &Option<Enemy>| {
            other.map(|other| match (other.doing, other.place) {
                (Doing::Foreign, [x, depth, _]) => (other.kind, [x, depth, 0]),
                (_, place) => (other.kind, place),
            })
        };
        let theirs: [_; OBJECTS] = std::array::from_fn(|index| read_other(ram, index));
        if !others.iter().zip(&theirs).take(32).all(|(ours, theirs)| known(ours) == known(theirs)) {
            return Ok(None);
        }
        progress.compare("the start", ram);
        Ok(Some(progress))
    }

    fn tell(&mut self, what: &str, ours: impl std::fmt::Debug, theirs: impl std::fmt::Debug) {
        self.wrong += 1;
        if self.wrong <= 12 {
            println!("the round, {what}\n  ours   {ours:x?}\n  theirs {theirs:x?}");
        }
    }

    fn compare(&mut self, what: &str, ram: &[u8]) {
        self.steps += 1;
        let (ours, theirs) = (Seen::ours(&self.stage), Seen::theirs(ram));
        if ours != theirs {
            self.tell(what, ours, &theirs);
            theirs.give(&mut self.stage);
        }
    }

    /// The first part of a step, when the picture moves.
    pub fn first(&mut self, before: &[u8], ram: &[u8], count: u16) {
        self.stage.loader.unpack();
        let theirs = read_camera(ram);
        if ram[POLICE] != 0 || [before, ram].iter().any(|ram| word(ram, CAMERA) > STREET) {
            self.left_out += 1;
            self.camera = theirs;
            return;
        }
        self.camera.shakes = if before[SHAKES[0]] != 0 { before[SHAKES[1]] } else { 0 };
        self.camera.follow(&self.stops, &mut self.stage, word(before, PLAYER + 0x28));
        if self.round == SHIP {
            // The sea moves it up and down.
            self.camera.place[1] = theirs.place[1];
        }
        if self.camera != theirs {
            self.tell(&format!("step {count}: the picture"), self.camera, theirs);
            self.camera = theirs;
        }
    }

    /// The second part, after the objects: more of them can come. Says whether those that are behind come back.
    pub fn second(
        &mut self,
        ram: &[u8],
        count: u16,
        others: &mut [Option<Enemy>],
        ground: &Ground,
    ) -> bool {
        if ram[POLICE] != 0 {
            // The round waits, and the cells of the scene are loaded.
            self.pass(ram);
            self.adrift = true;
            return false;
        }
        // Those that the scene has left to unpack are not known here.
        self.adrift &= self.stage.loader.queue.len() != Seen::theirs(ram).pieces;
        if self.adrift {
            self.pass(ram);
            self.left_out += 1;
            return false;
        }
        self.stage.loader.unpack();
        let mut stops = false;
        if OTHERS.iter().all(|at| ram[*at] == 0) {
            self.stage.loader.begin();
            let camera = word(ram, CAMERA + 2) as i16;
            stops = self.stage.step(&self.rules, others, ground, camera, self.camera.ahead());
        }
        self.compare(&format!("step {count}"), ram);
        stops
    }

    /// A step while the colors come: only the program of the round goes on.
    pub fn fade(&mut self, ram: &[u8], ground: &Ground) {
        self.stage.loader.unpack();
        let mut others = [None; OBJECTS];
        self.stage.step(&self.rules, &mut others, ground, 0, self.camera.ahead());
        self.camera = read_camera(ram);
        self.compare("the colors come", ram);
    }

    /// What enemies need to know of the round, when it is not compared.
    pub fn stage_of(ram: &[u8]) -> Stage {
        let mut stage = Stage::default();
        stage.level = ram[LEVEL + 1];
        Seen::theirs(ram).give(&mut stage);
        stage
    }

    /// Goes on from the original after a step that is not compared.
    pub fn pass(&mut self, ram: &[u8]) {
        self.stage.loader.unpack();
        self.stage.loader.begin();
        Seen::theirs(ram).give(&mut self.stage);
        self.stage.preparing = ram[PREPARING] as i8;
        self.camera = read_camera(ram);
    }

    /// Says what has been compared.
    pub fn print(&self) {
        let Self { round, steps, wrong, left_out, .. } = self;
        println!(
            "round {round}: {steps} steps of its program, {left_out} steps with the picture elsewhere; {wrong} differ"
        );
    }
}
