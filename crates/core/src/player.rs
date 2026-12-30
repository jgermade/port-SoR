//! What a player does in each step of the first game.
//!
//! So far, on their own: standing, walking, jumping and hitting the air. Being hit, holding an enemy, throws,
//! weapons and the police are not here yet. In the program the player is an object of 128 bytes, updated at `$001C44`.

use crate::{
    DataError,
    boxes::{BoxNumber, Owner, Volume},
    cast,
    ground::{Floor, Ground},
    rom::Rom,
    sprite::Animation,
};
use alloc::vec::Vec;

/// One pixel, or one pixel per step.
pub const ONE: i32 = 0x1_0000;
/// Which animation goes with each state.
const ANIMATIONS: u32 = 0x2F2C;
/// Where the walking speeds of each player are.
const SPEEDS: u32 = 0x3664;
/// The upward speed of the jump of each player.
const JUMPS: u32 = 0x3842;
/// Lists with the steps that each frame lasts.
const DURATIONS: u32 = 0x3A30;
const DURATION_LISTS: u32 = 36;
/// More than any animation has.
const FRAMES: usize = 12;
/// States up to here have an animation.
const STATES: u8 = 0x54;

/// Buttons, as the program keeps them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pad {
    /// Those that are down.
    pub held: u8,
    /// Those that have just gone down.
    pub pressed: u8,
}

/// Bits of [`Pad`].
#[allow(missing_docs)]
pub mod button {
    pub const UP: u8 = 1;
    pub const DOWN: u8 = 2;
    pub const LEFT: u8 = 4;
    pub const RIGHT: u8 = 8;
    /// Attack.
    pub const B: u8 = 0x10;
    /// Jump.
    pub const C: u8 = 0x20;
    /// The police.
    pub const A: u8 = 0x40;
    pub const START: u8 = 0x80;
}

/// What the player is doing. The value is that of the program when facing right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum State {
    /// Standing still.
    Stand = 0x02,
    /// Moving a little after standing for a while.
    Idle = 0x04,
    /// Along the street.
    Walk = 0x06,
    /// Diagonally, away from the camera.
    WalkUpAcross = 0x08,
    /// Away from the camera.
    WalkUp = 0x0A,
    /// Diagonally, towards the camera.
    WalkDownAcross = 0x0C,
    /// Towards the camera.
    WalkDown = 0x0E,
    /// About to leave the floor.
    JumpStart = 0x10,
    /// In the air.
    Jump = 0x12,
    /// Back on the floor.
    Land = 0x14,
    /// Attacking in the air.
    JumpAttack = 0x16,
    /// The first hits of the series.
    Hit1 = 0x18,
    /// See [`State::Hit1`].
    Hit2 = 0x1A,
    /// See [`State::Hit1`].
    Hit3 = 0x1C,
    /// The last one of the series.
    Hit4 = 0x1E,
    /// The attack backwards of Axel and Blaze.
    BackAttack = 0x20,
    /// The attack backwards of Adam, before leaving the floor.
    BackLeapStart = 0x22,
    /// The attack backwards of Adam, in the air.
    BackLeap = 0x24,
    /// Falling where there is no floor.
    Fall = 0x52,
}

impl State {
    const ALL: [Self; 19] = [
        Self::Stand,
        Self::Idle,
        Self::Walk,
        Self::WalkUpAcross,
        Self::WalkUp,
        Self::WalkDownAcross,
        Self::WalkDown,
        Self::JumpStart,
        Self::Jump,
        Self::Land,
        Self::JumpAttack,
        Self::Hit1,
        Self::Hit2,
        Self::Hit3,
        Self::Hit4,
        Self::BackAttack,
        Self::BackLeapStart,
        Self::BackLeap,
        Self::Fall,
    ];

    /// The state with a value of the program, and whether it faces left.
    pub fn from_code(code: u8) -> Option<(Self, bool)> {
        let state = Self::ALL.into_iter().find(|state| *state as u8 == code & !1)?;
        Some((state, code & 1 != 0))
    }

    fn is_walking(self) -> bool {
        matches!(
            self,
            Self::Walk | Self::WalkUpAcross | Self::WalkUp | Self::WalkDownAcross | Self::WalkDown
        )
    }

    /// The one that follows in the series.
    fn next_hit(self) -> Self {
        match self {
            Self::Hit1 => Self::Hit2,
            Self::Hit2 => Self::Hit3,
            Self::Hit3 => Self::Hit4,
            _ => Self::Hit1,
        }
    }
}

/// What an object that touched the player has said. The program leaves it for the next step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Contact {
    /// Nothing.
    #[default]
    None,
    /// The attack of the player has hit something.
    Landed,
}

/// Something that cannot be walked through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Obstacle {
    /// The kind of object.
    pub kind: u8,
    /// Along the street.
    pub x: i16,
    /// Across the street.
    pub depth: i16,
    /// Whether it is moving along the street.
    pub moving: bool,
}

impl Obstacle {
    /// Start and length along the street, and across it.
    fn sides(&self) -> [i16; 4] {
        match self.kind {
            0x11 | 0x19 => [-28, 56, -10, 14],
            0x18 => [-28, 56, -16, 20],
            0x1D => [-30, 60, -28, 32],
            0x1F => [-30, 60, -20, 24],
            _ => [-36, 72, -20, 24],
        }
    }
}

/// What the player finds around in a step.
#[derive(Debug, Clone, Copy)]
pub struct Around<'a> {
    /// The floor.
    pub ground: &'a Ground,
    /// In the order of the program.
    pub obstacles: &'a [Obstacle],
    /// The left side of the picture.
    pub camera: i16,
    /// What the player touched.
    pub contact: Contact,
}

/// The animation of a state.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Action {
    /// Its place in the table of animations.
    place: u8,
    duration: u8,
    /// For each frame, where it hits and where it can be hit.
    boxes: Vec<[Option<Volume>; 2]>,
}

/// What the ROM says about a player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    number: u8,
    /// For each value of the program, which has the side in the low bit.
    actions: Vec<Option<Action>>,
    /// Along and across, for each state.
    speeds: Vec<[i32; 2]>,
    jump: i32,
    durations: Vec<[u8; FRAMES]>,
}

impl Rules {
    /// Reads those of a player, by number: Axel, Adam and Blaze.
    pub fn read(rom: &Rom, number: u8) -> Result<Self, DataError> {
        let byte = |address| rom.u8(address).ok_or(DataError { address });
        let word = |address| rom.u16(address).ok_or(DataError { address }).map(u32::from);
        let long = |address| rom.u32(address).ok_or(DataError { address });
        let table = SPEEDS + 4 * u32::from(number);
        let who = cast::PLAYERS.get(usize::from(number)).ok_or(DataError { address: table })?;
        let action = |state: u8| {
            if State::from_code(state).is_none() {
                return Ok(None);
            }
            let place = byte(ANIMATIONS + u32::from(state))?;
            let animation = who.animation(rom, u16::from(place / 4), place & 2 != 0)?;
            let Some(Animation { duration, frames }) = animation else { return Ok(None) };
            let read = |number: BoxNumber| number.read(rom, Owner::Player);
            let boxes = frames.iter().map(|frame| Ok([read(frame.attack)?, read(frame.body)?]));
            Ok(Some(Action { place, duration, boxes: boxes.collect::<Result<_, _>>()? }))
        };
        let speeds = long(table)?;
        // They are in sixteenths of a pixel.
        let speed = |address| Ok(i32::from(byte(address)? as i8) * (ONE / 16));
        let duration = |list| {
            let at = DURATIONS + word(DURATIONS + 2 * list)?;
            let mut steps = [0; FRAMES];
            for (frame, steps) in (0..).zip(&mut steps) {
                *steps = byte(at + frame)?;
            }
            Ok(steps)
        };
        Ok(Self {
            number,
            actions: (0..STATES).map(action).collect::<Result<_, _>>()?,
            speeds: (0..u32::from(STATES) / 2)
                .map(|state| Ok([speed(speeds + 2 * state)?, speed(speeds + 2 * state + 1)?]))
                .collect::<Result<_, _>>()?,
            jump: long(JUMPS + 4 * u32::from(number))? as i32,
            durations: (0..DURATION_LISTS).map(duration).collect::<Result<_, _>>()?,
        })
    }

    fn action(&self, state: State, left: bool) -> Option<&Action> {
        self.actions[usize::from(state as u8) + usize::from(left)].as_ref()
    }

    /// Where the animation of a state is in the table of the player.
    pub fn place(&self, state: State, left: bool) -> Option<u8> {
        self.action(state, left).map(|action| action.place)
    }

    fn duration(&self, list: u8, frame: u8) -> u8 {
        let list = self.durations.get(usize::from(list));
        list.and_then(|list| list.get(usize::from(frame))).copied().unwrap_or(0)
    }
}

/// A box in its place: start and end along the street, across it, and in height.
pub type Placed = [i16; 6];

/// A player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fighter {
    /// What they are doing.
    pub state: State,
    /// Which side they look to.
    pub left: bool,
    /// Along the street, across it, and height, in parts of a pixel. See [`ONE`]. A smaller height is higher.
    pub place: [i32; 3],
    /// How much each of them changes in a step.
    pub speed: [i32; 3],
    /// Frame of the animation.
    pub frame: u8,
    /// Which list has the steps that the frames last.
    pub list: u8,
    /// Steps that are left for the frame.
    pub left_steps: u8,
    /// The frame and its steps, kept for the state that follows.
    pub kept: (u8, u8),
    /// The kept frame will be used, if the next state is walking.
    pub keep: bool,
    /// A direction has been chosen since the last time that they did something else.
    pub walked: bool,
    /// The speed along the street is not changed by the next state.
    pub keep_speed: bool,
    /// The attack button was pressed again during a hit.
    pub again: bool,
    /// The last hit of the series.
    pub series: State,
    /// Steps to go on with the series.
    pub series_steps: u8,
    /// The hit has touched something, so the series goes on.
    pub landed: bool,
    /// Steps stopped in the air, after an attack that touched something.
    pub stopped: Option<u8>,
    /// Steps during which nothing can touch them.
    pub safe: Option<u8>,
    /// Where they hit.
    pub attack: Option<Placed>,
    /// Where they can be hit.
    pub body: Option<Placed>,
}

const GRAVITY_UP: i32 = 0xE800;
const GRAVITY_ATTACKING: i32 = 0x8800;
const FASTEST_FALL: i32 = 12 * ONE;
const X: usize = 0;
const DEPTH: usize = 1;
const HEIGHT: usize = 2;
const ADAM: u8 = 1;
const BLAZE: u8 = 2;

/// The part in pixels.
fn whole(value: i32) -> i16 {
    (value >> 16) as i16
}

/// Changes the part in pixels, and leaves the rest.
fn set_whole(value: &mut i32, pixels: i16) {
    *value = i32::from(pixels) << 16 | *value & 0xFFFF;
}

impl Fighter {
    /// Whether they are so far down that a life is lost. The program looks at it before anything else in a step.
    pub fn has_fallen(&self) -> bool {
        const BOTTOM: i16 = 448;
        whole(self.place[HEIGHT]) >= BOTTOM
    }

    /// One step of the game. Two moments of the program are here: what the player does, and the edges of the picture.
    pub fn step(&mut self, rules: &Rules, pad: Pad, around: &Around) {
        let before = self.place;
        if self.landed {
            self.series_steps = self.series_steps.wrapping_sub(1);
            if self.series_steps == 0 {
                (self.again, self.landed) = (false, false);
            }
        }
        if let Some(steps) = self.safe {
            self.safe = Some(steps.wrapping_sub(1)).filter(|steps| *steps != 0);
        }
        self.act(rules, pad, around.contact);
        self.speed[HEIGHT] = self.speed[HEIGHT].min(FASTEST_FALL);
        if self.state != State::JumpAttack || self.stopped.is_none() {
            for (place, speed) in self.place.iter_mut().zip(self.speed) {
                *place = place.wrapping_add(speed);
            }
        }
        self.meet_obstacles(around.obstacles);
        self.meet_walls(around.ground, before);
        self.meet_floor(rules, around.ground);
        let boxes = self.boxes(rules);
        let place = self.place.map(whole);
        let put = |volume: Option<Volume>| {
            let volume = volume?;
            let ranges = [volume.x, volume.depth, volume.height];
            Some(core::array::from_fn(|i| {
                place[i / 2]
                    + ranges[i / 2].start
                    + if i % 2 == 1 { ranges[i / 2].length } else { 0 }
            }))
        };
        self.attack = put(boxes[0]);
        self.body = put(boxes[1]).filter(|_| self.safe.is_none());
        self.stay_inside(around);
    }

    fn act(&mut self, rules: &Rules, pad: Pad, contact: Contact) {
        match self.state {
            State::Stand => {
                self.speed[HEIGHT] = 0;
                self.left_steps = self.left_steps.wrapping_sub(1);
                if self.left_steps == 0 {
                    self.change(rules, State::Idle);
                } else {
                    self.choose(rules, pad);
                }
            }
            State::Idle => {
                self.speed[HEIGHT] = 0;
                self.advance(rules);
                if self.frame == if rules.number == ADAM { 11 } else { 2 } {
                    self.change(rules, State::Stand);
                } else {
                    self.choose(rules, pad);
                }
            }
            State::Walk
            | State::WalkUpAcross
            | State::WalkUp
            | State::WalkDownAcross
            | State::WalkDown => {
                self.speed[HEIGHT] = 0;
                self.set_speed(rules);
                self.advance(rules);
                self.choose(rules, pad);
            }
            State::JumpStart => {
                self.left_steps = self.left_steps.wrapping_sub(1);
                if self.left_steps == 0 {
                    self.change(rules, State::Jump);
                    self.speed[HEIGHT] = rules.jump;
                    if pad.held & button::LEFT != 0 {
                        (self.left, self.speed[X]) = (true, -3 * ONE);
                    } else if pad.held & button::RIGHT != 0 {
                        (self.left, self.speed[X]) = (false, 3 * ONE);
                    }
                }
            }
            State::Jump => {
                self.speed[HEIGHT] += GRAVITY_UP;
                self.steer(pad);
                if pad.pressed & button::B != 0 {
                    self.keep_speed = true;
                    self.change(rules, State::JumpAttack);
                }
            }
            State::Land => {
                self.left_steps = self.left_steps.wrapping_sub(1);
                if self.left_steps == 0 {
                    self.change(rules, State::Stand);
                }
            }
            State::JumpAttack => {
                if let Some(steps) = self.stopped {
                    self.stopped = Some(steps.wrapping_sub(1)).filter(|steps| *steps != 0);
                } else if contact == Contact::Landed {
                    self.stopped = Some(4);
                } else {
                    self.fall_attacking();
                    if rules.number == BLAZE && self.frame != 3 {
                        self.advance(rules);
                    }
                }
            }
            State::Hit1 | State::Hit2 | State::Hit3 => self.hit(rules, pad, contact),
            State::Hit4 => {
                self.advance(rules);
                if rules.number == BLAZE && self.frame >= 3 {
                    if self.speed[HEIGHT] == 0 {
                        self.speed[HEIGHT] = -7 * ONE;
                        self.speed[X] = if self.left { 0x7000 } else { -0x7000 };
                    }
                    self.fall_attacking();
                } else if self.frame == 4 {
                    self.choose(rules, pad);
                }
            }
            State::BackAttack => {
                self.advance(rules);
                if self.frame == 3 {
                    self.choose(rules, pad);
                }
            }
            State::BackLeapStart => {
                self.left_steps = self.left_steps.wrapping_sub(1);
                if self.left_steps == 0 {
                    self.change(rules, State::BackLeap);
                    self.speed[HEIGHT] = -0x6_4000;
                }
            }
            State::BackLeap => {
                if self.frame != 2 {
                    self.advance(rules);
                }
                self.speed[HEIGHT] += GRAVITY_UP;
            }
            State::Fall => self.speed[HEIGHT] += GRAVITY_UP,
        }
    }

    fn hit(&mut self, rules: &Rules, pad: Pad, contact: Contact) {
        self.advance(rules);
        if contact == Contact::Landed {
            (self.landed, self.series_steps) = (true, 10);
        }
        if self.state == State::Hit1 && pad.pressed & button::B != 0 && !self.again {
            self.again = true;
            // Missing twice is faster.
            if !self.landed {
                self.list = 6;
                self.left_steps = if self.frame == 1 { 1 } else { 2 };
            }
        }
        self.turn(pad);
        let last = if rules.number == ADAM && self.state == State::Hit3 { 6 } else { 3 };
        if self.frame == last {
            self.choose(rules, pad);
        }
    }

    /// What the buttons say, for one who is free to do anything.
    fn choose(&mut self, rules: &Rules, pad: Pad) {
        let has = |byte: u8, bit: u8| byte & bit != 0;
        if has(pad.held, button::B) && has(pad.pressed, button::C)
            || has(pad.held, button::B) && has(pad.held, button::C) && has(pad.pressed, button::B)
        {
            let state = if rules.number == ADAM { State::BackLeapStart } else { State::BackAttack };
            return self.change(rules, state);
        }
        if has(pad.pressed, button::C) {
            return self.change(rules, State::JumpStart);
        }
        let again = core::mem::take(&mut self.again);
        if again {
            (self.keep, self.kept) = (true, (1, 2));
        }
        if again || has(pad.pressed, button::B) {
            let mut next = State::Hit1;
            if core::mem::take(&mut self.landed) {
                self.keep = false;
                next = self.series.next_hit();
            }
            if next == State::Hit1 {
                self.series_steps = 16;
            }
            self.series = next;
            return self.change(rules, next);
        }
        // With two opposite directions at once, up and right win.
        let across = has(pad.held, button::LEFT | button::RIGHT);
        let left = if across { !has(pad.held, button::RIGHT) } else { self.left };
        let next = match (has(pad.held, button::UP), has(pad.held, button::DOWN), across) {
            (true, _, true) => State::WalkUpAcross,
            (true, _, false) => State::WalkUp,
            (_, true, true) => State::WalkDownAcross,
            (_, true, false) => State::WalkDown,
            (_, _, true) => State::Walk,
            _ => {
                if !matches!(self.state, State::Stand | State::Idle) {
                    self.change(rules, State::Stand);
                }
                return;
            }
        };
        // Changing of direction does not start the steps again.
        if core::mem::replace(&mut self.walked, true) {
            (self.keep, self.kept) = (true, (self.frame, self.left_steps));
        }
        self.begin(rules, next, left);
    }

    /// Begins a state on the same side.
    fn change(&mut self, rules: &Rules, state: State) {
        self.begin(rules, state, self.left);
    }

    fn begin(&mut self, rules: &Rules, state: State, left: bool) {
        if (state, left) == (self.state, self.left) {
            return;
        }
        (self.state, self.left) = (state, left);
        self.list = rules.action(state, left).map_or(0, |action| action.duration);
        self.frame = 0;
        self.left_steps = rules.duration(self.list, 0);
        self.set_speed(rules);
        // What the state before leaves for this one.
        let walks = state.is_walking();
        self.walked &= walks;
        self.again &= matches!(state, State::Hit1 | State::Hit2 | State::Hit3);
        if core::mem::take(&mut self.keep) && walks {
            (self.frame, self.left_steps) = self.kept;
        }
    }

    /// The speed of walking, which is 0 in the other states.
    fn set_speed(&mut self, rules: &Rules) {
        let [x, depth] = rules.speeds[usize::from(self.state as u8 / 2)];
        if !core::mem::take(&mut self.keep_speed) {
            self.speed[X] = if self.left { -x } else { x };
        }
        self.speed[DEPTH] = depth;
    }

    /// Goes on with the animation.
    fn advance(&mut self, rules: &Rules) {
        self.left_steps = self.left_steps.wrapping_sub(1);
        if self.left_steps == 0 {
            let count = rules.action(self.state, self.left).map_or(0, |action| action.boxes.len());
            self.frame += 1;
            if usize::from(self.frame) >= count {
                self.frame = 0;
            }
            self.left_steps = rules.duration(self.list, self.frame);
        }
    }

    fn turn(&mut self, pad: Pad) {
        if pad.held & (button::LEFT | button::RIGHT) != 0 {
            self.left = pad.held & button::LEFT != 0;
        }
    }

    /// Changes the speed in the air.
    fn steer(&mut self, pad: Pad) {
        const MOST: i32 = 0x3_8000;
        if pad.held & button::RIGHT != 0 {
            (self.left, self.speed[X]) = (false, self.speed[X] + 0x6000);
        } else if pad.held & button::LEFT != 0 {
            (self.left, self.speed[X]) = (true, self.speed[X] - 0x6000);
        } else {
            return;
        }
        self.speed[X] = self.speed[X].clamp(-MOST, MOST);
    }

    fn fall_attacking(&mut self) {
        self.speed[HEIGHT] += if self.speed[HEIGHT] < 0 { GRAVITY_UP } else { GRAVITY_ATTACKING };
    }

    fn boxes(&self, rules: &Rules) -> [Option<Volume>; 2] {
        let action = rules.action(self.state, self.left);
        action
            .and_then(|action| action.boxes.get(usize::from(self.frame)))
            .copied()
            .unwrap_or_default()
    }

    fn meet_obstacles(&mut self, obstacles: &[Obstacle]) {
        const PUSHED: u8 = 0x45;
        for obstacle in obstacles {
            if obstacle.kind == PUSHED && obstacle.moving {
                // The program does not look at the others then.
                return;
            }
            let [x, width, depth, length] = obstacle.sides();
            let [start, front] = [obstacle.x + x, obstacle.depth + depth];
            let [here, there] = [X, DEPTH].map(|i| whole(self.place[i]));
            if !(start < here && here < start + width && front < there && there < front + length) {
                continue;
            }
            self.place[X] = self.place[X].wrapping_sub(self.speed[X]);
            self.place[DEPTH] = self.place[DEPTH].wrapping_sub(self.speed[DEPTH]);
            if self.speed[DEPTH] == 0 {
                let side = if obstacle.x >= whole(self.place[X]) { start } else { start + width };
                set_whole(&mut self.place[X], side);
            }
            (self.speed[X], self.speed[DEPTH]) = (0, 0);
            return;
        }
    }

    fn meet_walls(&mut self, ground: &Ground, before: [i32; 3]) {
        const LIFT: u16 = 6;
        const STEP: i16 = 8;
        let [x, depth, height] = self.place.map(whole);
        if self.speed[DEPTH] != 0 && ground.round != LIFT {
            let (floor, level) = ground.at(x, depth, height);
            if level < (height - STEP) as u16 && floor == Floor::Still {
                self.place[DEPTH] -= self.speed[DEPTH];
                self.speed[DEPTH] = 0;
            }
        }
        let [x, depth, height] = self.place.map(whole);
        let ahead = if self.speed[X] < 0 { -STEP } else { STEP };
        let (floor, level) = ground.at(x + ahead, depth, height - STEP);
        if floor == Floor::Air {
            return;
        }
        if level == 0 {
            (self.place[X], self.place[DEPTH]) = (before[X], before[DEPTH]);
        } else {
            self.place[X] -= self.speed[X];
            self.place[DEPTH] -= self.speed[DEPTH];
        }
        (self.speed[X], self.speed[DEPTH]) = (0, 0);
    }

    fn meet_floor(&mut self, rules: &Rules, ground: &Ground) {
        const TALL: i16 = 64;
        let [x, depth, height] = self.place.map(whole);
        if self.speed[HEIGHT] < 0 {
            if ground.at(x, depth, height - TALL).0 != Floor::Air {
                self.place[HEIGHT] -= self.speed[HEIGHT];
                self.speed[HEIGHT] = 0;
            }
            return;
        }
        let (floor, level) = ground.at(x, depth, height);
        match floor {
            Floor::Air => {
                if self.state != State::Fall && self.speed[HEIGHT] == 0 {
                    self.speed[X] = 0;
                    self.speed[HEIGHT] = 0x1_8000;
                    self.change(rules, State::Fall);
                }
                return;
            }
            Floor::Still => {}
            Floor::ToRight => self.place[X] += ONE,
            Floor::ToLeft => self.place[X] -= ONE,
        }
        if level == 0 {
            self.place[X] -= 16 * ONE;
            self.place[HEIGHT] = 160 * ONE;
        } else {
            self.place[HEIGHT] = i32::from(level) << 16;
        }
        if self.speed[HEIGHT] != 0 {
            self.speed[HEIGHT] = 0;
            self.change(rules, State::Land);
        }
    }

    /// The program does this after moving the camera.
    fn stay_inside(&mut self, around: &Around) {
        const EDGE: i16 = 32;
        const ROOM: i16 = 256;
        let floor = |x: i16| {
            let [_, depth, height] = self.place.map(whole);
            around.ground.at(x, depth, height).1
        };
        let x = whole(self.place[X]);
        if floor(x) == 0 {
            // Out of the street: to the nearest place that is in it.
            let first = if around.ground.round == 6 { -24 } else { 8 };
            let near = (0..64).map(|i| first + 8 * i).find_map(|far| {
                [far, -far].into_iter().find(|far| floor(x.wrapping_add(*far)) != 0)
            });
            if let Some(far) = near {
                set_whole(&mut self.place[X], x.wrapping_add(far));
            }
        }
        let start = around.camera + EDGE;
        let x = whole(self.place[X]);
        if !(start..=start + ROOM).contains(&x) {
            set_whole(&mut self.place[X], x.clamp(start, start + ROOM));
        }
        let end = if around.ground.round == 6 { 160 } else { 112 };
        let depth = whole(self.place[DEPTH]);
        if !(2..=end).contains(&depth) {
            set_whole(&mut self.place[DEPTH], depth.clamp(2, end));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boxes::Range;
    use alloc::vec;

    const NOTHING: Pad = Pad { held: 0, pressed: 0 };

    /// Every animation has 6 frames of 2 steps.
    fn rules(number: u8) -> Rules {
        let range = |start, length| Range { start, length };
        let body = Volume { x: range(-4, 8), depth: range(-8, 16), height: range(-50, 50) };
        let action = Action { place: 0, duration: 0, boxes: vec![[None, Some(body)]; 6] };
        let mut speeds = vec![[0, 0]; usize::from(STATES) / 2];
        speeds[State::Walk as usize / 2] = [3 * ONE, 0];
        speeds[State::WalkUpAcross as usize / 2] = [2 * ONE, -2 * ONE];
        Rules {
            number,
            actions: vec![Some(action); usize::from(STATES)],
            speeds,
            jump: -8 * ONE,
            durations: vec![[2; FRAMES]; 36],
        }
    }

    fn fighter() -> Fighter {
        Fighter {
            state: State::Stand,
            left: false,
            place: [100 * ONE, 60 * ONE, 160 * ONE],
            speed: [0; 3],
            frame: 0,
            list: 0,
            left_steps: 90,
            kept: (0, 0),
            keep: false,
            walked: false,
            keep_speed: false,
            again: false,
            series: State::Hit4,
            series_steps: 0,
            landed: false,
            stopped: None,
            safe: None,
            attack: None,
            body: None,
        }
    }

    /// Plays some steps on a flat floor.
    fn play(fighter: &mut Fighter, number: u8, pads: &[Pad], contact: Contact) {
        let (rules, ground) = (rules(number), Ground::flat(Floor::Still, 160));
        for pad in pads {
            fighter.step(
                &rules,
                *pad,
                &Around { ground: &ground, obstacles: &[], camera: 0, contact },
            );
        }
    }

    fn press(button: u8) -> Pad {
        Pad { held: button, pressed: button }
    }

    #[test]
    fn walks_and_stops_at_the_edge_of_the_picture() {
        let mut axel = fighter();
        let left = Pad { held: button::LEFT, pressed: 0 };
        play(&mut axel, 0, &[left; 2], Contact::None);
        // The first step only turns.
        assert_eq!((axel.state, axel.left, axel.place[0]), (State::Walk, true, 94 * ONE));
        assert_eq!(axel.body, Some([90, 98, 52, 68, 110, 160]));
        play(&mut axel, 0, &[left; 60], Contact::None);
        assert_eq!(axel.place[0], 32 * ONE);
        play(&mut axel, 0, &[NOTHING], Contact::None);
        assert_eq!((axel.state, axel.speed), (State::Stand, [0; 3]));
    }

    #[test]
    fn changing_of_direction_does_not_start_the_steps_again() {
        let mut axel = fighter();
        play(&mut axel, 0, &[Pad { held: button::RIGHT, pressed: 0 }; 4], Contact::None);
        assert_eq!((axel.frame, axel.left_steps), (1, 1));
        play(&mut axel, 0, &[Pad { held: button::RIGHT | button::UP, pressed: 0 }], Contact::None);
        assert_eq!((axel.state, axel.frame, axel.left_steps), (State::WalkUpAcross, 2, 2));
    }

    #[test]
    fn jumps_and_comes_back_to_the_floor() {
        let mut axel = fighter();
        let mut highest = axel.place[2];
        play(&mut axel, 0, &[press(button::C), NOTHING], Contact::None);
        assert_eq!(axel.state, State::JumpStart);
        play(&mut axel, 0, &[Pad { held: button::RIGHT, pressed: 0 }], Contact::None);
        assert_eq!((axel.state, axel.speed), (State::Jump, [3 * ONE, 0, -8 * ONE]));
        while axel.state == State::Jump {
            play(&mut axel, 0, &[NOTHING], Contact::None);
            highest = highest.min(axel.place[2]);
        }
        assert_eq!((axel.state, axel.place[2], axel.speed), (State::Land, 160 * ONE, [0; 3]));
        assert!(highest < 130 * ONE);
        play(&mut axel, 0, &[NOTHING; 2], Contact::None);
        assert_eq!(axel.state, State::Stand);
    }

    #[test]
    fn the_series_goes_on_only_if_the_hits_land() {
        for (contact, second) in [(Contact::None, State::Hit1), (Contact::Landed, State::Hit2)] {
            let mut axel = fighter();
            play(&mut axel, 0, &[press(button::B)], Contact::None);
            assert_eq!(axel.state, State::Hit1);
            play(&mut axel, 0, &[NOTHING; 5], contact);
            assert_eq!((axel.state, axel.frame), (State::Hit1, 2));
            play(&mut axel, 0, &[press(button::B)], Contact::None);
            assert_eq!(axel.state, second);
        }
    }

    #[test]
    fn adam_leaps_to_attack_backwards() {
        let both = Pad { held: button::B | button::C, pressed: button::C };
        for (number, state) in [(0, State::BackAttack), (1, State::BackLeapStart)] {
            let mut fighter = fighter();
            play(&mut fighter, number, &[both], Contact::None);
            assert_eq!(fighter.state, state);
        }
    }

    #[test]
    fn obstacles_stop_the_player() {
        let (rules, ground) = (rules(0), Ground::flat(Floor::Still, 160));
        let obstacles = [Obstacle { kind: 0x11, x: 140, depth: 60, moving: false }];
        let around =
            Around { ground: &ground, obstacles: &obstacles, camera: 0, contact: Contact::None };
        let mut axel = fighter();
        for _ in 0..20 {
            axel.step(&rules, Pad { held: button::RIGHT, pressed: 0 }, &around);
        }
        assert_eq!(axel.place[0], 112 * ONE);
    }

    #[test]
    fn falls_where_there_is_no_floor() {
        let (rules, ground) = (rules(0), Ground::flat(Floor::Air, 4096));
        let around = Around { ground: &ground, obstacles: &[], camera: 0, contact: Contact::None };
        let mut axel = fighter();
        axel.step(&rules, NOTHING, &around);
        assert_eq!((axel.state, axel.speed[2]), (State::Fall, 0x1_8000));
        let steps = (1..100).find(|_| {
            axel.step(&rules, NOTHING, &around);
            axel.has_fallen()
        });
        assert_eq!(axel.speed[2], FASTEST_FALL);
        assert!(steps.is_some());
    }

    #[test]
    fn knows_the_values_of_the_program() {
        assert_eq!(State::from_code(0x07), Some((State::Walk, true)));
        assert_eq!(State::from_code(0x60), None);
    }
}
