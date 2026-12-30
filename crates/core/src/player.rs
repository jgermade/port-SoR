//! What a player does in each step of the first game.
//!
//! Nothing with a second player is here yet. In the program the player is an object of
//! 128 bytes, updated at `$001C44`.

use crate::{
    DataError,
    boxes::{BoxNumber, Owner, Volume},
    cast,
    enemy::{
        self, Doing, Enemy, Who, boss, strongman, struck,
        thing::{self, kind, order},
    },
    ground::{Floor, Ground},
    orders::{Orders, noise},
    police::{self, Police},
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
const SPARKS: u32 = 0x4710;
/// Lists with the steps that each frame lasts.
const DURATIONS: u32 = 0x3A30;
const DURATION_LISTS: u32 = 36;
/// What each state keeps of the one before, in bits of [`keeps`].
const KEEPS: u32 = 0x394E;
/// What each state tells the enemy that is held.
const MESSAGES: u32 = 0x32F2;
/// Whether each state ends a hit received, and whether it lets the enemy go.
const ENDS: u32 = 0x4FC4;
/// Whether the edges of the picture stop each state.
const EDGES: u32 = 0x45D4;
/// How much each frame hurts.
const DAMAGE: u32 = 0x423C;
/// Where the player is over an enemy, by animation.
const OVER: u32 = 0x4C3E;
/// The same, over the one of the end of the first round.
const OVER_BOSS: u32 = 0x4B6E;
const OVER_CLAWED: u32 = 0x4BAA;
const OVER_STRONGMAN: u32 = 0x4BE6;
/// More than any animation has.
const FRAMES: usize = 12;
/// All states are below.
const STATES: u8 = 0x8E;
/// All places of animations are below.
const PLACES: u8 = 0xA0;
/// The most energy that a player has.
pub const ENERGY: i16 = 80;

/// Bits of [`KEEPS`].
mod keeps {
    pub const WALKED: u8 = 1;
    pub const FRAME: u8 = 2;
    pub const AGAIN: u8 = 0x20;
    pub const KNEES: u8 = 0x40;
    pub const CHANCE: u8 = 0x80;
}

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
    /// Taking something from the floor.
    Take = 0x28,
    /// As [`State::Stand`], with something in the hands. The others that follow are like that too.
    ArmedStand = 0x30,
    /// See [`State::ArmedStand`].
    ArmedWalk = 0x32,
    /// See [`State::ArmedStand`].
    ArmedWalkUpAcross = 0x34,
    /// See [`State::ArmedStand`].
    ArmedWalkUp = 0x36,
    /// See [`State::ArmedStand`].
    ArmedWalkDownAcross = 0x38,
    /// See [`State::ArmedStand`].
    ArmedWalkDown = 0x3A,
    /// See [`State::ArmedStand`].
    ArmedJumpStart = 0x3C,
    /// See [`State::ArmedStand`].
    ArmedJump = 0x3E,
    /// See [`State::ArmedStand`].
    ArmedLand = 0x40,
    /// See [`State::ArmedStand`].
    ArmedJumpAttack = 0x42,
    /// Hitting with a bottle, or throwing.
    Swing = 0x44,
    /// Hitting with something sharp.
    Stab = 0x46,
    /// Hitting with both hands.
    Strike = 0x48,
    /// See [`State::ArmedStand`].
    ArmedBackAttack = 0x4A,
    /// See [`State::ArmedStand`].
    ArmedBackLeapStart = 0x4C,
    /// See [`State::ArmedStand`].
    ArmedBackLeap = 0x4E,
    /// Falling where there is no floor.
    Fall = 0x52,
    /// On the floor after being thrown to it.
    Lie = 0x54,
    /// Without energy, in the air.
    Die = 0x56,
    /// Without energy, on the floor.
    Dead = 0x58,
    /// Hit, but standing.
    Stunned = 0x5A,
    /// Hit, and in the air.
    Knocked = 0x5C,
    /// Getting up.
    Rise = 0x5E,
    /// Holding an enemy, face to face.
    Hold = 0x60,
    /// Throwing an enemy: Axel and Adam.
    Throw = 0x62,
    /// Throwing an enemy: Blaze.
    ThrowOver = 0x64,
    /// Holding an enemy from behind.
    HoldBack = 0x66,
    /// Throwing an enemy backwards, from behind.
    Suplex = 0x68,
    /// The first hits to an enemy that is held.
    Knee1 = 0x6A,
    /// See [`State::Knee1`].
    Knee2 = 0x6C,
    /// The hit that lets the enemy go.
    Knee3 = 0x6E,
    /// After throwing backwards, with the same animation, which goes back.
    SuplexEnd = 0x70,
    /// Standing after getting up.
    Risen = 0x74,
    /// Over an enemy that was held from the front.
    Vault = 0x76,
    /// Held by an enemy, face to face.
    Caught = 0x78,
    /// Held by an enemy, from behind.
    CaughtBehind = 0x7A,
    /// Kicking whoever is ahead, held from behind.
    Kick = 0x7C,
    /// Throwing the enemy who was holding them.
    ThrowBack = 0x7E,
    /// Over an enemy that was held from behind.
    VaultBack = 0x80,
    /// An enemy throws them.
    Thrown = 0x82,
    /// Lifted by the enemy of the end of the third round.
    Tossed = 0x8C,
}

impl State {
    const ALL: [Self; 60] = [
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
        Self::Take,
        Self::ArmedStand,
        Self::ArmedWalk,
        Self::ArmedWalkUpAcross,
        Self::ArmedWalkUp,
        Self::ArmedWalkDownAcross,
        Self::ArmedWalkDown,
        Self::ArmedJumpStart,
        Self::ArmedJump,
        Self::ArmedLand,
        Self::ArmedJumpAttack,
        Self::Swing,
        Self::Stab,
        Self::Strike,
        Self::ArmedBackAttack,
        Self::ArmedBackLeapStart,
        Self::ArmedBackLeap,
        Self::Fall,
        Self::Lie,
        Self::Die,
        Self::Dead,
        Self::Stunned,
        Self::Knocked,
        Self::Rise,
        Self::Hold,
        Self::Throw,
        Self::ThrowOver,
        Self::HoldBack,
        Self::Suplex,
        Self::Knee1,
        Self::Knee2,
        Self::Knee3,
        Self::SuplexEnd,
        Self::Risen,
        Self::Vault,
        Self::Caught,
        Self::CaughtBehind,
        Self::Kick,
        Self::ThrowBack,
        Self::VaultBack,
        Self::Thrown,
        Self::Tossed,
    ];

    /// The state with a value of the program, and whether it faces left.
    pub fn from_code(code: u8) -> Option<(Self, bool)> {
        let mut all = Self::ALL.into_iter();
        let state = all.find(|state| *state as u8 == code & !1)?;
        Some((state, code & 1 != 0))
    }

    /// The same one, with something in the hands.
    fn armed(self) -> Self {
        match self {
            Self::Stand => Self::ArmedStand,
            Self::Walk => Self::ArmedWalk,
            Self::WalkUpAcross => Self::ArmedWalkUpAcross,
            Self::WalkUp => Self::ArmedWalkUp,
            Self::WalkDownAcross => Self::ArmedWalkDownAcross,
            Self::WalkDown => Self::ArmedWalkDown,
            Self::JumpStart => Self::ArmedJumpStart,
            Self::Jump => Self::ArmedJump,
            Self::Land => Self::ArmedLand,
            Self::JumpAttack => Self::ArmedJumpAttack,
            Self::BackAttack => Self::ArmedBackAttack,
            Self::BackLeapStart => Self::ArmedBackLeapStart,
            Self::BackLeap => Self::ArmedBackLeap,
            other => other,
        }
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
    /// Something has hit the player.
    Hit,
    /// The attack of the player has hit something.
    Landed,
    /// They are near enough to hold it.
    Touching,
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

    /// If it stops who is in a place, along and across: its two sides.
    pub(crate) fn stops(&self, [here, there]: [i16; 2]) -> Option<[i16; 2]> {
        let [x, width, depth, length] = self.sides();
        let [start, front] = [self.x + x, self.depth + depth];
        // The program compares without sign: nothing stops anybody if it begins above the street.
        let between = |start: i16, here: i16, end: i16| {
            (start as u16) < here as u16 && (here as u16) < end as u16
        };
        let inside = between(start, here, start + width) && between(front, there, front + length);
        inside.then_some([start, start + width])
    }
}

/// What the player finds around in a step.
#[derive(Debug, Clone, Copy)]
pub struct Around<'a> {
    /// The floor.
    pub ground: &'a Ground,
    /// In the order of the program.
    pub obstacles: &'a [Obstacle],
    /// The left and the upper side of the picture.
    pub camera: [i16; 2],
    /// How many steps the game has had.
    pub steps: u16,
    /// The easiest level of the game.
    pub easy: bool,
    /// The scene of the police, if it has been called.
    pub police: Option<Police>,
    /// The police cannot come: in the lift, while the picture moves up, and in other scenes.
    pub alone: bool,
}

/// The animation of a state.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Action {
    duration: u8,
    /// For each frame, where it hits and where it can be hit.
    boxes: Vec<[Option<Volume>; 2]>,
    /// For each frame, how much it hurts, and in the high half whether it knocks down.
    damage: [u8; FRAMES],
}

/// What the ROM says about a player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    number: u8,
    /// By place, which is half of the one in the table.
    actions: Vec<Option<Action>>,
    /// The place of the animation of each state and side.
    places: Vec<u8>,
    keeps: Vec<u8>,
    messages: Vec<u8>,
    ends: Vec<u8>,
    edges: Vec<u8>,
    /// Along and up: when an enemy that is held is passed over, and when it is passed again.
    over: [[[i8; 2]; FRAMES]; 2],
    over_boss: [[[[i8; 2]; FRAMES]; 2]; 3],
    /// The same, from the enemy that throws the player.
    thrown: [[i8; 2]; FRAMES],
    /// Along and across, for each state.
    speeds: Vec<[i32; 2]>,
    jump: i32,
    /// Where the sparks are from each player, along and up, by animation.
    sparks: [Option<[[i8; 2]; 3]>; 40],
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
        let action = |place: u8| {
            let animation = who.animation(rom, u16::from(place / 2), place & 1 != 0)?;
            let Some(Animation { duration, frames }) = animation else { return Ok(None) };
            let read = |number: BoxNumber| number.read(rom, Owner::Player);
            let boxes = frames.iter().map(|frame| Ok([read(frame.attack)?, read(frame.body)?]));
            let list = DAMAGE + word(DAMAGE + u32::from(place / 2) * 2)?;
            let first = list + u32::from(byte(list + u32::from(number))?) + 3;
            let mut damage = [0; FRAMES];
            for (frame, damage) in (0..).zip(&mut damage) {
                *damage = byte(first + frame)?;
            }
            Ok(Some(Action { duration, boxes: boxes.collect::<Result<_, _>>()?, damage }))
        };
        let list =
            |at| (0..u32::from(STATES) / 2).map(|i| byte(at + i)).collect::<Result<Vec<_>, _>>();
        // The high bit says that there is something there.
        let over = |table: u32, entry: u32| {
            let list = table + (word(table + entry)? & 0x7FFF);
            let list = list + u32::from(byte(list + u32::from(number))?);
            let mut all = [[0; 2]; FRAMES];
            for (frame, moved) in (0..).zip(&mut all) {
                *moved = [byte(list + 2 * frame)? as i8, byte(list + 2 * frame + 1)? as i8];
            }
            Ok(all)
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
        let mut sparks = [None; 40];
        for (at, spark) in (SPARKS..).step_by(2).zip(&mut sparks) {
            let offset = rom.u16(at).ok_or(DataError { address: at })?;
            if offset & 0x8000 == 0 {
                continue;
            }
            let address = SPARKS + u32::from(offset & 0x7FFF);
            let all: [u8; 6] = rom.array(address).ok_or(DataError { address })?;
            *spark = Some(core::array::from_fn(|i| [all[2 * i] as i8, all[2 * i + 1] as i8]));
        }
        Ok(Self {
            number,
            actions: (0..PLACES / 2).map(action).collect::<Result<_, _>>()?,
            places: (0..u32::from(STATES))
                .map(|i| byte(ANIMATIONS + i))
                .collect::<Result<_, _>>()?,
            keeps: list(KEEPS)?,
            messages: list(MESSAGES)?,
            ends: list(ENDS)?,
            edges: list(EDGES)?,
            over: [over(OVER, 6)?, over(OVER, 24)?],
            over_boss: [
                [over(OVER_CLAWED, 6)?, over(OVER_CLAWED, 24)?],
                [over(OVER_BOSS, 6)?, over(OVER_BOSS, 24)?],
                [over(OVER_STRONGMAN, 6)?, over(OVER_STRONGMAN, 24)?],
            ],
            thrown: over(OVER, 14)?,
            speeds: (0..u32::from(STATES) / 2)
                .map(|state| Ok([speed(speeds + 2 * state)?, speed(speeds + 2 * state + 1)?]))
                .collect::<Result<_, _>>()?,
            sparks,
            jump: long(JUMPS + 4 * u32::from(number))? as i32,
            durations: (0..DURATION_LISTS).map(duration).collect::<Result<_, _>>()?,
        })
    }

    /// Number of the player.
    pub fn number(&self) -> u8 {
        self.number
    }

    fn action(&self, place: u8) -> Option<&Action> {
        self.actions.get(usize::from(place / 2))?.as_ref()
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
    /// Place of the animation in the table of the player. Bit 1 is the side.
    pub animation: u8,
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
    /// Energy that is left, up to [`ENERGY`].
    pub energy: i16,
    /// What has touched them since they acted, or what they have.
    pub contact: Contact,
    /// The object of the last contact.
    pub other: Option<Slot>,
    /// How the enemy hurts them, or what they do to the enemy that they hold.
    pub message: u8,
    /// They are drawn behind those that have the same depth.
    pub behind: bool,
    /// They are drawn in front of the street.
    pub in_front: bool,
    /// The enemy that they hold, or the one who holds them.
    pub held: Option<Slot>,
    /// Steps that they have to walk away to let the enemy go.
    pub hold_steps: u8,
    /// The last hit to the enemy that is held, if there is a series.
    pub knee: State,
    /// There is a series of hits to the enemy that is held.
    pub knees: bool,
    /// They have passed over the enemy that they hold.
    pub passed: bool,
    /// They are passing for the second time.
    pub passing_back: bool,
    /// Hit: nothing else hurts them until they stand.
    pub hurt: bool,
    /// Times that they have hit the floor.
    pub bounces: u8,
    /// Energy that they lose when they hit the floor, after an enemy has thrown them.
    pub owed: Option<u8>,
    /// Who lifts them has let them go.
    pub let_go: bool,
    /// They were thrown, and still can come down on their feet: with up and C.
    pub can_land: bool,
    /// They will come down on their feet.
    pub on_feet: bool,
    /// Steps left to throw the enemy who holds them, after a kick.
    pub chance: Option<u8>,
    /// Steps left of the frame, while an enemy throws them.
    pub thrown_steps: u8,
    /// Steps left on the floor, or stunned.
    pub down_steps: u8,
    /// How much they hurt now.
    pub damage: u8,
    /// Whether their hit knocks down.
    pub knocks: bool,
    /// Bits of [`struck`].
    pub struck: u8,
    /// Times that they can call the police.
    pub calls: u8,
    /// Coming down after losing a life. They cannot call until they touch the floor.
    pub returning: bool,
    /// The kind of what they have in the hands, or 0.
    pub armed: u8,
    /// What they had in the hands the last time.
    pub weapon: Option<Slot>,
    /// They have a shadow, because they are in the air.
    pub shadow: bool,
    /// Lives.
    pub lives: u8,
    /// Points.
    pub score: u32,
    /// What this step asks the sound for. [`crate::world::World`] takes it, so it is empty between steps.
    pub orders: Orders,
}

/// Number of an object that is not a player.
pub type Slot = u8;

const GRAVITY_UP: i32 = 0xE800;
const GRAVITY_ATTACKING: i32 = 0x8800;
const FASTEST_FALL: i32 = 12 * ONE;
const X: usize = 0;
const DEPTH: usize = 1;
const HEIGHT: usize = 2;
/// Places of animations.
const JUMP_ATTACK: u8 = 0x14;
const BACK_ATTACK: u8 = 0x24;
const THROW: u8 = 0x68;
const THROW_OVER: u8 = 0x6C;
const STANDING_ARMED: u8 = 0x28;
const WALKING_ARMED: u8 = 0x30;
const OVER_ENEMY: u8 = 0x7C;
/// The same, when an enemy throws the player.
const THROWN: u8 = 0x8C;
const ADAM: u8 = 1;
const BLAZE: u8 = 2;

/// The part in pixels.
pub(crate) fn whole(value: i32) -> i16 {
    (value >> 16) as i16
}

/// Changes the part in pixels, and leaves the rest.
pub(crate) fn set_whole(value: &mut i32, pixels: i16) {
    *value = i32::from(pixels) << 16 | *value & 0xFFFF;
}

/// The program counts lives and calls in decimal, with a digit in each half of the byte. After 99 comes 0.
pub(crate) fn one_more(count: u8) -> u8 {
    match count {
        0x99.. => 0,
        _ if count & 0xF == 9 => count + 7,
        _ => count + 1,
    }
}

fn one_less(count: u8) -> u8 {
    if count & 0xF == 0 { count.wrapping_sub(7) } else { count - 1 }
}

impl Fighter {
    /// Whether the street does not cover them: in two whole rounds, and where they would fall from the lift.
    fn go_in_front(&mut self, ground: &Ground) {
        const LIFT: u16 = 6;
        const OUTSIDE: u16 = 0x1000;
        let [x, depth, height] = self.place.map(whole);
        self.in_front = match ground.round {
            3 | 4 => true,
            LIFT => !self.on_feet && ground.at(x, depth, height).1 == OUTSIDE,
            _ => false,
        };
    }

    /// Someone who has not come into the round yet.
    pub fn new(lives: u8) -> Self {
        Self {
            state: State::Stand,
            left: false,
            place: [0; 3],
            speed: [0; 3],
            animation: 0,
            frame: 0,
            list: 0,
            left_steps: 0,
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
            energy: ENERGY,
            contact: Contact::None,
            other: None,
            message: 0,
            behind: false,
            in_front: false,
            held: None,
            hold_steps: 0,
            knee: State::Knee3,
            knees: false,
            passed: false,
            passing_back: false,
            hurt: false,
            bounces: 0,
            owed: None,
            can_land: false,
            let_go: false,
            on_feet: false,
            chance: None,
            thrown_steps: 0,
            down_steps: 0,
            damage: 0,
            knocks: false,
            struck: 0,
            calls: 1,
            returning: false,
            armed: 0,
            weapon: None,
            shadow: false,
            lives,
            score: 0,
            orders: Orders::default(),
        }
    }

    /// Comes from above, at the start of a round or with another life. Only the lives and the points stay.
    pub(crate) fn come_in(&mut self, rules: &Rules, camera: i16) {
        const SAFE: u8 = 48;
        const DEPTH_IN: i16 = 64;
        *self = Self { score: self.score, orders: self.orders, ..Self::new(self.lives) };
        (self.safe, self.returning) = (Some(SAFE), true);
        self.place = [camera, DEPTH_IN, 0].map(|at| i32::from(at) << 16);
        self.speed[HEIGHT] = 3 * ONE / 2;
        self.change(rules, State::Fall);
    }

    /// A spark where a hit has touched somebody, unless they are behind.
    fn spark(&self, rules: &Rules, others: &mut [Option<Enemy>]) {
        let place = usize::from(self.animation / 4);
        let offsets = rules.sparks.get(place).copied().flatten();
        let x = whole(self.place[X]) as u16;
        let other = self.other.and_then(|other| others[usize::from(other)].as_ref());
        let there = other.map_or(0, |other| whole(other.place[X]) as u16);
        // The program means to compare with the other one on both sides, but on the left it does it with the animation.
        let ahead = if self.left { x >= u16::from((self.animation / 2) & !1) } else { there >= x };
        // The hit to the back is for the other side.
        if !ahead && self.animation & !3 != BACK_ATTACK {
            return;
        }
        let mut spark = Enemy::new(thing::kind::SPARK, Doing::Appear);
        spark.timer = self.damage_of(rules) >> 4;
        spark.place = self.place.map(|at| i32::from(whole(at)) << 16);
        if let Some([along, up]) = offsets.map(|all| all[usize::from(rules.number)]) {
            let along = i32::from(along) * if self.animation & 2 != 0 { -1 } else { 1 };
            spark.place[X] += along * ONE;
            spark.place[HEIGHT] += i32::from(up) * ONE;
        }
        thing::show_sign(others, spark);
    }

    /// How much the frame hurts, and two bits more.
    fn damage_of(&self, rules: &Rules) -> u8 {
        let damage = rules.action(self.animation).map(|action| action.damage);
        damage.and_then(|all| all.get(usize::from(self.frame)).copied()).unwrap_or(0)
    }

    pub(crate) fn lose_life(&mut self) {
        self.lives = one_less(self.lives);
    }

    pub(crate) fn gain_life(&mut self) {
        self.lives = one_more(self.lives);
    }

    /// Whether they are so far down that a life is lost. The program looks at it before anything else in a step.
    pub fn has_fallen(&self) -> bool {
        const BOTTOM: i16 = 448;
        whole(self.place[HEIGHT]) >= BOTTOM
    }

    /// Whether the next step takes a life from them.
    pub fn is_lost(&self) -> bool {
        self.state == State::Dead && self.down_steps <= 1
    }

    /// Whether they call the police in this step.
    pub(crate) fn can_call(&self, pad: Pad, around: &Around) -> bool {
        let asks = pad.pressed & button::A != 0 && !self.returning;
        asks && self.energy != 0 && self.calls != 0 && around.police.is_none() && !around.alone
    }

    /// One step of the game. Two moments of the program are here: what the player does, and the edges of the picture.
    pub fn step(&mut self, rules: &Rules, pad: Pad, around: &Around, others: &mut [Option<Enemy>]) {
        let before = self.place;
        if self.landed {
            self.series_steps = self.series_steps.wrapping_sub(1);
            if self.series_steps == 0 {
                (self.again, self.landed) = (false, false);
            }
        }
        if let Some(police) = &around.police {
            self.wait(rules, around.ground, police.view);
            self.contact = Contact::None;
            return;
        }
        let calls = self.can_call(pad, around);
        if calls {
            self.calls -= 1;
            police::call(others);
        }
        if self.contact == Contact::Landed {
            self.spark(rules, others);
        }
        let shown = (self.state, self.animation, self.frame);
        self.receive(rules, others);
        if let Some(steps) = self.safe {
            self.safe = Some(steps.wrapping_sub(1)).filter(|steps| *steps != 0);
        }
        self.act(rules, pad, around, others);
        self.go_in_front(around.ground);
        self.speed[HEIGHT] = self.speed[HEIGHT].min(FASTEST_FALL);
        if self.animation & !3 != JUMP_ATTACK || self.stopped.is_none() {
            for (place, speed) in self.place.iter_mut().zip(self.speed) {
                *place = place.wrapping_add(speed);
            }
        }
        self.follow_held(rules, others);
        self.meet_obstacles(around.obstacles);
        self.meet_walls(around.ground, before);
        let boxes = self.boxes(rules);
        let bounced = self.meet_floor(rules, pad, around.ground, others);
        // Every state but a bounce puts the boxes of its first frame.
        let boxes = if bounced { boxes } else { self.boxes(rules) };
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
        let damage = self.damage_of(rules);
        (self.damage, self.knocks) = (damage & 0xF, damage & 0x10 != 0);
        let state = self.state as usize / 2;
        // Not all the states have something to tell.
        self.message =
            Some(rules.messages[state]).filter(|message| message & 0x80 == 0).unwrap_or(0);
        let ends = rules.ends[state];
        self.hurt &= ends & 0xF0 != 0;
        self.held = self.held.filter(|_| ends & 0xF != 0);
        if let Some(held) = self.held {
            match (ends & 0xF, &mut others[usize::from(held)]) {
                (1, Some(held)) => held.behind = true,
                _ => self.behind = true,
            }
        }
        self.attack = put(boxes[0]);
        self.body = put(boxes[1]).filter(|_| self.safe.is_none());
        // What they throw has its spark when it touches the floor.
        let slams = match self.animation & !3 {
            THROW => self.frame == 0,
            THROW_OVER => self.frame == if rules.number == BLAZE { 3 } else { 1 },
            _ => false,
        };
        if slams && shown != (self.state, self.animation, self.frame) {
            self.spark(rules, others);
        }
        self.contact = Contact::None;
        // The picture goes away without them.
        if around.police.is_none() && !calls {
            self.stay_inside(around, rules.edges[state] & 0x80 == 0);
        }
    }

    /// Nobody moves until the police goes, not even in the air. Whoever is on the floor, and out of the picture to the
    /// right, stands.
    fn wait(&mut self, rules: &Rules, ground: &Ground, view: i16) {
        const FAR: i16 = 352;
        let [x, depth, height] = self.place.map(whole);
        if self.speed[HEIGHT] != 0 || self.hurt || (x as u16) < (view + FAR) as u16 {
            return;
        }
        set_whole(&mut self.place[HEIGHT], ground.at(x, depth, height).1 as i16);
        self.speed = [0; 3];
        if self.state != State::Stand {
            self.rest(rules, State::Stand);
            (self.damage, self.knocks, self.contact, self.message) = (0, false, Contact::None, 0);
            (self.attack, self.body, self.other, self.held, self.owed) =
                (None, None, None, None, None);
            (self.kept, self.keep, self.keep_speed, self.walked) = ((0, 0), false, false, false);
            (self.again, self.series, self.series_steps) = (false, State::Hit4, 0);
            (self.landed, self.stopped, self.hold_steps) = (false, None, 0);
            (self.chance, self.thrown_steps) = (None, 0);
            (self.knee, self.knees, self.passing_back) = (State::Knee3, false, false);
            (self.bounces, self.down_steps, self.can_land, self.on_feet) = (0, 0, false, false);
            self.let_go = false;
        }
    }

    /// What a contact of the step before does.
    fn receive(&mut self, rules: &Rules, others: &mut [Option<Enemy>]) {
        if self.hurt {
            return;
        }
        if (State::Fall as u8..State::Hold as u8).contains(&(self.state as u8)) {
            self.hurt = true;
            return;
        }
        if self.energy <= 0 {
            return self.die(rules, others);
        }
        if self.contact != Contact::Hit {
            return;
        }
        self.struck = 0;
        let how = self.message;
        if let Some(held) = self.held {
            if matches!(self.state, State::Caught | State::CaughtBehind | State::Kick) {
                if let Some(enemy) = &mut others[usize::from(held)] {
                    enemy.struck |= struck::ALONE;
                }
            } else {
                // It is let go.
                self.message = 5;
            }
        }
        match how {
            0 | 1 => {}
            2 => return self.be_caught(rules, State::Caught, others),
            3 => return self.be_caught(rules, State::CaughtBehind, others),
            _ => return,
        }
        let Some(other) = self.other else { return };
        // What is not there any more has only zeros.
        let enemy = others[usize::from(other)];
        let (from, damage, kind) =
            enemy.map_or_else(Default::default, |it| (whole(it.place[X]), it.strength, it.kind));
        let owed = self.owed.take().unwrap_or(0);
        self.lose(if damage == 0 { owed } else { damage });
        let left = whole(self.place[X]) as u16 >= from as u16;
        let falls = how == 1 || self.speed[HEIGHT] != 0;
        if falls {
            let whip = kind == crate::enemy::kind::WHIPPER;
            self.orders.ask(if whip { noise::WHIPPED } else { noise::HURT });
            self.left = left;
        }
        if self.energy == 0 {
            return self.die(rules, others);
        }
        self.hurt = true;
        self.drop(others);
        if falls {
            self.change(rules, State::Knocked);
            self.speed[HEIGHT] = -5 * ONE;
        } else {
            self.orders.ask(noise::HURT);
            self.begin(rules, State::Stunned, left);
            self.down_steps = 10;
        }
        (self.held, self.bounces) = (None, 0);
    }

    /// An enemy holds them.
    fn be_caught(&mut self, rules: &Rules, state: State, others: &mut [Option<Enemy>]) {
        self.drop(others);
        self.change(rules, state);
        (self.held, self.bounces) = (self.other, 0);
        self.speed[HEIGHT] = 0;
    }

    fn be_free(&mut self, rules: &Rules) {
        self.held = None;
        self.change(rules, State::Stand);
    }

    /// What they have in the hands falls.
    fn drop(&mut self, others: &mut [Option<Enemy>]) {
        if core::mem::take(&mut self.armed) != 0
            && let Some(weapon) = self.weapon.take().and_then(|it| others[usize::from(it)].as_mut())
        {
            weapon.second_timer = order::DROPPED;
        }
    }

    /// Standing, or landing, with what they have in the hands.
    fn rest(&mut self, rules: &Rules, state: State) {
        self.change(rules, if self.armed != 0 { state.armed() } else { state });
    }

    fn lose(&mut self, damage: u8) {
        self.energy = (self.energy - i16::from(damage)).clamp(0, ENERGY);
    }

    fn die(&mut self, rules: &Rules, others: &mut [Option<Enemy>]) {
        self.hurt = true;
        self.drop(others);
        if self.held.take().is_some() {
            // The program marks the player, and not the enemy, which finds it by itself.
            self.struck |= struck::ALONE;
        }
        let from = self.other.and_then(|other| others[usize::from(other)].as_ref());
        if let Some(enemy) = from {
            self.left = whole(self.place[X]) as u16 > whole(enemy.place[X]) as u16;
        }
        self.bounces = 0;
        self.change(rules, State::Die);
        self.speed[HEIGHT] = -9 * ONE;
        self.cry(rules);
        if self.lives != 0 {
            self.lives = one_less(self.lives);
        }
    }

    fn act(&mut self, rules: &Rules, pad: Pad, around: &Around, others: &mut [Option<Enemy>]) {
        let (contact, before) = (self.contact, self.frame);
        match self.state {
            State::Stand => {
                self.speed[HEIGHT] = 0;
                self.left_steps = self.left_steps.wrapping_sub(1);
                if self.left_steps == 0 {
                    self.change(rules, State::Idle);
                } else {
                    self.choose(rules, pad, others);
                }
            }
            State::ArmedStand => {
                self.speed[HEIGHT] = 0;
                self.choose(rules, pad, others);
            }
            State::Take => {
                self.left_steps = self.left_steps.wrapping_sub(1);
                if self.left_steps == 0 {
                    self.choose(rules, pad, others);
                }
            }
            State::Swing | State::Stab | State::Strike => self.strike(rules, pad, others),
            State::Idle => {
                self.speed[HEIGHT] = 0;
                self.advance(rules);
                if self.frame == if rules.number == ADAM { 11 } else { 2 } {
                    self.change(rules, State::Stand);
                } else {
                    self.choose(rules, pad, others);
                }
            }
            State::Walk
            | State::WalkUpAcross
            | State::WalkUp
            | State::WalkDownAcross
            | State::WalkDown
            | State::ArmedWalk
            | State::ArmedWalkUpAcross
            | State::ArmedWalkUp
            | State::ArmedWalkDownAcross
            | State::ArmedWalkDown => {
                self.speed[HEIGHT] = 0;
                self.set_speed(rules);
                self.advance(rules);
                self.choose(rules, pad, others);
            }
            State::JumpStart | State::ArmedJumpStart => {
                self.left_steps = self.left_steps.wrapping_sub(1);
                if self.left_steps == 0 {
                    self.follow(rules, State::Jump);
                    self.speed[HEIGHT] = rules.jump;
                    if pad.held & button::LEFT != 0 {
                        self.face(true);
                        self.speed[X] = -3 * ONE;
                    } else if pad.held & button::RIGHT != 0 {
                        self.face(false);
                        self.speed[X] = 3 * ONE;
                    }
                }
            }
            State::Jump | State::ArmedJump => {
                self.speed[HEIGHT] += GRAVITY_UP;
                self.steer(pad);
                if pad.pressed & button::B != 0 {
                    self.keep_speed = true;
                    self.follow(rules, State::JumpAttack);
                    self.shout(rules);
                }
            }
            State::Land | State::ArmedLand => {
                self.left_steps = self.left_steps.wrapping_sub(1);
                if self.left_steps == 0 {
                    self.follow(rules, State::Stand);
                }
            }
            State::JumpAttack | State::ArmedJumpAttack => {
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
            State::Hit1 | State::Hit2 | State::Hit3 => self.hit(rules, pad, others),
            State::Hit4 => {
                self.advance(rules);
                self.swing(before);
                if rules.number == BLAZE && self.frame >= 3 {
                    self.leap_back();
                } else if self.frame == 4 {
                    self.choose(rules, pad, others);
                }
            }
            State::BackAttack | State::ArmedBackAttack => {
                self.advance(rules);
                self.swing(before);
                if self.frame == 3 {
                    self.choose(rules, pad, others);
                }
            }
            State::BackLeapStart | State::ArmedBackLeapStart => {
                self.left_steps = self.left_steps.wrapping_sub(1);
                if self.left_steps == 0 {
                    self.follow(rules, State::BackLeap);
                    self.speed[HEIGHT] = -0x6_4000;
                }
            }
            State::BackLeap | State::ArmedBackLeap => {
                if self.frame != 2 {
                    self.advance(rules);
                }
                self.speed[HEIGHT] += GRAVITY_UP;
            }
            State::Fall | State::Die | State::Knocked => self.speed[HEIGHT] += GRAVITY_UP,
            State::Lie => {
                self.down_steps = self.down_steps.wrapping_sub(1);
                if self.down_steps == 0 {
                    self.change(rules, State::Rise);
                }
            }
            // A life is lost when these steps end, and that is not here.
            State::Dead => {
                self.advance(rules);
                self.down_steps = self.down_steps.saturating_sub(1);
            }
            State::Stunned => {
                self.advance(rules);
                self.down_steps = self.down_steps.wrapping_sub(1);
                if self.down_steps == 0 {
                    (self.hurt, self.armed, self.weapon) = (false, 0, None);
                    self.change(rules, State::Stand);
                }
            }
            State::Rise => {
                self.advance(rules);
                if self.frame == 4 {
                    self.safe = self.safe.or(Some(48));
                    self.change(rules, State::Risen);
                }
            }
            State::Risen => {
                self.advance(rules);
                if self.frame == 2 {
                    self.choose(rules, pad, others);
                }
            }
            State::Hold | State::HoldBack => self.hold(rules, pad, others),
            State::Throw | State::ThrowOver | State::ThrowBack => {
                self.advance(rules);
                if self.frame == if self.state == State::ThrowOver { 3 } else { 2 } {
                    self.choose(rules, pad, others);
                }
            }
            State::Suplex => {
                self.advance(rules);
                if self.frame == 4 {
                    // From here the animation goes back.
                    self.state = State::SuplexEnd;
                    (self.frame, self.left_steps) = (3, 2);
                }
            }
            State::SuplexEnd => {
                self.left_steps = self.left_steps.wrapping_sub(1);
                if self.left_steps == 0 {
                    if self.frame == 1 {
                        self.choose(rules, pad, others);
                    } else {
                        self.frame = self.frame.wrapping_sub(1);
                        self.left_steps = 2;
                    }
                }
            }
            State::Knee1 | State::Knee2 => {
                self.left_steps = self.left_steps.wrapping_sub(1);
                if self.left_steps == 0 {
                    self.change(rules, State::Hold);
                }
            }
            State::Knee3 => {
                self.advance(rules);
                if self.frame == if rules.number == BLAZE { 3 } else { 1 } && self.frame != before {
                    self.orders.ask(noise::KNEE[usize::from(rules.number)]);
                }
                if rules.number == BLAZE && self.frame >= 3 {
                    self.held = None;
                    self.leap_back();
                } else if rules.number != BLAZE && self.frame == 2 {
                    self.held = None;
                    self.choose(rules, pad, others);
                }
            }
            State::Vault | State::VaultBack => self.vault(rules, around),
            State::Caught => self.caught(rules, others),
            State::CaughtBehind => self.caught_behind(rules, pad, others),
            State::Kick => {
                if self.message == 5 {
                    return self.be_free(rules);
                }
                self.advance(rules);
                if self.frame == 3 {
                    self.chance = Some(8);
                    self.change(rules, State::CaughtBehind);
                }
            }
            State::Thrown => self.be_thrown(rules, others),
            State::Tossed => self.be_tossed(rules, others),
        }
    }

    /// The state that follows one that may have something in the hands, whatever happened to it meanwhile.
    fn follow(&mut self, rules: &Rules, next: State) {
        let armed = State::ArmedStand as u8..=State::ArmedBackLeap as u8;
        let next = if armed.contains(&(self.state as u8)) { next.armed() } else { next };
        self.change(rules, next);
    }

    /// Using what they have in the hands.
    fn strike(&mut self, rules: &Rules, pad: Pad, others: &mut [Option<Enemy>]) {
        let before = self.frame;
        self.advance(rules);
        if self.state == State::Swing
            && self.frame == 1
            && let Some(weapon) = self.weapon.and_then(|it| others[usize::from(it)].as_mut())
            && weapon.second_timer != order::NONE
            && matches!(weapon.kind, kind::KNIFE | kind::PEPPER)
        {
            weapon.second_timer = order::THROWN;
            self.armed = 0;
            self.orders.ask(noise::THROW);
        } else {
            self.swing(before);
        }
        if self.frame == if self.state == State::Strike { 3 } else { 2 } {
            self.choose(rules, pad, others);
        }
    }

    fn hit(&mut self, rules: &Rules, pad: Pad, others: &mut [Option<Enemy>]) {
        let before = self.frame;
        self.advance(rules);
        self.swing(before);
        if self.contact == Contact::Landed {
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
            self.choose(rules, pad, others);
        }
    }

    /// What the buttons say, for one who is free to do anything.
    fn choose(&mut self, rules: &Rules, pad: Pad, others: &mut [Option<Enemy>]) {
        let has = |byte: u8, bit: u8| byte & bit != 0;
        if self.take_hold(rules, others) {
            return;
        }
        let armed = self.armed != 0;
        if has(pad.held, button::B) && has(pad.pressed, button::C)
            || has(pad.held, button::B) && has(pad.held, button::C) && has(pad.pressed, button::B)
        {
            let state = if rules.number == ADAM { State::BackLeapStart } else { State::BackAttack };
            return self.rest(rules, state);
        }
        if has(pad.pressed, button::C) {
            self.orders.ask(noise::JUMP);
            return self.rest(rules, State::JumpStart);
        }
        if armed {
            if has(pad.pressed, button::B) {
                if !self.take(rules, others) {
                    let state = self.choose_strike(others);
                    if state == State::Strike {
                        self.orders.ask(noise::SWING_LONG);
                    }
                    self.change(rules, state);
                }
                return;
            }
            // It may not be there any more.
            let weapon = self.weapon.and_then(|it| others[usize::from(it)]);
            let has_it = |weapon: Enemy| {
                weapon.doing == Doing::Carried && weapon.holder == Some(Who::Player)
            };
            if !weapon.is_some_and(has_it) {
                (self.armed, self.weapon) = (0, None);
            }
        } else {
            let again = core::mem::take(&mut self.again);
            if again {
                (self.keep, self.kept) = (true, (1, 2));
            }
            if again || has(pad.pressed, button::B) {
                if self.take(rules, others) {
                    return;
                }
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
                if self.armed != 0 || !matches!(self.state, State::Stand | State::Idle) {
                    self.rest(rules, State::Stand);
                }
                return;
            }
        };
        // Changing of direction does not start the steps again.
        if core::mem::replace(&mut self.walked, true) {
            (self.keep, self.kept) = (true, (self.frame, self.left_steps));
        }
        self.begin(rules, if self.armed != 0 { next.armed() } else { next }, left);
    }

    /// How they use what they have in the hands.
    fn choose_strike(&self, others: &[Option<Enemy>]) -> State {
        const ENEMIES: usize = 32;
        /// This kind of object does not count.
        const NOBODY: u8 = 0x16;
        let weapon = self.weapon.and_then(|it| others[usize::from(it)]);
        let [x, depth, _] = self.place.map(whole);
        let near = |enemy: &Enemy| {
            let [its, across] = [enemy.place[X], enemy.place[DEPTH]].map(whole);
            let far = its.wrapping_sub(x);
            let ahead = ((its as u16) < x as u16) == self.left;
            enemy.kind != NOBODY
                && ahead
                && far.unsigned_abs() < 144
                // Without sign: for the program nobody is near a player at the far edge of the street.
                && ((depth - 12) as u16..(depth + 12) as u16).contains(&(across as u16))
        };
        match self.armed {
            kind::BAT | kind::PIPE => State::Strike,
            kind::BOTTLE if weapon.is_some_and(|weapon| weapon.broken) => State::Stab,
            kind::KNIFE if others.iter().take(ENEMIES).flatten().any(near) => State::Stab,
            _ => State::Swing,
        }
    }

    /// Takes something from the floor. Says whether there was something.
    fn take(&mut self, rules: &Rules, others: &mut [Option<Enemy>]) -> bool {
        if self.state == State::Take {
            return false;
        }
        let place = self.place.map(whole);
        let near = |thing: &Enemy| {
            let [x, depth, height] =
                core::array::from_fn(|i| whole(thing.place[i]).wrapping_sub(place[i]));
            (-20..=20).contains(&x) && (-16..=16).contains(&depth) && (-8..=0).contains(&height)
        };
        let can = |thing: &Enemy| {
            thing::is_prize(thing.kind)
                || thing::is_weapon(thing.kind)
                    && thing.second_timer == order::NONE
                    && thing.timer < 3
        };
        let found = others.iter().position(|it| it.is_some_and(|it| near(&it) && can(&it)));
        let Some(found) = found else { return false };
        let weapon = others[found].map(|it| it.kind).filter(|kind| thing::is_weapon(*kind));
        if let Some(kind) = weapon {
            if self.armed != 0
                && let Some(old) = self.weapon.and_then(|it| others[usize::from(it)].as_mut())
            {
                old.second_timer = order::NONE;
            }
            (self.armed, self.weapon) = (kind, Some(found as Slot));
        }
        if let Some(thing) = &mut others[found] {
            (thing.holder, thing.second_timer) = (Some(Who::Player), order::TAKEN);
        }
        self.change(rules, State::Take);
        true
    }

    /// Holds the enemy that is near enough, unless they are back to back. Says whether it does.
    fn take_hold(&mut self, rules: &Rules, others: &[Option<Enemy>]) -> bool {
        if self.contact != Contact::Touching {
            return false;
        }
        self.passed = false;
        let Some(enemy) = self.other.and_then(|other| others[usize::from(other)].as_ref()) else {
            return false;
        };
        let left = self.animation & 2 != 0;
        let (state, message) = if left != (enemy.animation & 2 != 0) {
            (State::Hold, 1)
        } else if left == ((whole(enemy.place[X]) as u16) < whole(self.place[X]) as u16) {
            (State::HoldBack, 2)
        } else {
            self.message = 0;
            return false;
        };
        (self.message, self.held) = (message, self.other);
        self.change(rules, state);
        self.hold_steps = 3;
        true
    }

    /// What the buttons do while an enemy is held.
    fn hold(&mut self, rules: &Rules, pad: Pad, others: &mut [Option<Enemy>]) {
        self.speed[HEIGHT] = 0;
        let enemy = self.held.and_then(|held| others[usize::from(held)].as_mut());
        if enemy.is_some_and(|enemy| {
            let lost = enemy.struck & struck::LET_GO != 0;
            enemy.struck &= !struck::LET_GO;
            lost
        }) {
            self.held = None;
            return self.rest(rules, State::Stand);
        }
        let behind = self.state == State::HoldBack;
        if pad.pressed & button::C != 0 {
            self.orders.ask(noise::JUMP);
            self.passing_back = behind;
            return self.change(rules, if behind { State::VaultBack } else { State::Vault });
        }
        let (left, right) = (pad.held & button::LEFT != 0, pad.held & button::RIGHT != 0);
        // The left wins here.
        let away = if left { !self.left } else { right && self.left };
        if pad.pressed & button::B != 0 {
            if behind {
                self.shout(rules);
                return self.change(rules, State::Suplex);
            }
            if away {
                self.shout(rules);
                return if rules.number == BLAZE {
                    self.change(rules, State::ThrowOver);
                } else {
                    self.begin(rules, State::Throw, !self.left);
                };
            }
            let next = match self.knee {
                State::Knee1 if self.knees => State::Knee2,
                State::Knee2 if self.knees => State::Knee3,
                _ => State::Knee1,
            };
            (self.knee, self.knees) = (next, true);
            return self.change(rules, next);
        }
        if !behind {
            // The program does it, and nothing changes.
            self.change(rules, State::Hold);
        }
        if away {
            self.hold_steps = self.hold_steps.wrapping_sub(1);
            if self.hold_steps & 0x80 != 0 {
                (self.message, self.held) = (0, None);
                self.left = !self.left;
                self.rest(rules, State::Stand);
            }
        }
    }

    /// Held by an enemy, who says what comes. The messages that are not here are of other kinds of enemies.
    fn caught(&mut self, rules: &Rules, others: &mut [Option<Enemy>]) {
        self.speed[HEIGHT] = 0;
        match self.message {
            3 => self.be_caught(rules, State::CaughtBehind, others),
            5 => self.be_free(rules),
            6 => {
                self.thrown_steps = 5;
                self.change(rules, State::Thrown);
            }
            0xB => self.change(rules, State::Tossed),
            _ => self.wait_free(rules, others),
        }
    }

    /// After some steps they are free, if nothing else happens.
    fn wait_free(&mut self, rules: &Rules, others: &mut [Option<Enemy>]) {
        self.left_steps = self.left_steps.wrapping_sub(1);
        if self.left_steps == 0 {
            if let Some(enemy) = self.held.and_then(|held| others[usize::from(held)].as_mut()) {
                enemy.struck |= struck::ALONE;
            }
            self.be_free(rules);
        }
    }

    fn caught_behind(&mut self, rules: &Rules, pad: Pad, others: &mut [Option<Enemy>]) {
        /// Blaze has an animation for this, and its steps, that no state has.
        const BLAZE_THROWS: (u8, u8) = (0x80, 0xF);
        self.speed[HEIGHT] = 0;
        match self.message {
            2 => return self.be_caught(rules, State::Caught, others),
            5 => return self.be_free(rules),
            0xB => return self.change(rules, State::Tossed),
            _ => {}
        }
        if let Some(steps) = self.chance {
            self.chance = Some(steps.wrapping_sub(1)).filter(|steps| *steps != 0);
            if self.chance.is_some() && pad.pressed & button::B != 0 {
                if let Some(enemy) = self.held.and_then(|held| others[usize::from(held)].as_mut()) {
                    enemy.struck |= struck::THROWN;
                }
                self.change(rules, State::ThrowBack);
                if rules.number == BLAZE {
                    self.animation = self.animation & 2 | BLAZE_THROWS.0;
                    self.list = BLAZE_THROWS.1;
                    self.left_steps = rules.duration(self.list, self.frame);
                }
                self.chance = None;
            }
        }
        if pad.pressed & button::C != 0 {
            self.orders.ask(noise::JUMP);
            return self.change(rules, State::Kick);
        }
        self.wait_free(rules, others);
    }

    /// What they lose when they reach the floor is known from now on.
    fn owe(&mut self, others: &[Option<Enemy>]) {
        if self.owed.unwrap_or(0) == 0 {
            // The program clears more than it needs to.
            (self.safe, self.passed) = (None, false);
        }
        if self.owed.is_none() {
            let enemy = self.held.and_then(|held| others[usize::from(held)].as_ref());
            self.owed = enemy.map(|enemy| enemy.strength).filter(|strength| *strength != 0);
        }
    }

    /// An enemy lifts them, and says when they fall.
    fn be_tossed(&mut self, rules: &Rules, others: &[Option<Enemy>]) {
        self.owe(others);
        if self.message == 5 {
            return self.rest(rules, State::Stand);
        }
        if core::mem::take(&mut self.let_go) {
            self.hurt = true;
            self.change(rules, State::Knocked);
            (self.held, self.bounces, self.can_land) = (None, 0, true);
            self.speed[HEIGHT] = -5 * ONE;
            self.speed[X] = if self.animation & 2 != 0 { -0x3_8000 } else { 0x3_8000 };
        }
    }

    /// An enemy throws them over it.
    fn be_thrown(&mut self, rules: &Rules, others: &[Option<Enemy>]) {
        self.owe(others);
        self.thrown_steps = self.thrown_steps.wrapping_sub(1);
        if self.thrown_steps != 0 {
            return;
        }
        if self.frame != 2 {
            self.thrown_steps = 3;
            self.frame += 1;
            return;
        }
        let x = whole(self.place[X]) + if self.left { -32 } else { 32 };
        set_whole(&mut self.place[X], x);
        self.hurt = true;
        self.change(rules, State::Knocked);
        (self.held, self.bounces, self.can_land) = (None, 0, true);
        self.speed[HEIGHT] = -3 * ONE;
        self.speed[X] = if self.speed[X] < 0 { 0x3_8000 } else { -0x3_8000 };
    }

    /// Over the enemy that is held.
    fn vault(&mut self, rules: &Rules, around: &Around) {
        const LAST: u8 = 6;
        /// The floor of the lift is at another height around it.
        const LIFT: u16 = 96;
        let changed = self.advance(rules);
        if self.frame == 3 {
            let [x, depth, height] = self.place.map(whole);
            let level = around.ground.at(x + if self.left { -48 } else { 48 }, depth, height).1;
            if changed && self.is_blocked(around.obstacles) || level == LIFT || level == 0 {
                // The program exchanges them.
                let other =
                    if self.state == State::Vault { State::VaultBack } else { State::Vault };
                self.begin(rules, other, !self.left);
                self.frame = 3;
            }
        }
        if self.frame != LAST {
            return;
        }
        if core::mem::replace(&mut self.passed, true) {
            // It is let go after passing twice.
            self.left = !self.left;
            self.rest(rules, State::Land);
            self.message = 0;
        } else {
            let state = if self.state == State::Vault { State::HoldBack } else { State::Hold };
            self.begin(rules, state, !self.left);
        }
        self.orders.ask(noise::LAND);
    }

    /// Whether there is something where they would come down.
    fn is_blocked(&self, obstacles: &[Obstacle]) -> bool {
        let [x, depth, _] = self.place.map(whole);
        obstacles.iter().any(|obstacle| {
            // As the program has it: only what is behind.
            let behind = (x as u16) < obstacle.x as u16;
            (if self.left { !behind } else { behind })
                && obstacle.x - 24 <= x + 8
                && obstacle.x + 24 >= x - 8
                && obstacle.depth - 10 <= depth + 12
                && obstacle.depth + 10 >= depth - 12
        })
    }

    /// The enemy that is held says where the player is during some animations.
    fn follow_held(&mut self, rules: &Rules, others: &[Option<Enemy>]) {
        let Some(enemy) = self.held.and_then(|held| others[usize::from(held)].as_ref()) else {
            return;
        };
        let path = match (self.animation & !3, self.passing_back) {
            (OVER_ENEMY, back) if enemy::ends_round(enemy.kind) => {
                let list = match enemy.kind {
                    strongman::KIND => 2,
                    boss::KIND => 1,
                    _ => 0,
                };
                &rules.over_boss[list][usize::from(back)]
            }
            (OVER_ENEMY, back) => &rules.over[usize::from(back)],
            (THROWN, _) => &rules.thrown,
            _ => return,
        };
        let [x, up] = path.get(usize::from(self.frame)).copied().unwrap_or_default().map(i16::from);
        let x = if self.animation & 2 != 0 { -x } else { x };
        set_whole(&mut self.place[X], whole(enemy.place[X]) + x);
        set_whole(&mut self.place[HEIGHT], whole(enemy.place[HEIGHT]) + up);
        set_whole(&mut self.place[DEPTH], whole(enemy.place[DEPTH]));
    }

    /// A hit goes through the air when its second frame begins.
    fn swing(&mut self, before: u8) {
        if self.frame == 1 && before != 1 {
            self.orders.ask(noise::SWING);
        }
    }

    fn shout(&mut self, rules: &Rules) {
        self.orders.ask(noise::SHOUT[usize::from(rules.number)]);
    }

    /// What is heard when a life is lost.
    pub(crate) fn cry(&mut self, rules: &Rules) {
        self.orders.ask(noise::DIE[usize::from(rules.number)]);
    }

    /// Looks to a side, without beginning the animation again.
    pub(crate) fn face(&mut self, left: bool) {
        self.left = left;
        self.animation = self.animation & !2 | u8::from(left) << 1;
    }

    /// Blaze leaves the floor in her last hits.
    fn leap_back(&mut self) {
        if self.speed[HEIGHT] == 0 {
            self.speed[HEIGHT] = -7 * ONE;
            self.speed[X] = if self.left { 0x7000 } else { -0x7000 };
        }
        self.fall_attacking();
    }

    /// Begins a state on the same side.
    pub(crate) fn change(&mut self, rules: &Rules, state: State) {
        self.begin(rules, state, self.left);
    }

    fn begin(&mut self, rules: &Rules, state: State, left: bool) {
        self.begin_as_is(rules, state, left);
        // What is used with both hands has other animations to stand and walk.
        const TWO_HANDS: u8 = 4;
        let changes = matches!(self.animation & !3, STANDING_ARMED | WALKING_ARMED);
        if changes && matches!(self.armed, kind::BAT | kind::PIPE) {
            self.animation += TWO_HANDS;
        }
    }

    fn begin_as_is(&mut self, rules: &Rules, state: State, left: bool) {
        if (state, left) == (self.state, self.left) {
            return;
        }
        (self.state, self.left) = (state, left);
        self.animation = rules.places[usize::from(state as u8) + usize::from(left)];
        self.list = rules.action(self.animation).map_or(0, |action| action.duration);
        self.frame = 0;
        self.left_steps = rules.duration(self.list, 0);
        self.set_speed(rules);
        // What the state before leaves for this one.
        let keeps = rules.keeps[state as usize / 2];
        self.walked &= keeps & keeps::WALKED != 0;
        self.again &= keeps & keeps::AGAIN != 0;
        self.knees &= keeps & keeps::KNEES != 0;
        self.chance = self.chance.filter(|_| keeps & keeps::CHANCE != 0);
        if core::mem::take(&mut self.keep) && keeps & keeps::FRAME != 0 {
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

    /// Goes on with the animation. Says whether the frame has changed.
    fn advance(&mut self, rules: &Rules) -> bool {
        self.left_steps = self.left_steps.wrapping_sub(1);
        if self.left_steps == 0 {
            let count = rules.action(self.animation).map_or(0, |action| action.boxes.len());
            self.frame += 1;
            if usize::from(self.frame) >= count {
                self.frame = 0;
            }
            self.left_steps = rules.duration(self.list, self.frame);
            return true;
        }
        false
    }

    fn turn(&mut self, pad: Pad) {
        if pad.held & (button::LEFT | button::RIGHT) != 0 {
            self.face(pad.held & button::LEFT != 0);
        }
    }

    /// Changes the speed in the air.
    fn steer(&mut self, pad: Pad) {
        const MOST: i32 = 0x3_8000;
        if pad.held & button::RIGHT != 0 {
            self.face(false);
            self.speed[X] += 0x6000;
        } else if pad.held & button::LEFT != 0 {
            self.face(true);
            self.speed[X] -= 0x6000;
        } else {
            return;
        }
        self.speed[X] = self.speed[X].clamp(-MOST, MOST);
    }

    fn fall_attacking(&mut self) {
        self.speed[HEIGHT] += if self.speed[HEIGHT] < 0 { GRAVITY_UP } else { GRAVITY_ATTACKING };
    }

    fn boxes(&self, rules: &Rules) -> [Option<Volume>; 2] {
        let action = rules.action(self.animation);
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
            let Some(sides) = obstacle.stops([X, DEPTH].map(|i| whole(self.place[i]))) else {
                continue;
            };
            self.place[X] = self.place[X].wrapping_sub(self.speed[X]);
            self.place[DEPTH] = self.place[DEPTH].wrapping_sub(self.speed[DEPTH]);
            if self.speed[DEPTH] == 0 {
                let side = usize::from(obstacle.x < whole(self.place[X]));
                set_whole(&mut self.place[X], sides[side]);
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

    fn try_to_land(&mut self, pad: Pad) {
        if self.can_land && pad.pressed & button::C != 0 && pad.held & button::UP != 0 {
            (self.can_land, self.on_feet) = (false, true);
        }
    }

    /// Says whether they have bounced.
    fn meet_floor(
        &mut self,
        rules: &Rules,
        pad: Pad,
        ground: &Ground,
        others: &mut [Option<Enemy>],
    ) -> bool {
        const TALL: i16 = 64;
        let [x, depth, height] = self.place.map(whole);
        if self.speed[HEIGHT] < 0 {
            if ground.at(x, depth, height - TALL).0 != Floor::Air {
                self.place[HEIGHT] -= self.speed[HEIGHT];
                self.speed[HEIGHT] = 0;
            } else {
                self.try_to_land(pad);
            }
            return false;
        }
        let (floor, level) = ground.at(x, depth, height);
        match floor {
            Floor::Air => {
                self.try_to_land(pad);
                let falls = !matches!(
                    self.state,
                    State::Fall
                        | State::Die
                        | State::Vault
                        | State::VaultBack
                        | State::Thrown
                        | State::Tossed
                );
                if falls && self.speed[HEIGHT] == 0 {
                    if let Some(enemy) =
                        self.held.and_then(|held| others[usize::from(held)].as_mut())
                    {
                        self.message = 0;
                        self.struck |= struck::LET_GO;
                        enemy.struck |= struck::ALONE;
                    }
                    self.speed[X] = 0;
                    self.speed[HEIGHT] = 0x1_8000;
                    self.change(rules, State::Fall);
                    if core::mem::take(&mut self.armed) != 0
                        && let Some(weapon) = self.weapon.take()
                    {
                        others[usize::from(weapon)] = None;
                    }
                }
                return false;
            }
            Floor::Still => {}
            Floor::ToRight => self.place[X] += ONE,
            Floor::ToLeft => self.place[X] -= ONE,
        }
        self.returning = false;
        if level == 0 {
            self.place[X] -= 16 * ONE;
            self.place[HEIGHT] = 160 * ONE;
        } else {
            self.place[HEIGHT] = i32::from(level) << 16;
        }
        if self.speed[HEIGHT] == 0 {
            return false;
        }
        let dies = self.state == State::Die;
        if !dies {
            self.hurt &= self.state != State::Knocked;
            if self.state != State::Knocked || core::mem::take(&mut self.on_feet) {
                self.orders.ask(noise::LAND);
                (self.owed, self.speed[HEIGHT]) = (None, 0);
                self.rest(rules, State::Land);
                return false;
            }
        }
        let end = if dies { (State::Dead, 38) } else { (State::Lie, 10) };
        self.bounces += 1;
        if self.bounces == 1
            && !dies
            && let Some(damage) = self.owed.take()
        {
            self.lose(damage);
            if self.energy == 0 {
                self.die(rules, others);
                return false;
            }
        }
        self.orders.ask(noise::CRASH);
        if self.bounces < 2 {
            const BOUNCING: u8 = 0x54;
            self.animation = BOUNCING | u8::from(self.left) << 1;
            self.frame = 0;
            self.speed[HEIGHT] = -self.speed[HEIGHT] >> 1;
            return true;
        }
        self.speed[HEIGHT] = 0;
        self.down_steps = end.1;
        self.change(rules, end.0);
        false
    }

    /// The program does this after moving the camera.
    pub(crate) fn stay_inside(&mut self, around: &Around, at_edges: bool) {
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
        let start = around.camera[0] + EDGE;
        let x = whole(self.place[X]);
        if at_edges && !(start..=start + ROOM).contains(&x) {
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
pub(crate) mod tests {
    use super::*;
    use crate::boxes::Range;
    use alloc::vec;

    const NOTHING: Pad = Pad { held: 0, pressed: 0 };

    /// Every animation has 6 frames of 2 steps.
    pub(crate) fn rules(number: u8) -> Rules {
        let range = |start, length| Range { start, length };
        let body = Volume { x: range(-4, 8), depth: range(-8, 16), height: range(-50, 50) };
        let action =
            Action { duration: 0, boxes: vec![[None, Some(body)]; 6], damage: [0; FRAMES] };
        let codes = usize::from(STATES);
        let mut speeds = vec![[0, 0]; codes / 2];
        speeds[State::Walk as usize / 2] = [3 * ONE, 0];
        speeds[State::WalkUpAcross as usize / 2] = [2 * ONE, -2 * ONE];
        Rules {
            number,
            actions: vec![Some(action); usize::from(PLACES) / 2],
            // As many places as they need to tell the side.
            places: (0..STATES).map(|state| state % 2 * 2).collect(),
            keeps: vec![0xFF; codes / 2],
            messages: vec![0; codes / 2],
            ends: vec![0x11; codes / 2],
            edges: vec![0; codes / 2],
            over: [[[0; 2]; FRAMES]; 2],
            over_boss: [[[[30, -20]; FRAMES]; 2]; 3],
            thrown: [[0; 2]; FRAMES],
            // The first hit has it 30 pixels ahead and 50 up.
            sparks: core::array::from_fn(|place| (place == 4).then_some([[30, -50]; 3])),
            speeds,
            jump: -8 * ONE,
            durations: vec![[2; FRAMES]; 36],
        }
    }

    /// With the animations of those who have weapons, and a first hit that reaches 40 pixels.
    pub(crate) fn armed_rules() -> Rules {
        const ARMED: u8 = 0x28;
        const FIST: u8 = 0x10;
        let mut rules = rules(0);
        for state in State::ArmedStand as usize..=State::ArmedBackLeap as usize + 1 {
            rules.places[state] = ARMED + state as u8 % 2 * 2;
        }
        rules.places[State::Hit1 as usize] = FIST;
        let range = |start, length| Range { start, length };
        let reach = Volume { x: range(0, 40), depth: range(-8, 16), height: range(-50, 50) };
        let fist = rules.actions[usize::from(FIST) / 2].as_mut().unwrap();
        fist.damage = [1; FRAMES];
        for boxes in &mut fist.boxes {
            boxes[0] = Some(reach);
        }
        rules
    }

    pub(crate) fn fighter() -> Fighter {
        Fighter {
            state: State::Stand,
            left: false,
            place: [100 * ONE, 60 * ONE, 160 * ONE],
            speed: [0; 3],
            animation: 0,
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
            energy: ENERGY,
            contact: Contact::None,
            other: None,
            message: 0,
            behind: false,
            in_front: false,
            held: None,
            hold_steps: 0,
            knee: State::Knee1,
            knees: false,
            passed: false,
            passing_back: false,
            hurt: false,
            bounces: 0,
            owed: None,
            can_land: false,
            let_go: false,
            on_feet: false,
            chance: None,
            thrown_steps: 0,
            down_steps: 0,
            damage: 0,
            knocks: false,
            struck: 0,
            calls: 1,
            returning: false,
            armed: 0,
            weapon: None,
            shadow: false,
            lives: 3,
            score: 0,
            orders: Orders::default(),
        }
    }

    /// The first picture of a round, with nothing in it.
    pub(crate) fn around(ground: &Ground) -> Around<'_> {
        Around {
            ground,
            obstacles: &[],
            camera: [0; 2],
            steps: 0,
            easy: false,
            police: None,
            alone: false,
        }
    }

    /// Plays some steps on a flat floor. The contact is what they have found in the step before each one.
    fn play(fighter: &mut Fighter, number: u8, pads: &[Pad], contact: Contact) {
        let (rules, ground) = (rules(number), Ground::flat(Floor::Still, 160));
        for pad in pads {
            fighter.contact = contact;
            fighter.step(&rules, *pad, &around(&ground), &mut []);
        }
    }

    fn press(button: u8) -> Pad {
        Pad { held: button, pressed: button }
    }

    #[test]
    fn counts_the_lives_in_decimal() {
        assert_eq!([0, 9, 0x19, 0x99].map(one_more), [1, 0x10, 0x20, 0]);
        assert_eq!([1, 0x10, 0x20].map(one_less), [0, 9, 0x19]);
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
        let around = Around { obstacles: &obstacles, ..around(&ground) };
        let mut axel = fighter();
        for _ in 0..20 {
            axel.step(&rules, Pad { held: button::RIGHT, pressed: 0 }, &around, &mut []);
        }
        assert_eq!(axel.place[0], 112 * ONE);
    }

    #[test]
    fn falls_where_there_is_no_floor() {
        let (rules, ground) = (rules(0), Ground::flat(Floor::Air, 4096));
        let around = around(&ground);
        let mut axel = fighter();
        axel.step(&rules, NOTHING, &around, &mut []);
        assert_eq!((axel.state, axel.speed[2]), (State::Fall, 0x1_8000));
        let steps = (1..100).find(|_| {
            axel.step(&rules, NOTHING, &around, &mut []);
            axel.has_fallen()
        });
        assert_eq!(axel.speed[2], FASTEST_FALL);
        assert!(steps.is_some());
    }

    #[test]
    fn knows_the_values_of_the_program() {
        assert_eq!(State::from_code(0x07), Some((State::Walk, true)));
        assert_eq!(State::from_code(0x81), Some((State::VaultBack, true)));
        assert_eq!(State::from_code(0x78), Some((State::Caught, false)));
        assert_eq!(State::from_code(0x84), None);
    }

    #[test]
    fn comes_in_from_above_with_the_same_points() {
        let mut lost = Fighter { score: 1200, lives: 2, energy: 0, armed: 8, ..fighter() };
        lost.come_in(&rules(0), 500);
        assert_eq!((lost.score, lost.lives, lost.energy, lost.armed), (1200, 2, ENERGY, 0));
        assert_eq!(lost.place.map(whole), [500, 64, 0]);
        assert_eq!((lost.state, lost.returning, lost.safe), (State::Fall, true, Some(48)));
        // Lives are decimal.
        lost.lives = 9;
        lost.gain_life();
        assert_eq!(lost.lives, 0x10);
        lost.lose_life();
        assert_eq!(lost.lives, 9);
    }

    /// The spark that a first hit leaves on somebody at this place.
    fn spark(left: bool, x: i32) -> Option<[i16; 3]> {
        let hitting =
            Fighter { left, animation: 0x10 + 2 * u8::from(left), other: Some(0), ..fighter() };
        let mut others = [None; crate::world::OBJECTS];
        others[0] = Some(crate::enemy::tests::enemy(x));
        hitting.spark(&armed_rules(), &mut others);
        let mut found = others.iter().flatten().filter(|other| other.kind == thing::kind::SPARK);
        found.next().map(|spark| spark.place.map(whole))
    }

    #[test]
    fn a_hit_shines_ahead_only_when_looking_to_the_right() {
        assert_eq!(spark(false, 130), Some([130, 60, 110]));
        assert_eq!(spark(true, 70), Some([70, 60, 110]));
        assert_eq!(spark(false, 70), None);
        assert_eq!(spark(true, 130), Some([70, 60, 110]));
    }

    #[test]
    fn some_rounds_do_not_cover_them() {
        let mut ground = Ground::flat(Floor::Air, 0x1000);
        let mut falling = fighter();
        let mut in_round = |round, on_feet| {
            ground.round = round;
            falling.on_feet = on_feet;
            falling.go_in_front(&ground);
            falling.in_front
        };
        assert_eq!(
            [0, 3, 4, 5, 6].map(|round| in_round(round, false)),
            [false, true, true, false, true]
        );
        assert!(!in_round(6, true));
    }
}
