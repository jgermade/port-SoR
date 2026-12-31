//! What an enemy does in each step of the first game.
//!
//! Those of the first seven kinds, and the things that they and the player use. In the program an enemy is an object of 128 bytes, and the table at
//! `$00B236` says what each kind does. They choose with random numbers and with the count of steps.

mod armed;
pub mod beach;
pub mod boss;
pub mod bridge;
pub mod clawed;
pub mod factory;
pub mod fiery;
mod holder;
mod juggler;
mod leaper;
pub mod lift;
pub mod shutter;
pub mod strongman;
pub mod thing;
mod thrower;
pub mod trio;
pub mod twins;
mod whipper;

use crate::{
    DataError,
    boxes::{BoxNumber, Owner, Volume},
    ground::Floor,
    orders::{Orders, noise},
    player::{Around, Contact, Fighter, ONE, Placed, Slot, set_whole, whole},
    police,
    rom::Rom,
    sprite::Animation,
    stage::{FACTORY, LIFT, Looks, Stage},
};
use alloc::vec::Vec;

/// The kinds of enemies that are here.
pub mod kind {
    /// It has a knife.
    pub const KNIFER: u8 = 0x20;
    /// It holds the player from behind, so that others hit them.
    pub const HOLDER: u8 = 0x21;
    /// The first one of the game.
    pub const COMMON: u8 = 0x22;
    /// It has a bat, or a pipe.
    pub const BATTER: u8 = 0x23;
    /// It slides along the floor, and throws the player.
    pub const THROWER: u8 = 0x24;
    /// It jumps, and kicks from far.
    pub const LEAPER: u8 = 0x25;
    /// It has a whip.
    pub const WHIPPER: u8 = 0x26;
    /// It juggles with axes, and throws them.
    pub const JUGGLER: u8 = 0x27;
    /// One of them.
    pub const AXE: u8 = 0x28;
    /// Three that attack together, as those of [`LEAPER`].
    pub const TRIO: u8 = 0x2A;
}
/// The tables with the animations of each kind, from the kind `$20` on.
const ANIMATIONS: u32 = 0x2_7032;
const FIRST_KIND: u8 = 0x20;
const LAST_KIND: u8 = 0x28;
/// By kind and color: the energy, and how much it hurts.
const ENERGIES: u32 = 0x2_6FCE;
/// By kind and color: the points that it gives.
const POINTS: u32 = 0x2_7010;
/// Where they stop from the player.
const DISTANCES: u32 = 0x9484;
/// The kinds that these tables have.
const ALL_KINDS: usize = 11;
/// How much each direction advances across and along, in 1/65536.
const DIRECTIONS: u32 = 0x2_705E;
/// The state that an enemy decides, by behavior. Some kinds have such a table.
const DECISIONS: [(u8, u32); 5] = [
    (kind::KNIFER, 0xD6BC),
    (kind::COMMON, 0xDDDA),
    (kind::LEAPER, 0xE94A),
    (kind::WHIPPER, 0xF0F6),
    (kind::JUGGLER, 0xF2DE),
];
/// Steps that they walk along, and how: speed and steps of each frame.
const WANDER_STEPS: u32 = 0x1_033A;
const WANDER: u32 = 0xDD68;
/// Places around the player.
const CIRCLE_GOALS: u32 = 0x1_031A;
/// For how long they go there, how, and what they do then: most of them, and who has axes.
const CIRCLES: [[u32; 3]; 2] = [[WANDER_STEPS, 0x1_0342, 0x1_0352], [0x1_02F2, 0x1_02FA, 0x1_030A]];
/// Steps that they look at the player.
const WATCH_STEPS: u32 = 0xE322;
/// Where an enemy that is thrown goes, by player and frame: `$99` ends each list.
const THROWN_OVER: u32 = 0xA3E8;
const THROWN_BACK: u32 = 0xA416;
const THROWN_OFF: u32 = 0xA400;
const PATH: usize = 12;
const PATH_END: u8 = 0x99;

/// Bits of [`Enemy::struck`], and of the same thing of a player.
pub mod struck {
    /// By something that knocks down.
    pub const DOWN: u8 = 1;
    /// Whoever holds this one has to let go.
    pub const LET_GO: u8 = 2;
    /// Whoever held this one is not there.
    pub const ALONE: u8 = 4;
    /// Whoever was held throws this one.
    pub const THROWN: u8 = 8;
}

/// Who touched somebody.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    /// A player: 0 or 1.
    Player(u8),
    /// Another object.
    Other(Slot),
}

/// What an enemy is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    /// Waiting to be in the picture.
    Arrive,
    /// Choosing what to do. Some kinds go to the player meanwhile.
    Decide,
    /// Hit.
    Hurt,
    /// Thrown, or knocked down.
    Down,
    /// Standing while the police comes.
    Stop,
    /// Held by the player.
    Held,
    /// Without energy.
    Die,
    /// Walking up and down, and to a side.
    Wander,
    /// Waiting to be at the depth of the player.
    Wait,
    /// Going to the player.
    Approach,
    /// Hitting.
    Hit,
    /// Going to some place around the player.
    Circle,
    /// Looking at the player.
    Watch,
    /// Going near the player, to circle or watch.
    Stalk,
    /// Waiting at the other side of the picture.
    KeepAway,
    /// Running to the player.
    Charge,
    /// Going to a place around the player, while the axes go round.
    Surround,
    /// Hitting three times.
    Flurry,
    /// Waiting until the player is near.
    Ambush,
    /// Waiting for the player to look to the other side.
    Lurk,
    /// Going to the back of the player.
    Sneak,
    /// Holding the player from behind.
    Grip,
    /// Going around the player: along the street, and then across it.
    Detour,
    /// Stopping before going to the player.
    Pause,
    /// Going to the player to throw them.
    Reach,
    /// Sliding along the floor.
    Slide,
    /// Throwing the player.
    Throw,
    /// Looking at the player, who is on the floor.
    Gloat,
    /// Jumping into the street.
    Enter,
    /// Thrown, or knocked down, after choosing whether it lands on its feet.
    Fall,
    /// Turning in the air to land on its feet.
    Flip,
    /// Going near the player, to look at them.
    ComeNear,
    /// Staying at its distance from the player.
    Face,
    /// Going to the depth of the player.
    Sidestep,
    /// Hitting with the hands.
    Punch,
    /// Jumping to the player with a kick.
    Kick,
    /// Jumping away.
    LeapBack,
    /// Hitting after a short jump.
    Hop,
    /// Going straight to the player.
    Follow,
    /// Running at the player, and back.
    Retreat,
    /// Hitting with the whip.
    Whip,
    /// Hit, after choosing not to beg.
    Reel,
    /// Begging on the floor.
    Beg,
    /// A piece of a shutter that has just been put there.
    Shut,
    /// A piece of a shutter that goes up when the first one says it.
    RollUp,
    /// The first one of a shutter, waiting for the player.
    LookOut,
    /// What is left of a shutter.
    Open,
    /// Behind a shutter, until the player comes.
    BreakIn,
    /// Going near the player with a weapon.
    ComeArmed,
    /// Running past the player with a knife ahead.
    RunPast,
    /// Throwing the knife.
    ThrowWeapon,
    /// A thing that has just been put there. See [`thing`].
    Appear,
    /// The arrow begins to blink.
    Show,
    /// The arrow is there.
    Shown,
    /// The arrow is not there.
    Hidden,
    /// The arrow has blinked, and waits.
    Rest,
    /// On the floor.
    Lie,
    /// Falling.
    Drop,
    /// Thrown.
    Fly,
    /// In the hands of somebody.
    Carried,
    /// About to vanish.
    Blink,
    /// Falling after hitting a wall.
    Bounce,
    /// Nothing is left of it.
    Vanish,
    /// Pepper that has reached the floor.
    Burst,
    /// The first puff of its cloud.
    FirstPuff,
    /// Another puff.
    Puff,
    /// Broken.
    Break,
    /// On the floor after falling, or without energy. For [`boss`].
    Sprawl,
    /// Thrown over the player.
    Overturned,
    /// Lifted from behind, and thrown on its head.
    Lifted,
    /// Thrown to the front.
    Rolled,
    /// In a cloud of pepper.
    Choke,
    /// The boomerang comes back.
    ComeBack,
    /// Not an enemy: what waits for the fire. See [`crate::police`].
    Police,
    /// The car of the police, and what comes out of it.
    Drive,
    /// The fire of the police.
    Burn,
    /// Something that is not here. Others touch it, but it does not act.
    Foreign,
}

impl Doing {
    /// The values that all the kinds share.
    const SHARED: [(u8, Self); 8] = [
        (0, Self::Arrive),
        (1, Self::Decide),
        (2, Self::Hurt),
        (3, Self::Down),
        (4, Self::Stop),
        (5, Self::Held),
        (6, Self::Die),
        (7, Self::Wander),
    ];

    /// The values of each kind.
    fn own(kind: u8) -> &'static [(u8, Self)] {
        match kind {
            kind::KNIFER => &[
                (8, Self::Wait),
                (9, Self::Approach),
                (0xA, Self::ThrowWeapon),
                (0xB, Self::Fall),
                (0xC, Self::RunPast),
                (0xD, Self::ComeArmed),
            ],
            kind::BATTER => &[
                (8, Self::Wait),
                (9, Self::Hit),
                (0xA, Self::ComeArmed),
                (0xB, Self::Fall),
                (0xC, Self::Charge),
            ],
            kind::HOLDER => &[
                (8, Self::Sneak),
                (9, Self::Grip),
                (0xA, Self::Hit),
                (0xB, Self::Approach),
                (0xC, Self::Lurk),
            ],
            kind::COMMON => &[
                (8, Self::Wait),
                (9, Self::Approach),
                (0xA, Self::Hit),
                (0xB, Self::Circle),
                (0xC, Self::Watch),
                (0xE, Self::Stalk),
                (0xF, Self::KeepAway),
                (0x10, Self::Charge),
                (0x11, Self::Flurry),
                (0x12, Self::Ambush),
                (0x13, Self::BreakIn),
            ],
            kind::THROWER => &[
                (8, Self::Pause),
                (9, Self::Reach),
                (0xA, Self::Detour),
                (0xB, Self::Slide),
                (0xC, Self::Throw),
                (0xD, Self::Gloat),
            ],
            kind::LEAPER => &[
                (8, Self::Face),
                (9, Self::Sidestep),
                (0xA, Self::Punch),
                (0xB, Self::Kick),
                (0xC, Self::LeapBack),
                (0xD, Self::Hop),
                (0xE, Self::Follow),
                (0xF, Self::Retreat),
                (0x10, Self::Flip),
                (0x11, Self::ComeNear),
                (0x12, Self::Fall),
                (0x13, Self::Enter),
            ],
            kind::WHIPPER => &[
                (8, Self::Whip),
                (9, Self::Approach),
                (0xA, Self::BreakIn),
                (0xB, Self::Reel),
                (0xC, Self::Beg),
            ],
            kind::JUGGLER => juggler::DOINGS,
            kind::AXE => juggler::DOINGS_OF_AXES,
            kind::TRIO => trio::DOINGS,
            shutter::KIND => shutter::DOINGS,
            kind if boss::is_here(kind) => boss::own(kind),
            kind if strongman::is_here(kind) => strongman::own(kind),
            kind => thing::own(kind),
        }
    }

    /// What a value of the program is for a kind of enemy. All is foreign for the kinds that are not here.
    pub fn from_code(kind: u8, code: u8) -> Self {
        let own = Self::own(kind);
        let mut all = own.iter().chain(
            if own.is_empty() || !(FIRST_KIND..kind::AXE).contains(&kind) && kind != kind::TRIO {
                &[][..]
            } else {
                &Self::SHARED
            },
        );
        all.find(|(value, _)| *value == code).map_or(Self::Foreign, |(_, doing)| *doing)
    }
}

/// An animation: steps of each frame, and for each frame its boxes, unless it has no pictures.
type Action = (u8, Vec<Option<[u8; 2]>>);

/// What the ROM says about the enemies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    /// Where the animations of each kind are, from [`FIRST_KIND`] on.
    tables: Vec<u32>,
    /// By kind, from [`FIRST_KIND`] on.
    actions: Vec<Vec<Option<Action>>>,
    things: thing::Things,
    boss: boss::Tables,
    strongman: strongman::Tables,
    juggler: juggler::Tables,
    beach: beach::Tables,
    factory: factory::Tables,
    pub(crate) police: police::Tables,
    pub(crate) looks: Looks,
    energies: [[[u8; 3]; 2]; ALL_KINDS],
    given: [[u8; 3]; ALL_KINDS],
    distances: [u8; 16],
    /// By kind.
    of_things: Vec<(u8, Vec<Option<Action>>)>,
    boxes: Vec<Option<Volume>>,
    /// The twins have those of the players.
    boxes_of_twins: Vec<Option<Volume>>,
    directions: Vec<[u16; 2]>,
    /// The state, and what it has already done.
    decisions: [(u8, [[u8; 2]; 6]); 5],
    wander_steps: [u8; 8],
    /// Speed in 1/256 of a pixel, and steps of each frame.
    wander: [(u16, [u8; 2]); 4],
    circle_goals: [[i8; 2]; 16],
    circles: [Circling; 2],
    watch_steps: [u8; 4],
    leaps: [i8; 4],
    thrown_over: [[[u8; 3]; PATH]; 3],
    thrown_back: [[[u8; 3]; PATH]; 3],
    /// When the player throws the one who was holding them.
    thrown_off: [[[u8; 3]; PATH]; 3],
}

/// How an enemy goes to a place around the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Circling {
    steps: [u8; 8],
    paces: [(u16, [u8; 2]); 4],
    /// What it does then, as the program has it.
    next: [u8; 8],
}

impl Rules {
    /// Reads those of all the kinds that are here.
    pub fn read(rom: &Rom) -> Result<Self, DataError> {
        let byte = |address| rom.u8(address).ok_or(DataError { address });
        let word = |address| rom.u16(address).ok_or(DataError { address });
        let action = |table: u32, place: u16| {
            if word(table + 2 * u32::from(place))? == 0 {
                return Ok(None);
            }
            let animation = Animation::read(rom, table, 2 * place, false)?;
            let boxes = animation.frames.iter();
            let boxes = boxes.map(|f| (!f.pieces.is_empty()).then_some([f.attack.0, f.body.0]));
            Ok(Some((animation.duration, boxes.collect())))
        };
        // The first animation goes after the table.
        let all_actions = |table| {
            (0..word(table)? / 2).map(|place| action(table, place)).collect::<Result<Vec<_>, _>>()
        };
        let actions = |kind: u8| {
            let entry = ANIMATIONS + 4 * u32::from(kind - FIRST_KIND);
            all_actions(rom.u32(entry).ok_or(DataError { address: entry })?)
        };
        let paces = |address| {
            let mut all = [(0, [0; 2]); 4];
            for (at, pace) in (address..).step_by(4).zip(&mut all) {
                *pace = (word(at)?, word(at + 2)?.to_be_bytes());
            }
            Ok(all)
        };
        let path = |address: u32| {
            let mut all = [[[PATH_END; 3]; PATH]; 3];
            for (player, path) in (0..).zip(&mut all) {
                let start = address + u32::from(byte(address + player)?);
                for (at, moved) in (start..).step_by(3).zip(path) {
                    *moved = rom.array(at).ok_or(DataError { address: at })?;
                }
            }
            Ok(all)
        };
        // A table can end before the number 255.
        let boxes = |owner| -> Vec<_> {
            (0..=u8::MAX).map_while(|number| BoxNumber(number).read(rom, owner).ok()).collect()
        };
        let boxes_of_twins = boxes(Owner::Player);
        let boxes = boxes(Owner::Other);
        let array3 = |address| rom.array::<3>(address).ok_or(DataError { address });
        let array = |address| rom.array(address).ok_or(DataError { address });
        // Words: a state, and the bits of what it has done.
        let states = |address| {
            rom.array::<12>(address)
                .ok_or(DataError { address })
                .map(|all| core::array::from_fn::<_, 6, _>(|i| [all[2 * i], all[2 * i + 1]]))
        };
        let mut decisions = DECISIONS.map(|(kind, _)| (kind, [[0; 2]; 6]));
        for (list, (_, address)) in decisions.iter_mut().zip(DECISIONS) {
            list.1 = states(address)?;
        }
        let mut circles = [Circling::default(); 2];
        for (circle, [times, how, next]) in circles.iter_mut().zip(CIRCLES) {
            let next = rom.array::<16>(next).ok_or(DataError { address: next })?;
            *circle = Circling {
                steps: rom.array(times).ok_or(DataError { address: times })?,
                paces: paces(how)?,
                next: core::array::from_fn(|i| next[2 * i]),
            };
        }
        Ok(Self {
            tables: (FIRST_KIND..=LAST_KIND)
                .map(|kind| {
                    let address = ANIMATIONS + 4 * u32::from(kind - FIRST_KIND);
                    rom.u32(address).ok_or(DataError { address })
                })
                .collect::<Result<_, _>>()?,
            actions: (FIRST_KIND..=LAST_KIND).map(actions).collect::<Result<_, _>>()?,
            things: thing::Things::read(rom)?,
            boss: boss::Tables::read(rom)?,
            strongman: strongman::Tables::read(rom)?,
            juggler: juggler::Tables::read(rom)?,
            beach: beach::Tables::read(rom)?,
            factory: factory::Tables::read(rom)?,
            police: police::Tables::read(rom)?,
            looks: Looks::read(rom)?,
            energies: {
                let mut all = [[[0; 3]; 2]; ALL_KINDS];
                for (at, energies) in (ENERGIES..).step_by(3).zip(all.as_flattened_mut()) {
                    *energies = array3(at)?;
                }
                all
            },
            given: {
                let mut all = [[0; 3]; ALL_KINDS];
                for (at, points) in (POINTS..).step_by(3).zip(&mut all) {
                    *points = array3(at)?;
                }
                all
            },
            distances: rom.array(DISTANCES).ok_or(DataError { address: DISTANCES })?,
            of_things: thing::tables()
                .map(|(kind, table)| Ok((kind, all_actions(table)?)))
                .collect::<Result<_, _>>()?,
            boxes,
            boxes_of_twins,
            directions: (0..64)
                .map(|i| Ok([word(DIRECTIONS + 4 * i)?, word(DIRECTIONS + 4 * i + 2)?]))
                .collect::<Result<_, _>>()?,
            decisions,
            wander_steps: rom.array(WANDER_STEPS).ok_or(DataError { address: WANDER_STEPS })?,
            wander: paces(WANDER)?,
            circle_goals: {
                let all: [u8; 32] =
                    rom.array(CIRCLE_GOALS).ok_or(DataError { address: CIRCLE_GOALS })?;
                core::array::from_fn(|i| [all[2 * i] as i8, all[2 * i + 1] as i8])
            },
            circles,
            watch_steps: array(WATCH_STEPS)?,
            leaps: trio::leaps(rom)?,
            thrown_over: path(THROWN_OVER)?,
            thrown_back: path(THROWN_BACK)?,
            thrown_off: path(THROWN_OFF)?,
        })
    }

    fn action(&self, kind: u8, animation: u8) -> Option<&Action> {
        let actions = match kind.checked_sub(FIRST_KIND).filter(|_| kind <= LAST_KIND) {
            Some(place) => self.actions.get(usize::from(place))?,
            None => &self.of_things.iter().find(|(of, _)| *of == kind)?.1,
        };
        actions.get(usize::from(animation / 2))?.as_ref()
    }

    /// Where the animations of an enemy or a thing are, and what is added to its cells.
    pub(crate) fn drawing(&self, enemy: &Enemy) -> Option<(u32, u16)> {
        let kind = enemy.look();
        let table = match kind.checked_sub(FIRST_KIND).filter(|_| kind <= LAST_KIND) {
            Some(place) => *self.tables.get(usize::from(place))?,
            None => thing::tables().find(|(of, _)| *of == kind)?.1,
        };
        Some((
            table,
            if thing::has_common_cells(kind) { thing::COMMON_CELLS } else { enemy.attributes },
        ))
    }

    /// What an enemy does when it decides.
    fn decision(&self, enemy: &Enemy) -> (Doing, u8) {
        let list = self.decisions.iter().find(|(kind, _)| *kind == enemy.kind);
        let code = list.and_then(|(_, list)| list.get(usize::from(enemy.behavior & 0xF)));
        code.map_or((Doing::Foreign, 0), |[code, done]| {
            (Doing::from_code(enemy.kind, *code), *done)
        })
    }

    /// A box of a kind. The program does not look at the kind of what is thrown.
    fn volume(&self, kind: u8, number: u8) -> Option<&Volume> {
        let boxes = if kind == twins::KIND { &self.boxes_of_twins } else { &self.boxes };
        boxes.get(usize::from(number))?.as_ref()
    }
}

/// An enemy, or something that can be touched like one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Enemy {
    /// The kind of object.
    pub kind: u8,
    /// What it is doing.
    pub doing: Doing,
    /// Things that it has done since it began to do that. The meaning of each bit depends on it.
    pub done: u8,
    /// Whether it is drawn.
    pub visible: bool,
    /// Whether its frames advance by themselves.
    pub animated: bool,
    /// Place of the animation in the table of the kind. Bit 1 is the side.
    pub animation: u8,
    /// Frame of the animation.
    pub frame: u8,
    /// Steps that the frames last.
    pub steps: u8,
    /// Steps that are left for the frame.
    pub left_steps: u8,
    /// Numbers of the boxes where it hits, and where it can be hit.
    pub boxes: [u8; 2],
    /// As those of [`Fighter::place`].
    pub place: [i32; 3],
    /// How much each of them changes in a step.
    pub speed: [i32; 3],
    /// Where it was drawn, across and down, plus 128.
    pub screen: [u16; 2],
    /// Below 0 it dies.
    pub energy: i16,
    /// How much it hurts.
    pub strength: u8,
    /// Bits of [`struck`].
    pub struck: u8,
    /// Who touched it.
    pub toucher: Option<Who>,
    /// The player that it looks for.
    pub target: u8,
    /// How it chooses what to do.
    pub behavior: u8,
    /// Where it goes, along and across the street.
    pub goal: [i16; 2],
    /// How fast, in 1/256 of a pixel.
    pub pace: u16,
    /// Where it stops from the player, along and across.
    pub distance: [i16; 2],
    /// Which part of being hit or thrown.
    pub part: u8,
    /// Which way of being held.
    pub grip: u8,
    /// Steps that are left.
    pub timer: u8,
    /// Another count of steps, or whether something ended.
    pub second_timer: u8,
    /// One more, which only the kinds `$25` and `$26` have.
    pub third_timer: u8,
    /// Speed of the player along the street, as seen the last time. Only for the kind `$25`.
    pub seen_speed: i16,
    /// It blinks this number of times when it dies, and the steps of each.
    pub blinks: (u8, u8),
    /// Step in which it began to wander, and how many times it did it one after the other.
    pub wandered: (u16, u8),
    /// It stays when it is out of the picture.
    pub stays: bool,
    /// It has a shadow, because it is in the air.
    pub shadow: bool,
    /// It never has it.
    pub no_shadow: bool,
    /// It has a weapon ready.
    pub armed: bool,
    /// The weapon that it had the last time.
    pub weapon: Option<Slot>,
    /// It has cried because it dies.
    pub cried: bool,
    /// Who has this weapon, or had it.
    pub holder: Option<Who>,
    /// What touched this thing since it acted, as the program has it. See [`thing`].
    pub contact: u8,
    /// A bottle that is broken.
    pub broken: bool,
    /// What is inside something that can be broken.
    pub drop: u8,
    /// It cannot be walked through.
    pub solid: bool,
    /// How many puffs a cloud has.
    pub puffs: u8,
    /// Which of the amounts of points it gives when it goes away.
    pub points: u8,
    /// Its variant: other colors, and more energy.
    pub color: u8,
    /// Which of the distances it stops from the player, along and across.
    pub distances: u8,
    /// It is drawn behind those that have the same depth.
    pub behind: bool,
    /// It is drawn in front of the street.
    pub in_front: bool,
    /// Its place is one of the picture, and not of the street.
    pub on_screen: bool,
    /// Its colors and where its cells are, as the video chip needs them.
    pub attributes: u16,
    /// What only the enemies of the end of a round have.
    pub boss: boss::Memory,
    /// What only the one of the end of the third round has.
    pub strong: strongman::Memory,
    /// What only those that attack together have.
    pub trio: trio::Memory,
}

/// What an enemy finds when it acts.
pub(crate) struct Scene<'a> {
    pub around: &'a Around<'a>,
    /// The player that matters now: the one it looks for, unless [`Scene::turn_to`] says something else.
    pub player: &'a mut Fighter,
    /// The other one.
    pub mate: &'a mut Fighter,
    /// Which one is [`Scene::player`].
    pub seat: u8,
    /// All the objects but the one that acts.
    pub others: &'a mut [Option<Enemy>],
    pub index: Slot,
    pub thrown: &'a mut [Option<Slot>; 5],
    pub random: &'a mut u32,
    pub stage: &'a mut Stage,
    /// The scene of the police, for those who are in it.
    pub police: &'a mut Option<police::Police>,
    /// The high byte of a register that the twins do not fill.
    pub left_over: &'a mut u8,
    pub orders: &'a mut Orders,
}

impl Scene<'_> {
    /// From now on another player is the one that matters.
    fn turn_to(&mut self, seat: u8) {
        if self.seat != seat {
            core::mem::swap(&mut self.player, &mut self.mate);
            self.seat = seat;
        }
    }

    /// The same, if it is a player.
    fn turn_to_who(&mut self, who: Option<Who>) {
        if let Some(Who::Player(seat)) = who {
            self.turn_to(seat);
        }
    }

    /// One of the players. For those that are not, the one that matters.
    fn fighter(&mut self, who: Option<Who>) -> &mut Fighter {
        match who {
            Some(Who::Player(seat)) if seat != self.seat => self.mate,
            _ => self.player,
        }
    }

    /// The same, only to look.
    fn see_fighter(&self, seat: u8) -> &Fighter {
        if seat == self.seat { self.player } else { self.mate }
    }

    /// Nobody else comes, and those that are left fall, because the round is over.
    fn end_fight(&mut self) {
        const ENEMIES: usize = 32;
        for player in [&mut *self.player, &mut *self.mate].into_iter().filter(|it| it.here) {
            player.message = 5;
        }
        self.stage.wait_for_end();
        self.others.iter_mut().take(ENEMIES).flatten().for_each(Enemy::fall_dead);
    }
}

/// Whether a kind is one of the enemies at the end of a round, whose energy is seen.
pub fn ends_round(kind: u8) -> bool {
    boss::is_boss(kind) || kind == strongman::KIND
}

const X: usize = 0;
const DEPTH: usize = 1;
const HEIGHT: usize = 2;
/// Places of animations.
const STAND: u8 = 0;
const FALLING: u8 = 4;
const THROWN: u8 = 6;
const HURT: u8 = 8;
const HELD: u8 = 0x10;
const HITTING: u8 = 0x14;
/// Boxes of the attack: from how far they try it, and from how far they go on.
const NEAR: u8 = 0x12;
const REACH: u8 = 0x3E;
/// Rounds with something special, from 0 on.
const BRIDGE: u16 = 3;
const LAST: u16 = 7;
/// Under this height there is only a fall.
const BOTTOM: i16 = 252;

/// The next random number. The program does it at `$0104D8`.
pub fn random(state: &mut u32) -> u16 {
    let old = if *state == 0 { 0x2A6D_365A } else { *state };
    let mixed = old.wrapping_mul(41);
    let sum = (mixed as u16).wrapping_add((mixed >> 16) as u16);
    *state = u32::from(sum) << 16 | mixed & 0xFFFF;
    // The program leaves the sum in both places.
    sum
}

/// Changes only the pixels of a speed, as the program does.
fn negate_whole(value: &mut i32) {
    let pixels = whole(*value).wrapping_neg();
    set_whole(value, pixels);
}

/// The bit of what an enemy that stops has done if there is no player. The police leave it too.
const NOBODY: u8 = 1 << 1;

impl Enemy {
    /// An object that has done nothing yet.
    pub fn new(kind: u8, doing: Doing) -> Self {
        Self {
            kind,
            doing,
            done: 0,
            visible: true,
            animated: false,
            animation: 0,
            frame: 0,
            steps: 0,
            left_steps: 0,
            boxes: [0; 2],
            place: [0; 3],
            speed: [0; 3],
            screen: [0; 2],
            energy: 0,
            strength: 0,
            struck: 0,
            toucher: None,
            target: 0,
            behavior: 0,
            goal: [0; 2],
            pace: 0,
            distance: [0; 2],
            part: 0,
            grip: 0,
            timer: 0,
            second_timer: 0,
            third_timer: 0,
            seen_speed: 0,
            blinks: (0, 0),
            wandered: (0, 0),
            stays: false,
            shadow: false,
            no_shadow: false,
            armed: false,
            weapon: None,
            cried: false,
            holder: None,
            contact: 0,
            broken: false,
            drop: 0,
            solid: false,
            puffs: 0,
            points: 0,
            color: 0,
            distances: 0,
            behind: false,
            in_front: false,
            on_screen: false,
            attributes: 0,
            boss: boss::Memory::default(),
            strong: strongman::Memory::default(),
            trio: trio::Memory::default(),
        }
    }

    /// Whether it is an enemy, but not one of those at the end of a round.
    pub(crate) fn is_common(&self) -> bool {
        matches!(self.kind, 0x20..=0x27 | 0x2A)
    }

    /// Whether it is the second one of two that end a round together.
    pub(crate) fn is_second(&self) -> bool {
        self.boss.pair == 2 || self.kind == strongman::KIND && self.distances != 0
    }

    /// Those that were left behind come back when the picture stops.
    pub(crate) fn come_back(&mut self, around: &Around) {
        let last = around.ground.round == LAST;
        let edge = around.camera[0] + if last { 352 } else { -32 };
        let x = whole(self.place[X]);
        if !self.is_common() || if last { x < edge } else { x > edge } {
            return;
        }
        set_whole(&mut self.place[X], edge);
        set_whole(&mut self.place[DEPTH], if around.ground.round == BRIDGE { 32 } else { 96 });
        if self.animation & !2 != FALLING {
            self.go(Doing::Decide);
        }
    }

    /// Falls because a player comes back. In the last two rounds, to the left.
    pub(crate) fn fall_back(&mut self, to_left: bool) {
        const THROWN: u8 = 3;
        if !self.can_be_felled() {
            return;
        }
        (self.doing, self.done, self.part) = (Doing::from_code(self.kind, THROWN), 1, 0);
        set_whole(&mut self.speed[X], if to_left { -4 } else { 4 });
        set_whole(&mut self.speed[HEIGHT], -7);
        let side = if to_left { 0 } else { 2 };
        (self.animated, self.animation, self.frame) = (true, FALLING | side, 0);
    }

    fn can_be_felled(&self) -> bool {
        const DYING: u8 = 6;
        self.visible
            && self.attributes != 0
            && self.is_common()
            && self.doing != Doing::from_code(self.kind, DYING)
            && !self.is_coming()
    }

    /// Dies because the one of the end of the round has died.
    fn fall_dead(&mut self) {
        if self.can_be_felled() {
            self.struck |= struck::LET_GO;
            self.energy = -1;
            self.go(Doing::Down);
        }
    }

    /// Sets a bit of what it has done. Says whether it was not set.
    fn first(&mut self, bit: u8) -> bool {
        let before = self.done;
        self.done |= 1 << bit;
        before == 0 || before & 1 << bit == 0
    }

    /// Whether what struck it knocks down. It is asked once.
    fn falls(&mut self) -> bool {
        let falls = self.struck & struck::DOWN != 0;
        self.struck &= !struck::DOWN;
        falls
    }

    fn has_done(&self, bit: u8) -> bool {
        self.done & 1 << bit != 0
    }

    fn go(&mut self, doing: Doing) {
        (self.doing, self.done) = (doing, 0);
    }

    /// Whether it looks to the left.
    pub fn left(&self) -> bool {
        self.animation & 2 != 0
    }

    /// Whose animations it has.
    fn look(&self) -> u8 {
        match self.kind {
            _ if self.broken => thing::BROKEN,
            kind::TRIO => kind::LEAPER,
            kind => kind,
        }
    }

    pub(crate) fn begin(&mut self, rules: &Rules, animation: u8, left: bool) {
        self.animation = animation & !2 | u8::from(left) << 1;
        self.frame = 0;
        if let Some((steps, boxes)) = rules.action(self.look(), self.animation) {
            (self.steps, self.left_steps) = (*steps, *steps);
            if let Some(Some(boxes)) = boxes.first() {
                self.boxes = *boxes;
            }
        }
    }

    /// Begins an animation looking at the player.
    fn begin_to_player(&mut self, rules: &Rules, animation: u8, player: &Fighter) {
        self.begin(rules, animation, whole(player.place[X]) <= whole(self.place[X]));
    }

    /// Begins an animation looking at who touched it, or at who had thrown that one.
    fn begin_to_toucher(&mut self, rules: &Rules, animation: u8, scene: &Scene) {
        let x = |who| match who {
            Some(Who::Player(seat)) => whole(scene.see_fighter(seat).place[X]),
            Some(Who::Other(slot)) => scene.others[usize::from(slot)]
                .as_ref()
                .map_or(whole(self.place[X]), |other| whole(other.place[X])),
            None => 0,
        };
        let who = match self.toucher {
            Some(Who::Other(slot)) => match &scene.others[usize::from(slot)] {
                // A weapon has a holder, unless it was there.
                Some(other) if usize::from(slot) >= thing::HANDS.start => {
                    other.holder.or(self.toucher)
                }
                Some(other) => other.toucher,
                None => None,
            },
            who => who,
        };
        let left = x(who) <= whole(self.place[X]);
        self.begin(rules, animation, left);
    }

    fn set_steps(&mut self, steps: u8, left: u8) {
        (self.steps, self.left_steps) = (steps, left);
    }

    /// What the enemy does in a step. Says whether it is still there.
    pub(crate) fn act(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        scene.turn_to(self.target);
        if thing::is_thing(self.kind) {
            return self.act_as_thing(rules, scene);
        }
        if self.kind == shutter::KIND {
            return self.act_as_shutter(rules, scene);
        }
        match self.kind {
            kind if boss::is_boss(kind) => return self.act_as_boss(rules, scene),
            boss::BOOMERANG => return self.act_as_boomerang(rules, scene),
            fiery::FIRE => return self.act_as_flame(rules, scene),
            clawed::CLAWS => return self.act_as_claws(scene),
            clawed::ECHO => return self.act_as_echo(),
            strongman::KIND => return self.act_as_strongman(rules, scene),
            strongman::PAIR => return self.act_as_pair(rules, scene),
            strongman::ARMS => {
                self.act_as_arms(rules);
                return true;
            }
            _ => {}
        }
        let kind = self.kind;
        match kind {
            kind::AXE => return self.act_as_axe(rules, scene),
            kind::JUGGLER if self.juggle(rules, scene) => return true,
            kind::TRIO if self.act_as_trio(rules, scene) => return true,
            _ => {}
        }
        let armed = matches!(self.kind, kind::KNIFER | kind::BATTER);
        match self.doing {
            Doing::Arrive => self.arrive(rules, scene),
            Doing::Decide if self.kind == kind::BATTER => self.come_armed(rules, scene),
            Doing::Down if armed => {
                self.be_disarmed(scene);
                self.down(rules, scene);
            }
            Doing::Die if armed => return self.die_armed(rules, scene),
            Doing::Wait if armed => self.wait_armed(rules, scene),
            Doing::Approach if armed => self.stab(rules, scene),
            Doing::Hit if armed => self.swing(rules, scene),
            Doing::Charge if armed => self.rush(rules, scene),
            Doing::ComeArmed => self.come_armed(rules, scene),
            Doing::RunPast => self.run_past(rules, scene),
            Doing::ThrowWeapon => self.throw_knife(rules, scene),
            Doing::Decide if self.kind == kind::HOLDER => self.go_behind(rules, scene),
            Doing::Decide if self.kind == kind::THROWER => self.go_around(rules, scene),
            Doing::Decide => {
                if self.kind == kind::LEAPER || self.choose_target(scene) {
                    (self.doing, self.done) = rules.decision(self);
                }
            }
            Doing::Hurt if self.kind == kind::WHIPPER => self.suffer(rules, scene),
            Doing::Down if self.kind == kind::LEAPER => self.begin_to_fall(rules, scene),
            Doing::Approach if self.kind == kind::WHIPPER => self.come_to_whip(rules, scene),
            Doing::Hurt | Doing::Reel => self.hurt(rules, scene),
            Doing::Down | Doing::Fall => self.down(rules, scene),
            Doing::Stop => self.stop(rules, scene),
            Doing::Held => self.held(rules, scene),
            Doing::Die => return self.die(rules, scene),
            Doing::Wander => self.wander(rules, scene),
            Doing::Wait => self.wait(rules, scene),
            Doing::Approach => self.approach(rules, scene),
            Doing::Hit => self.strike(rules, scene),
            Doing::Circle => self.circle(rules, scene),
            Doing::Watch => self.watch(rules, scene),
            Doing::Stalk => self.stalk(rules, scene),
            Doing::KeepAway => self.keep_away(rules, scene),
            Doing::Charge => self.charge(rules, scene),
            Doing::Flurry => self.flurry(rules, scene),
            Doing::Ambush => {
                if self.first(0) {
                    self.animated = false;
                    self.begin_to_player(rules, FALLING, scene.player);
                    (self.frame, self.timer) = (3, 128);
                }
                self.choose_target(scene);
                self.timer = self.timer.wrapping_sub(1);
                let far = self.distance_along(scene.player);
                if self.timer == 0 || far < 80 {
                    self.go(Doing::Decide);
                    self.behavior = 0;
                }
            }
            Doing::Police => return police::act(self, scene),
            Doing::Drive => return police::drive(self, rules, scene),
            Doing::Burn => return police::burn(self, rules, scene),
            Doing::Lurk => self.lurk(rules, scene),
            Doing::Sneak => self.sneak(rules, scene),
            Doing::Grip => self.grip(rules, scene),
            Doing::Detour => self.detour(rules, scene),
            Doing::Pause => self.pause(rules, scene),
            Doing::Reach => self.reach(rules, scene),
            Doing::Slide => self.slide(rules, scene),
            Doing::Throw => self.throw(rules, scene),
            Doing::Gloat => self.gloat(rules, scene),
            Doing::Enter => self.enter(rules, scene),
            Doing::Flip => self.flip(rules, scene),
            Doing::ComeNear => self.come_near(rules, scene),
            Doing::Face => self.face(rules, scene),
            Doing::Sidestep => self.sidestep(rules, scene),
            Doing::Punch => self.punch(rules, scene),
            Doing::Kick => self.kick(rules, scene),
            Doing::LeapBack => self.leap_back(rules, scene),
            Doing::Hop => self.hop(rules, scene),
            Doing::Follow => self.follow_player(rules, scene),
            Doing::Retreat => self.retreat(rules, scene),
            Doing::Whip => self.whip(rules, scene),
            Doing::Beg => self.beg(rules, scene),
            Doing::BreakIn => self.break_in(rules, scene),
            _ => {}
        }
        true
    }

    /// Waiting to be in the picture, or to be left behind by it.
    fn arrive(&mut self, rules: &Rules, scene: &mut Scene) {
        const BEHIND: u8 = 0x80;
        self.visible = false;
        self.locate(scene.around);
        let camera = scene.around.camera[0];
        let x = whole(self.place[X]);
        let near = (0x70..0x1D0).contains(&self.screen[0]);
        let comes = match (scene.around.ground.round == LAST, self.behavior & BEHIND != 0) {
            (false, true) => camera as u16 >= x as u16,
            (true, false) => camera.wrapping_add(324) < x,
            _ => near,
        };
        if !comes {
            return;
        }
        (self.visible, self.behavior) = (true, self.behavior & !BEHIND);
        self.have_values_of_kind(rules, scene);
        self.begin(rules, STAND, false);
        if self.choose_target(scene) {
            self.doing = Doing::Decide;
        }
        // Some hide until the player is near.
        let hides = [(kind::COMMON, 4), (kind::LEAPER, 3), (kind::WHIPPER, 1)];
        self.visible = !hides.contains(&(self.kind, self.behavior & 15));
    }

    /// What the tables say about its kind and its color.
    fn have_values_of_kind(&mut self, rules: &Rules, scene: &Scene) {
        const HARDEST: u8 = 3;
        let place = usize::from(self.kind - FIRST_KIND);
        let color = usize::from(self.color % 3);
        let far = |place: u8| rules.distances[usize::from(place)];
        self.distance = [far(self.distances >> 4).into(), (far(self.distances & 15) as i8).into()];
        let more = if scene.stage.level == HARDEST { 4 } else { 0 };
        let [energy, strength] = rules.energies[place].map(|all| all[color] + more);
        (self.energy, self.strength) = (energy.into(), strength);
        self.points = rules.given[place][color];
        self.attributes = scene.stage.attributes(&rules.looks, self.kind, self.color);
    }

    /// Where it is in the picture.
    fn locate(&mut self, around: &Around) {
        const ORIGIN: i16 = 128;
        let [x, depth, height] = self.place.map(whole);
        self.screen = [
            x.wrapping_add(ORIGIN).wrapping_sub(around.camera[0]) as u16,
            (depth >> 1).wrapping_add(height).wrapping_add(ORIGIN).wrapping_sub(around.camera[1])
                as u16,
        ];
    }

    /// Waiting for the fire of the police. Those that it does not touch look at the player for a while.
    /// Waits for the police, for the pepper, or until there is some player.
    fn stop(&mut self, rules: &Rules, scene: &mut Scene) {
        const SURPRISED: u8 = 0xC;
        if scene.around.police.is_none() {
            if self.done & NOBODY != 0 {
                if self.first(0) {
                    self.animated = false;
                }
                if [0, 1].iter().any(|seat| scene.see_fighter(*seat).counted) {
                    self.go(Doing::Decide);
                }
                return;
            }
            if self.first(0) {
                self.animated = true;
                self.begin_to_player(rules, SURPRISED, scene.player);
                self.timer = 160;
            }
            if self.is_touched(rules, scene).is_some() {
                self.timer = self.timer.wrapping_sub(1);
                if self.timer == 0 {
                    self.go(Doing::Decide);
                }
            }
            return;
        }
        if self.first(0) {
            let falls = !self.first(1);
            if falls || self.floor(scene.around, [0; 3]).0 == Floor::Air {
                if !falls {
                    self.animated = false;
                    self.begin_to_player(rules, FALLING, scene.player);
                    self.frame = 1;
                }
                if !self.fall(scene) {
                    self.done &= !1;
                    return;
                }
            }
        }
        let steps = match self.part {
            0 => 10,
            2 => 8,
            _ => {
                if self.first(2) {
                    self.animated = false;
                    (self.animation, self.frame) = (FALLING, 3);
                }
                return;
            }
        };
        if self.first(2) {
            self.second_timer = steps;
            self.animated = self.part == 2;
            if self.animated {
                self.begin_to_player(rules, STAND, scene.player);
                self.set_steps(3, 3);
            } else {
                self.begin_to_player(rules, HELD, scene.player);
                self.frame = 2;
            }
        }
        // They look to both sides.
        self.second_timer = self.second_timer.wrapping_sub(1);
        if self.second_timer == 0 {
            self.second_timer = steps;
            self.animation ^= 2;
        }
    }

    /// Going to the player, and hitting if near enough.
    fn approach(&mut self, rules: &Rules, scene: &mut Scene) {
        const SLOW: u8 = 0x20;
        if self.first(0) {
            self.begin_to_player(rules, STAND, scene.player);
            self.animated = true;
            self.set_steps(3, 1);
            self.timer = 48;
            self.pace = if self.behavior & SLOW != 0 { 0x300 } else { 0x480 };
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            return self.go(Doing::Decide);
        }
        self.goal[1] = whole(scene.player.place[DEPTH]);
        self.stop_beside(scene.player, 32);
        if self.head_for_goal(rules, scene.around) {
            return self.go(Doing::Wander);
        }
        self.walk(scene);
        self.hit_if_near(rules, scene.player);
    }

    fn strike(&mut self, rules: &Rules, scene: &mut Scene) {
        const FAST: u8 = 2;
        const LAST_HIT: u8 = 7;
        const END: u8 = 9;
        if self.first(0) {
            if self.is_far() {
                return;
            }
            self.animated = true;
            self.begin_to_player(rules, HITTING, scene.player);
            if self.has_done(FAST) {
                self.set_steps(4, 4);
            }
        }
        match self.is_touched(rules, scene) {
            None => return,
            Some(true) if self.frame >= LAST_HIT => {
                // This one knocks down.
                scene.fighter(self.toucher).message = 1;
                return;
            }
            Some(false) if !self.has_done(1) && self.frame == LAST_HIT - 1 => {
                self.done |= 1 << 1;
                if !self.reaches(rules, REACH + u8::from(self.left()), scene.player) {
                    return self.go(Doing::Decide);
                }
            }
            _ => {}
        }
        if self.frame == END {
            self.go(Doing::Decide);
        }
    }

    fn circle(&mut self, rules: &Rules, scene: &mut Scene) {
        let juggles = self.kind == juggler::KIND;
        let circle = &rules.circles[usize::from(juggles)];
        if self.first(0) {
            self.animated = true;
            self.begin_to_player(rules, STAND, scene.player);
            self.frame = 1;
            let chosen = usize::from(random(scene.random) & 15);
            self.timer = circle.steps[usize::from(scene.around.steps as u8 & 7)];
            self.go_beside(scene.player);
            let [x, depth] = rules.circle_goals[chosen].map(i16::from);
            self.goal = [self.goal[0].wrapping_add(x), self.goal[1].wrapping_add(depth)];
            let (pace, [steps, left]) = circle.paces[usize::from(whole(self.place[X]) as u8 & 3)];
            self.pace = pace;
            self.set_steps(steps, left);
            self.head_for_goal(rules, scene.around);
        }
        if self.is_touched(rules, scene).is_none()
            || !juggles && self.hit_if_near(rules, scene.player)
        {
            return;
        }
        if self.frame != 1 {
            self.done |= 1 << 3;
        } else if self.has_done(3) {
            let next = circle.next[usize::from(scene.around.steps as u8 & 7)];
            return self.go(Doing::from_code(self.kind, next));
        }
        self.walk(scene);
    }

    fn watch(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.begin_to_player(rules, STAND, scene.player);
            (self.frame, self.animated) = (1, false);
            self.timer = rules.watch_steps[usize::from(scene.around.steps as u8 & 3)];
        }
        if self.is_touched(rules, scene).is_none() || self.react_if_near(rules, scene.player) {
            return;
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            self.go(Doing::Circle);
        }
    }

    fn wait(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            if self.is_far() {
                return;
            }
            self.begin_to_player(rules, STAND, scene.player);
            (self.frame, self.timer, self.animated) = (1, 16, false);
        }
        if self.is_touched(rules, scene).is_none()
            || self.react_if_near(rules, scene.player)
            || !self.is_on_floor(scene)
        {
            return;
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            let far =
                i32::from(whole(scene.player.place[DEPTH])) - i32::from(whole(self.place[DEPTH]));
            self.go(if (-31..=32).contains(&far) { Doing::Approach } else { Doing::Decide });
        }
    }

    fn stalk(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            if !self.choose_target(scene) {
                return;
            }
            (self.timer, self.pace, self.animated) = (80, 0x280, true);
            self.begin_to_player(rules, STAND, scene.player);
            (self.frame, self.left_steps) = (1, 1);
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            return self.go(Doing::Watch);
        }
        self.go_beside(scene.player);
        if self.head_for_goal(rules, scene.around) {
            self.go(Doing::Circle);
        } else {
            self.walk(scene);
        }
    }

    fn keep_away(&mut self, rules: &Rules, scene: &mut Scene) {
        use crate::player::State;
        const FAST: u8 = 2;
        if self.first(0) {
            if !self.choose_target(scene) {
                return;
            }
            self.animated = true;
            self.begin_to_player(rules, STAND, scene.player);
            (self.pace, self.timer) = (0x400, 96);
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        let [player, x] = [scene.player.place[X], self.place[X]].map(whole);
        self.goal = [scene.around.camera[0] + if player < x { 304 } else { 16 }, 16];
        self.look_at(scene.player);
        if !self.head_for_goal(rules, scene.around) {
            self.animated = true;
            return self.walk(scene);
        }
        (self.frame, self.left_steps) = (1, 1);
        if self.distance_along(scene.player) < 88 {
            return self.go(Doing::Wander);
        }
        if matches!(scene.player.state, State::Knocked | State::Idle | State::CaughtBehind) {
            return self.go(Doing::Charge);
        }
        self.animated = false;
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            self.go(Doing::Hit);
            self.done |= 1 << FAST;
        }
    }

    fn charge(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.animated = true;
            self.begin_to_player(rules, STAND, scene.player);
            self.set_steps(3, 1);
            (self.distance, self.pace) = ([32, 0], 0x500);
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        self.go_beside(scene.player);
        if self.head_for_goal(rules, scene.around) {
            self.go(Doing::Flurry);
        } else {
            self.walk(scene);
        }
    }

    fn flurry(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            if self.is_far() {
                return;
            }
            self.begin_to_player(rules, HITTING, scene.player);
            self.set_steps(3, 3);
            self.timer = 3;
        }
        match self.is_touched(rules, scene) {
            None => {}
            Some(true) => self.go(Doing::Decide),
            Some(false) if self.frame == 6 => {
                self.frame = 0;
                self.timer = self.timer.wrapping_sub(1);
                if self.timer == 0 {
                    self.go(Doing::Decide);
                }
            }
            _ => {}
        }
    }

    /// Up or down to an edge of the street, and then along it.
    fn wander(&mut self, rules: &Rules, scene: &mut Scene) {
        const FROM_RIGHT: u8 = 2;
        if self.first(0) {
            // Those with a weapon go on as they were.
            if !matches!(self.kind, kind::KNIFER | kind::BATTER) {
                self.begin_to_player(rules, STAND, scene.player);
            }
            self.set_steps(4, 1);
            self.animated = true;
            let [x, depth] = [X, DEPTH].map(|i| whole(scene.player.place[i]));
            self.done &= !(1 << FROM_RIGHT);
            if whole(self.place[X]) >= x {
                self.done |= 1 << FROM_RIGHT;
            }
            self.speed[X] = 0;
            let (began, times) = self.wandered;
            let speed = match times {
                0..5 => 3 * ONE,
                5..16 => 10 * ONE,
                _ => 13 * ONE,
            };
            let down = match scene.around.ground.round {
                FACTORY => true,
                LIFT => whole(self.place[X]) < 0x388,
                BRIDGE => false,
                _ if self.kind == kind::THROWER => true,
                _ => depth < 56,
            };
            self.speed[DEPTH] = if down { speed } else { -speed };
            let now = scene.around.steps;
            self.wandered = if now.wrapping_sub(began) < 7 {
                if times & 1 == 0 {
                    self.speed[DEPTH] = -self.speed[DEPTH];
                }
                (now, times.wrapping_add(1))
            } else {
                (now, 0)
            };
        }
        let stops = if self.kind == kind::THROWER {
            self.throws_or_stops(rules, scene)
        } else {
            self.is_touched(rules, scene).is_none()
        };
        if stops {
            return;
        }
        self.look_at(scene.player);
        if !self.has_done(1) {
            let depth = whole(self.place[DEPTH]);
            if if self.speed[DEPTH] < 0 { depth >= 24 } else { depth <= 88 } {
                return self.walk(scene);
            }
            self.done |= 1 << 1;
            self.timer = 0;
        }
        if self.timer == 0 {
            self.timer = rules.wander_steps[usize::from(random(scene.random) & 3)];
            let (speed, [steps, left]) = rules.wander[usize::from(random(scene.random) & 3)];
            let speed = i32::from(speed) << 8;
            self.speed[X] = if self.has_done(FROM_RIGHT) { -speed } else { speed };
            return self.set_steps(steps, left);
        }
        self.timer -= 1;
        let player = whole(scene.player.place[X]);
        let x = whole(self.place[X]);
        if if self.speed[X] < 0 { player - 80 > x } else { player + 80 <= x } {
            return self.go(Doing::Decide);
        }
        self.walk_along(scene);
    }

    fn hurt(&mut self, rules: &Rules, scene: &mut Scene) {
        use crate::player::State;
        let bent = |scene: &mut Scene, toucher: Option<Who>| match toucher {
            Some(Who::Player(seat)) => {
                let player = scene.see_fighter(seat);
                (player.state == State::Hit3).then_some(player.number + 1)
            }
            _ => None,
        };
        if self.first(0) {
            self.animated = false;
            self.begin_to_toucher(rules, HURT, scene);
            self.part = bent(scene, self.toucher).unwrap_or(0);
        }
        match self.part {
            0 => {}
            2 => return self.lifted(rules, scene),
            _ => {
                self.done |= 2;
                (self.frame, self.part, self.timer) = (2, 0, 24);
                return;
            }
        }
        let mut again = false;
        let struck = if self.first(1) {
            self.timer = 24;
            true
        } else {
            if !self.has_done(3) {
                self.frame ^= 1;
            }
            match self.touch(rules, scene) {
                Touch::None => {
                    self.done &= !(1 << 5);
                    false
                }
                Touch::Near => return self.go(Doing::Held),
                Touch::Thrown(true) => {
                    let pepper = self.toucher_kind(scene) == Some(thing::kind::PEPPER);
                    return self.go(if pepper { Doing::Stop } else { Doing::Down });
                }
                _ => true,
            }
        };
        if struck {
            again = !self.first(5);
            if !again {
                scene.orders.ask(noise::HIT);
            }
        }
        if again {
            match self.toucher {
                Some(Who::Player(_)) => {
                    scene.fighter(self.toucher).contact = Contact::None;
                }
                Some(Who::Other(slot)) => {
                    if let Some(other) = &mut scene.others[usize::from(slot)] {
                        other.contact = 0;
                    }
                }
                None => {}
            }
        } else if struck {
            self.energy = self.energy.wrapping_sub(i16::from(self.toucher_damage(scene)));
            if self.energy < 0 || self.falls() {
                return self.go(Doing::Down);
            }
            if let Some(part) = bent(scene, self.toucher) {
                self.part = part;
                self.done &= !2;
                return;
            }
            let x = whole(self.place[X]).wrapping_add(if self.left() { 2 } else { -2 });
            set_whole(&mut self.place[X], x);
            self.timer = 24;
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            self.go(Doing::Decide);
        }
    }

    /// The third hit of Adam lifts them.
    fn lifted(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(1) {
            let height = whole(self.place[HEIGHT]) - 2;
            set_whole(&mut self.place[HEIGHT], height);
            self.animated = false;
            self.begin_to_toucher(rules, FALLING, scene);
            if matches!(self.kind, kind::LEAPER | kind::TRIO) {
                self.begin_to_toucher(rules, HELD, scene);
                self.frame = 2;
            }
            set_whole(&mut self.speed[HEIGHT], if scene.around.steps & 1 != 0 { -8 } else { -11 });
        }
        let touched = match self.touch(rules, scene) {
            Touch::None => false,
            Touch::Near => return self.go(Doing::Held),
            _ => true,
        };
        if !touched {
            self.done &= !(1 << 5);
        } else if self.first(5) {
            if self.falls() {
                set_whole(&mut self.speed[HEIGHT], 1);
                self.go(Doing::Down);
                (self.done, self.part) = (1, 2);
                return;
            }
            self.done &= !(1 << 5);
        }
        if self.fall(scene) {
            (self.timer, self.part) = (12, 0);
            self.begin_to_toucher(rules, HELD, scene);
            self.frame = 2;
            self.done |= 1 << 3;
        }
    }

    fn down(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.part = 0;
            scene.orders.ask(noise::HIT);
            if self.energy < 0 {
                self.cry(scene);
            }
            set_whole(&mut self.speed[X], if self.energy < 0 { 10 } else { 7 });
            set_whole(&mut self.speed[HEIGHT], -9);
            self.animated = true;
            self.done |= 1 << 6;
            self.begin_to_toucher(rules, THROWN & !2, scene);
            if !self.left() {
                negate_whole(&mut self.speed[X]);
            }
        }
        self.go_down(rules, scene);
    }

    fn go_down(&mut self, rules: &Rules, scene: &mut Scene) {
        match self.part {
            0 => {}
            1 => {
                self.timer = self.timer.wrapping_sub(1);
                if self.timer != 0 {
                    self.fly_ahead(scene.around);
                    if !self.fall(scene) {
                        return;
                    }
                    scene.orders.ask(noise::CRASH);
                }
                self.begin_to_player(rules, FALLING, scene.player);
                self.animation ^= 2;
                (self.frame, self.part) = (2, 0);
                return;
            }
            _ => {
                if self.first(1) {
                    self.animated = false;
                    scene.orders.ask(noise::HIT);
                    self.be_thrown(scene);
                    self.begin_to_toucher(rules, FALLING, scene);
                    (self.frame, self.timer) = (1, 10);
                    set_whole(&mut self.speed[X], 10);
                    if !self.left() {
                        self.speed[X] = -self.speed[X];
                    }
                }
                self.fly_ahead(scene.around);
                self.timer = self.timer.wrapping_sub(1);
                if self.timer == 0 {
                    let less = if self.speed[X] < 0 { 2 * ONE } else { -2 * ONE };
                    self.speed[X] = self.speed[X].wrapping_add(less);
                    self.part = 0;
                }
                return;
            }
        }
        if !self.has_done(2) {
            if self.animated && self.frame == 1 {
                self.animated = false;
            }
            if self.has_done(6) && !self.has_done(3) {
                self.speed[X] -= if self.speed[X] < 0 { -0x5400 } else { 0x5400 };
            }
            self.fly(scene.around);
            if !self.fall(scene) {
                return;
            }
            self.be_carried(scene.around);
            let fallen = whole(self.speed[HEIGHT]);
            let first = self.first(3);
            if first {
                if self.energy < 0 {
                    self.cry(scene);
                }
                (self.animated, self.frame) = (false, 2);
                // It comes up less than it went down.
                if !(0..6).contains(&fallen) {
                    set_whole(&mut self.speed[HEIGHT], 6);
                    scene.orders.ask(noise::CRASH);
                }
            }
            if first || self.first(4) {
                if !first {
                    scene.orders.ask(noise::CRASH);
                }
                let up = whole(self.speed[HEIGHT]);
                let up = (up & !0xFF | i16::from((up as u8).wrapping_sub(1))).wrapping_neg();
                set_whole(&mut self.speed[HEIGHT], up);
                self.speed[X] += if self.speed[X] < 0 { 0x4000 } else { -0x4000 };
                return;
            }
            self.stop_being_thrown(scene);
            self.done |= 1 << 2;
            self.set_steps(16, 16);
            if self.energy < 0 {
                return self.go(Doing::Die);
            }
        }
        self.be_carried(scene.around);
        if !self.animated {
            if scene.around.police.is_some() {
                return;
            }
            self.left_steps = (random(scene.random) as u8 & 3) * 2 + 3;
            self.animated = true;
        }
        if self.frame == 4 {
            self.go(Doing::Decide);
        }
    }

    /// What the player who holds it says.
    fn held(&mut self, rules: &Rules, scene: &mut Scene) {
        scene.turn_to_who(self.toucher);
        let message = if scene.player.hurt { 0 } else { scene.player.message };
        match message {
            0 | 11 | 12 => {
                self.go(Doing::Decide);
                self.grip = 0;
            }
            1 | 2 => {
                self.be_put(scene.player, message);
                if self.timer != 0 {
                    self.timer -= 1;
                    let x = whole(self.place[X]) ^ 1;
                    set_whole(&mut self.place[X], x);
                }
                match self.touch_thrown(rules, scene) {
                    None if self.is_hit_by_mate(rules, scene) => {
                        if self.first(4) {
                            self.timer = 12;
                            self.lose(scene.mate.damage);
                        }
                    }
                    None => self.done &= !(1 << 4),
                    Some((slot, _)) => {
                        if self.first(4) {
                            self.timer = 12;
                            let damage = scene.others[usize::from(slot)]
                                .as_ref()
                                .map_or(0, |other| other.strength);
                            self.lose(damage);
                        }
                    }
                }
            }
            3 => {
                if self.grip != message {
                    self.grip = message;
                    scene.orders.ask(noise::HIT);
                    if self.lose(scene.player.damage) {
                        return;
                    }
                    (self.timer, self.second_timer) = (10, 0);
                    self.begin_to_toucher(rules, HURT, scene);
                    self.frame = 2;
                }
                let side = if scene.player.animation & 2 != 0 { -32 } else { 32 };
                set_whole(&mut self.place[X], whole(scene.player.place[X]) + side);
                if self.second_timer != 0 {
                    return;
                }
                self.frame ^= 1;
                self.timer = self.timer.wrapping_sub(1);
                if self.timer == 0 {
                    self.second_timer = 1;
                    self.begin_to_toucher(rules, HELD, scene);
                }
            }
            4 => {
                if scene.player.frame != 1 {
                    return;
                }
                scene.orders.ask(noise::HIT);
                self.energy = self.energy.wrapping_sub(i16::from(scene.player.damage));
                self.let_fall(0);
                set_whole(&mut self.speed[X], 3);
                self.speed[HEIGHT] = -5 * ONE;
                self.begin_to_toucher(rules, THROWN & !2, scene);
                if !self.left() {
                    negate_whole(&mut self.speed[X]);
                }
                self.frame = 2;
            }
            5 | 7 | 8 => {
                if self.grip != message {
                    self.grip = message;
                    self.begin_to_toucher(rules, HELD, scene);
                }
                let path = if message == 8 { &rules.thrown_off } else { &rules.thrown_over };
                if !self.follow(path, scene) {
                    return;
                }
                const BLAZE: u8 = 2;
                let (along, up) = match (scene.around.ground.round, scene.player.number) {
                    (LIFT, _) => (0x7_8000, -8 * ONE),
                    (_, BLAZE) => (0x9_8000, -5 * ONE),
                    _ => (0x5_8000, -6 * ONE),
                };
                self.speed[X] = if self.left() { -along } else { along };
                self.speed[HEIGHT] = up;
                self.frame = 1;
                self.energy = self.energy.wrapping_sub(4);
                self.timer = 7;
                self.be_thrown(scene);
                self.let_fall(1);
            }
            6 => {
                if self.grip != message {
                    self.be_put(scene.player, message);
                    self.timer = 8;
                }
                if !self.has_done(4) {
                    if !self.follow(&rules.thrown_back, scene) {
                        return;
                    }
                    self.done |= 1 << 4;
                    scene.stage.shaken = true;
                    scene.orders.ask(noise::CRASH);
                }
                self.timer = self.timer.wrapping_sub(1);
                if self.timer != 0 {
                    return;
                }
                self.be_thrown(scene);
                self.energy = self.energy.wrapping_sub(5);
                self.let_fall(0);
                self.speed[X] = if self.left() { 0x4_8000 } else { -0x4_8000 };
                self.speed[HEIGHT] = -6 * ONE;
                self.go_down(rules, scene);
            }
            _ => {
                if self.grip != message {
                    self.grip = message;
                    self.animation = self.animation & 2 | HELD;
                    self.frame = 2;
                }
                self.be_carried(scene.around);
            }
        }
    }

    /// Lets it go down without the beginning of [`Doing::Down`].
    fn let_fall(&mut self, part: u8) {
        self.go(Doing::Down);
        (self.done, self.part, self.grip, self.animated) = (1, part, 0, false);
    }

    /// Loses energy while it is held. Says whether it dies.
    fn lose(&mut self, damage: u8) -> bool {
        self.energy = self.energy.wrapping_sub(i16::from(damage));
        if self.energy < 0 {
            self.struck |= struck::LET_GO;
            self.go(Doing::Down);
        }
        self.energy < 0
    }

    /// Puts it before the player who holds it: from the front, or showing the back.
    fn be_put(&mut self, player: &Fighter, grip: u8) {
        const FRONT: u8 = 1;
        self.grip = grip;
        self.animated = false;
        let left = player.animation & 2 != 0;
        let (animation, frame, far) = if grip == FRONT { (HELD, 2, 32) } else { (FALLING, 0, 28) };
        let side = left == (grip != FRONT);
        self.animation = animation | u8::from(side) << 1;
        (self.frame, self.timer) = (frame, 0);
        set_whole(&mut self.place[X], whole(player.place[X]) + if left { -far } else { far });
        for i in [DEPTH, HEIGHT] {
            set_whole(&mut self.place[i], whole(player.place[i]));
        }
    }

    /// Goes where a throw says. Says whether it ends.
    fn follow(&mut self, paths: &[[[u8; 3]; PATH]; 3], scene: &Scene) -> bool {
        let player = &scene.player;
        let path = &paths[usize::from(scene.player.number)];
        let Some([x, up, frame]) = path.get(usize::from(player.frame)) else { return true };
        let x = i16::from(*x as i8);
        let to = [
            whole(player.place[X]) + if self.left() { -x } else { x },
            whole(player.place[HEIGHT]),
        ];
        set_whole(&mut self.place[X], to[0]);
        set_whole(&mut self.place[HEIGHT], to[1] - i16::from(*up as i8));
        if self.floor(scene.around, [0; 3]).1 == 0 {
            set_whole(&mut self.place[X], whole(player.place[X]));
        }
        if *frame == PATH_END {
            return true;
        }
        self.frame = *frame;
        false
    }

    fn die(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        if self.first(0) {
            self.animation = self.animation & 2 | FALLING;
            (self.frame, self.animated, self.blinks) = (2, false, (8, 16));
            self.points |= self.who_wins(scene) << 7;
        }
        self.be_carried(scene.around);
        self.blinks.1 = self.blinks.1.wrapping_sub(1);
        if self.blinks.1 == 0 {
            self.blinks.0 = self.blinks.0.wrapping_sub(1);
            if self.blinks.0 == 0 {
                let winner = Some(Who::Player(self.points >> 7));
                rules.things.reward(self.points & 0x7F, scene.fighter(winner));
                scene.stage.lose(&rules.looks, scene.around.ground.round, self.kind, self.color);
                return false;
            }
            self.visible = !self.visible;
            self.blinks.1 = 3;
        }
        true
    }

    /// Looks for the player that is nearer along the street. If there is nobody, it stops until there is.
    fn choose_target(&mut self, scene: &mut Scene) -> bool {
        let far = |seat| self.distance_along(scene.see_fighter(seat));
        self.target = match [0, 1].map(|seat| scene.see_fighter(seat).counted) {
            [false, false] => {
                (self.doing, self.done) = (Doing::Stop, NOBODY);
                return false;
            }
            [true, true] => u8::from(far(1) <= far(0)),
            [_, second] => second.into(),
        };
        scene.turn_to(self.target);
        true
    }

    /// Who has the points when it dies: the player who has touched it, or who touched or threw what did.
    fn who_wins(&self, scene: &Scene) -> u8 {
        let mut who = self.toucher;
        if let Some(Who::Other(slot)) = who {
            who = scene.others[usize::from(slot)].and_then(|other| {
                if usize::from(slot) < thing::HANDS.start { other.toucher } else { other.holder }
            });
        }
        match who {
            Some(Who::Player(seat)) => seat,
            _ => self.target,
        }
    }

    fn distance_along(&self, player: &Fighter) -> u16 {
        (whole(player.place[X]) - whole(self.place[X])).unsigned_abs()
    }

    fn look_at(&mut self, player: &Fighter) {
        let left = whole(player.place[X]) <= whole(self.place[X]);
        self.animation = self.animation & !2 | u8::from(left) << 1;
    }

    /// If it is out of the picture, it does something else.
    fn is_far(&mut self) -> bool {
        let far = !(128..448).contains(&self.screen[0]);
        if far {
            self.go(Doing::Wander);
        }
        far
    }

    /// Whether the player is near enough for something else.
    fn react_if_near(&mut self, rules: &Rules, player: &Fighter) -> bool {
        if self.distance_along(player) < 48 {
            self.go(Doing::Wander);
            return true;
        }
        self.hit_if_near(rules, player)
    }

    fn hit_if_near(&mut self, rules: &Rules, player: &Fighter) -> bool {
        let near = self.reaches(rules, NEAR + u8::from(self.left()), player);
        if near {
            self.go(Doing::Hit);
        }
        near
    }

    /// Whether a box of the enemy touches a place.
    fn overlaps(&self, rules: &Rules, number: u8, place: &Placed) -> bool {
        let Some(volume) = rules.volume(self.kind, number).filter(|_| number != 0) else {
            return false;
        };
        let ranges = [volume.x, volume.depth, volume.height];
        (0..3).all(|i| {
            let start = whole(self.place[i]) + ranges[i].start;
            start <= place[2 * i + 1] && start + ranges[i].length >= place[2 * i]
        })
    }

    fn reaches(&self, rules: &Rules, number: u8, player: &Fighter) -> bool {
        player.body.is_some_and(|body| body[0] != 0 && self.overlaps(rules, number, &body))
    }

    /// Whether a box of this one touches a box of another one.
    fn meets(&self, rules: &Rules, mine: u8, other: &Self, theirs: u8) -> bool {
        let Some(volume) = rules.volume(0, theirs).filter(|_| theirs != 0) else { return false };
        let ranges = [volume.x, volume.depth, volume.height];
        let place = core::array::from_fn(|i| {
            whole(other.place[i / 2])
                + ranges[i / 2].start
                + if i % 2 == 1 { ranges[i / 2].length } else { 0 }
        });
        self.overlaps(rules, mine, &place)
    }

    /// Looks for something that was thrown. Says what, and whether this one is hit by it.
    fn touch_thrown(&self, rules: &Rules, scene: &mut Scene) -> Option<(Slot, bool)> {
        let seen = (120..456).contains(&self.screen[0]);
        let index = scene.index;
        for slot in scene.thrown.iter().flatten().filter(|slot| **slot != index) {
            let Some(other) = scene.others[usize::from(*slot)].as_ref() else { continue };
            let hit = self.meets(rules, self.boxes[1], other, other.boxes[0]);
            if seen && (hit || self.meets(rules, self.boxes[0], other, other.boxes[1])) {
                let slot = *slot;
                if let Some(other) =
                    scene.others[usize::from(slot)].as_mut().filter(|o| thing::is_thing(o.kind))
                {
                    other.contact = Touch::Thrown(hit).code();
                }
                return Some((slot, hit));
            }
        }
        None
    }

    /// Looks for something that touches it, and tells it.
    fn touch(&mut self, rules: &Rules, scene: &mut Scene) -> Touch {
        if let Some((slot, hit)) = self.touch_thrown(rules, scene) {
            self.toucher = Some(Who::Other(slot));
            return Touch::Thrown(hit);
        }
        // The second one does not count when the first one is already touching something.
        let index = scene.index;
        for seat in [0, 1] {
            let player = scene.fighter(Some(Who::Player(seat)));
            if !player.here || player.hurt {
                continue;
            }
            if matches!(player.contact, Contact::Hit | Contact::Touching) {
                return Touch::None;
            }
            let touch = self.touch_player(rules, player);
            if touch != Touch::None {
                player.other = Some(Who::Other(index));
                self.toucher = Some(Who::Player(seat));
                return touch;
            }
        }
        Touch::None
    }

    fn touch_player(&mut self, rules: &Rules, player: &mut Fighter) -> Touch {
        const SAME_HEIGHT: u16 = 8;
        let mut touch = Touch::None;
        let attack = player.attack.filter(|attack| attack[0] != 0);
        if attack.is_some_and(|attack| self.overlaps(rules, self.boxes[1], &attack)) {
            if player.damage != 0 {
                if (120..456).contains(&self.screen[0]) {
                    self.struck = self.struck & !struck::DOWN | u8::from(player.knocks);
                    touch = Touch::Struck;
                }
            } else if player.held.is_none()
                && whole(player.place[HEIGHT]).abs_diff(whole(self.place[HEIGHT])) <= SAME_HEIGHT
            {
                touch = Touch::Near;
            }
        } else if self.reaches(rules, self.boxes[0], player) {
            touch = Touch::Hits;
        }
        player.contact = match touch {
            Touch::Struck => Contact::Landed,
            Touch::Near => Contact::Touching,
            Touch::Hits => Contact::Hit,
            _ => player.contact,
        };
        touch
    }

    /// What happens to one who is free when something touches it: nothing if it stops what it was doing, or else whether
    /// it has hit the player.
    fn is_touched(&mut self, rules: &Rules, scene: &mut Scene) -> Option<bool> {
        match self.touch(rules, scene) {
            Touch::None => return Some(false),
            Touch::Hits => {
                scene.fighter(self.toucher).message = 0;
                return Some(true);
            }
            Touch::Struck => self.go(Doing::Hurt),
            Touch::Near => self.go(Doing::Held),
            Touch::Thrown(hit) => {
                let weapon = match self.toucher {
                    Some(Who::Other(slot)) if usize::from(slot) >= thing::HANDS.start => {
                        scene.others[usize::from(slot)]
                    }
                    _ => None,
                };
                // Pepper from the floor too, not only from a hand.
                if hit && self.toucher_kind(scene) == Some(thing::kind::PEPPER) {
                    self.go(Doing::Stop);
                    return None;
                }
                self.go(Doing::Down);
                let damage = weapon.map_or(2, |weapon| weapon.strength);
                self.energy = self.energy.wrapping_sub(damage.into());
            }
        }
        None
    }

    /// Whether the other player hits it while the one that matters holds it.
    fn is_hit_by_mate(&self, rules: &Rules, scene: &mut Scene) -> bool {
        let index = scene.index;
        let mate = &mut *scene.mate;
        let attack = mate.attack.filter(|attack| attack[0] != 0 && mate.counted);
        if !attack.is_some_and(|attack| self.overlaps(rules, self.boxes[1], &attack)) {
            return false;
        }
        let hit = mate.damage != 0;
        mate.contact = if hit { Contact::Landed } else { Contact::None };
        mate.other = Some(Who::Other(index));
        hit
    }

    fn toucher_damage(&self, scene: &Scene) -> u8 {
        match self.toucher {
            Some(Who::Player(seat)) => scene.see_fighter(seat).damage,
            Some(Who::Other(slot)) => {
                scene.others[usize::from(slot)].as_ref().map_or(0, |other| other.strength)
            }
            None => 0,
        }
    }

    fn toucher_kind(&self, scene: &Scene) -> Option<u8> {
        match self.toucher {
            Some(Who::Other(slot)) => scene.others[usize::from(slot)].map(|other| other.kind),
            _ => None,
        }
    }

    /// Stops at some distance of the player, on its side.
    fn stop_beside(&mut self, player: &Fighter, far: i16) {
        let x = whole(player.place[X]);
        self.goal[0] = x + if x < whole(self.place[X]) { far } else { -far };
    }

    /// As [`Self::stop_beside`], with its own distances. If the player has just gone, it thinks again.
    fn go_beside(&mut self, player: &Fighter) {
        if !player.here {
            return self.go(Doing::Decide);
        }
        let [along, across] = self.distance;
        let depth = whole(player.place[DEPTH]);
        let goal = depth + across;
        self.goal[1] = if (0..112).contains(&goal) { goal } else { depth - across };
        self.stop_beside(player, along);
    }

    /// Sets the speed to go to the goal. Says whether it is there.
    fn head_for_goal(&mut self, rules: &Rules, around: &Around) -> bool {
        let there = [X, DEPTH]
            .iter()
            .all(|i| self.goal[*i].wrapping_sub(whole(self.place[*i])).unsigned_abs() < 4);
        if !there {
            self.aim(rules, around, self.goal, self.pace);
        }
        there
    }

    /// Sets the speed to go to a place.
    fn aim(&mut self, rules: &Rules, around: &Around, goal: [i16; 2], pace: u16) {
        let far = [X, DEPTH].map(|i| goal[i].wrapping_sub(whole(self.place[i])));
        let [along, across] = far.map(i16::unsigned_abs);
        let pace = if around.easy && pace >= 0x300 { pace - 0x100 } else { pace };
        let (long, short) = (along.max(across), along.min(across));
        let part = (u32::from(short) << 6).checked_div(long.into()).unwrap_or(0).min(0x3F);
        let [less, more] = match part {
            0 => [0, pace],
            part => rules.directions[part as usize]
                .map(|n| ((u32::from(n) * u32::from(pace)) >> 16) as u16),
        };
        let speeds = if across < along { [more, less] } else { [less, more] };
        for i in [X, DEPTH] {
            let speed = i32::from(speeds[i] as i16) << 8;
            self.speed[i] = if far[i] < 0 { -speed } else { speed };
        }
    }

    fn floor(&self, around: &Around, far: [i16; 3]) -> (Floor, u16) {
        let [x, depth, height] = self.place.map(whole);
        around.ground.at(x + far[0], depth + far[1], height + far[2])
    }

    /// Some floors carry what is on them.
    fn be_carried(&mut self, around: &Around) {
        let x = whole(self.place[X]);
        match self.floor(around, [0; 3]).0 {
            Floor::ToRight => set_whole(&mut self.place[X], x + 1),
            Floor::ToLeft => set_whole(&mut self.place[X], x - 1),
            _ => {}
        }
    }

    /// Falls if there is no floor.
    fn is_on_floor(&mut self, scene: &mut Scene) -> bool {
        if self.floor(scene.around, [0; 3]).0 == Floor::Air {
            return self.fall(scene);
        }
        self.be_carried(scene.around);
        true
    }

    /// A step on the floor, or in the air if there is none.
    fn walk(&mut self, scene: &mut Scene) {
        if self.floor(scene.around, [0; 3]).0 == Floor::Air {
            self.move_along(scene.around);
            self.move_across(scene.around);
            self.fall(scene);
            return;
        }
        self.be_carried(scene.around);
        let side = |speed: i32, far: i16| far * speed.signum() as i16;
        let (floor, level) = if scene.around.ground.round == LIFT {
            self.floor_of_lift(scene.around)
        } else {
            self.floor(scene.around, [side(self.speed[X], 10), side(self.speed[DEPTH], 4), 0])
        };
        if floor == Floor::Air {
            return self.go(Doing::Wander);
        }
        if level == 0 {
            return self.go(if self.doing == Doing::Wander {
                Doing::Decide
            } else {
                Doing::Wander
            });
        }
        self.move_along(scene.around);
        self.move_across(scene.around);
        if self.meet_obstacles(scene.around) {
            self.go(Doing::Wander);
        }
    }

    /// The lift is seen from another side. The height is 0 where they cannot go.
    fn floor_of_lift(&self, around: &Around) -> (Floor, u16) {
        const OUT: (Floor, u16) = (Floor::Still, 0);
        const IN: (Floor, u16) = (Floor::Still, 1);
        let [x, depth, _] = self.speed;
        let ahead = x > 0 || depth >= 0;
        if ahead && self.floor(around, [48, 0, 0]).1 > 240 {
            return OUT;
        }
        if x >= 0 || depth >= 0 || self.floor(around, [-10, -4, 0]).1 != 0 { IN } else { OUT }
    }

    /// A step along the street. Says whether it is at an end of it.
    fn walk_along(&mut self, scene: &mut Scene) -> bool {
        if self.floor(scene.around, [0; 3]).0 == Floor::Air {
            self.fall(scene);
            return false;
        }
        let level = self.floor(scene.around, [if self.speed[X] < 0 { -10 } else { 10 }, 0, 0]).1;
        if level == 0 || level > 240 {
            self.go(Doing::Wander);
            return false;
        }
        let ends = !self.move_along(scene.around);
        if self.meet_obstacles(scene.around) {
            self.go(if self.doing == Doing::Wander { Doing::Decide } else { Doing::Wander });
        }
        ends
    }

    /// A step across the street, for [`Doing::Detour`]. Says whether it is at an edge of it.
    fn walk_across(&mut self, scene: &mut Scene) -> bool {
        let far = if self.speed[DEPTH] < 0 { -8 } else { 8 };
        let level = self.floor(scene.around, [0, far, 0]).1;
        if level == 0 || level > 256 {
            self.go(Doing::Wander);
            return false;
        }
        let ends = !self.move_across(scene.around);
        if self.meet_obstacles(scene.around) {
            self.go(Doing::Wander);
        }
        ends
    }

    /// Says whether it moves.
    fn move_along(&mut self, around: &Around) -> bool {
        let round = around.ground.round;
        let to = self.place[X].wrapping_add(self.speed[X]);
        let end = if round == LAST { 0x1400 } else { 0x1510 };
        let can = match (self.speed[X] >= 0, round) {
            (true, _) => to < end * ONE,
            (false, LIFT) => to > 0x2F0 * ONE,
            _ => to >= 0,
        };
        if can {
            self.place[X] = to;
        }
        can
    }

    /// Says whether it moves.
    fn move_across(&mut self, around: &Around) -> bool {
        let to = self.place[DEPTH].wrapping_add(self.speed[DEPTH]);
        let end = if around.ground.round == LIFT { 160 } else { 112 };
        let can = (2 * ONE..end * ONE).contains(&to);
        if can {
            self.place[DEPTH] = to;
        }
        can
    }

    fn meet_obstacles(&mut self, around: &Around) -> bool {
        for obstacle in around.obstacles {
            let Some(side) = obstacle.stops([X, DEPTH].map(|i| whole(self.place[i]))) else {
                continue;
            };
            for i in [X, DEPTH] {
                self.place[i] = self.place[i].wrapping_sub(self.speed[i]);
            }
            if self.speed[DEPTH] == 0 {
                let x = side[usize::from(obstacle.x < whole(self.place[X]))];
                set_whole(&mut self.place[X], x);
            }
            (self.speed[X], self.speed[DEPTH]) = (0, 0);
            return true;
        }
        false
    }

    /// Along the street in the air.
    fn fly(&mut self, around: &Around) {
        let side = if self.speed[X] < 0 { -1 } else { 1 };
        if around.ground.round == LIFT && whole(self.place[HEIGHT]) >= 96 {
            let here = self.floor(around, [0; 3]).1;
            let ahead = self.floor(around, [32 * side, 0, 0]).1;
            if here > 240 || (1..240).contains(&ahead) {
                self.move_along(around);
            }
        } else {
            self.fly_ahead(around);
        }
    }

    /// As [`Self::fly`], but the lift is like any other place.
    fn fly_ahead(&mut self, around: &Around) {
        let far = if self.speed[X] < 0 { -12 } else { 12 };
        if self.floor(around, [far, 0, 0]).1 != 0 {
            self.move_along(around);
        }
    }

    /// Falls. Says whether it is on the floor.
    fn fall(&mut self, scene: &mut Scene) -> bool {
        const FASTEST: i32 = 16 * ONE;
        // With one animation the program lets it go through a floor that is this much above.
        // It compares without the sign, so above the picture it goes through as well.
        const DEEP: u16 = 14;
        // It looks at the sign of the lower half only, so what goes up faster than 128 pixels falls at once.
        let speed = self.speed[HEIGHT].wrapping_add(0x1_2000);
        let clamps = speed & 0x80_0000 == 0 && speed as u32 >= FASTEST as u32;
        self.speed[HEIGHT] = if clamps { FASTEST } else { speed };
        self.place[HEIGHT] = self.place[HEIGHT].wrapping_add(self.speed[HEIGHT]);
        let (floor, level) = self.floor(scene.around, [0; 3]);
        let height = whole(self.place[HEIGHT]);
        // Where there is a hole the floor is far below.
        self.in_front |= floor == Floor::Air && level as i16 >= 0x100;
        let lost = if floor == Floor::Air {
            height >= BOTTOM
        } else {
            let sinks =
                self.animation & !2 == FALLING && (height as u16).wrapping_sub(level) >= DEEP;
            if height <= BOTTOM && !sinks {
                set_whole(&mut self.place[HEIGHT], level as i16);
                if level != 0 {
                    return true;
                }
            }
            height > BOTTOM || level == 0
        };
        if lost {
            self.cry(scene);
            self.stop_being_thrown(scene);
            self.go(Doing::Die);
        }
        false
    }

    /// What is heard when it dies.
    fn cry(&mut self, scene: &mut Scene) {
        if !core::mem::replace(&mut self.cried, true) {
            scene.orders.ask(if self.kind == kind::WHIPPER {
                noise::WHIPPER
            } else {
                noise::CRY[usize::from(whole(self.place[X]) as u16 & 1)]
            });
        }
    }

    /// Now it hits the others.
    fn be_thrown(&mut self, scene: &mut Scene) {
        if let Some(place) = scene.thrown.iter_mut().find(|place| place.is_none()) {
            *place = Some(scene.index);
        }
    }

    fn stop_being_thrown(&mut self, scene: &mut Scene) {
        if let Some(place) = scene.thrown.iter_mut().find(|place| **place == Some(scene.index)) {
            *place = None;
        }
    }

    /// Draws it, which is when the frames advance. Says whether it is still there: the program removes what is far.
    pub(crate) fn draw(&mut self, rules: &Rules, around: &Around) -> bool {
        const ORIGIN: i16 = 128;
        let [x, depth, height] = self.place.map(whole);
        let camera = if self.on_screen { [0; 2] } else { around.camera };
        let x = x.wrapping_add(ORIGIN).wrapping_sub(camera[0]);
        let y = (depth >> 1).wrapping_add(height).wrapping_add(ORIGIN).wrapping_sub(camera[1]);
        let near = (-0x380..0x500).contains(&x) && (16..512).contains(&y);
        // The picture moves on its own while the police come.
        let near = near && (self.kind != police::CAR || x >= -0x80);
        if !near && !self.stays && (around.police.is_none() || self.kind == police::CAR) {
            return false;
        }
        self.screen = [x as u16, y as u16];
        let Some((_, boxes)) = rules.action(self.look(), self.animation) else {
            return true;
        };
        if let Some(Some(boxes)) = boxes.get(usize::from(self.frame)) {
            self.boxes = *boxes;
        }
        if self.animated {
            self.left_steps = self.left_steps.wrapping_sub(1);
            if self.left_steps == 0 {
                self.left_steps = self.steps;
                self.frame += 1;
                if usize::from(self.frame) >= boxes.len() {
                    self.frame = 0;
                }
            }
        }
        true
    }
}

/// What touches an enemy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Touch {
    None,
    /// It has hit the player.
    Hits,
    /// The player has hit it.
    Struck,
    /// The player can hold it.
    Near,
    /// Another enemy that was thrown, which hits this one, or is hit by it.
    Thrown(bool),
}

impl Touch {
    /// As the program has it.
    fn code(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Hits => 1,
            Self::Struck => 2,
            Self::Near => 3,
            Self::Thrown(false) => 4,
            Self::Thrown(true) => 5,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::boxes::Range;
    use alloc::vec;

    const BODY: u8 = 1;
    pub(super) const ATTACK: u8 = 2;

    /// Every animation has 10 frames of 2 steps, and those of hitting reach 40 pixels in the last ones.
    pub(crate) fn rules() -> Rules {
        let range = |start, length| Range { start, length };
        let volume = |x| Some(Volume { x, depth: range(-8, 16), height: range(-50, 50) });
        let action = |place: u8| {
            let hits = (place & !1) == HITTING / 2;
            let boxes = |frame| Some([if hits && frame >= 7 { ATTACK } else { 0 }, BODY]);
            Some((2, (0..10).map(boxes).collect()))
        };
        let mut boxes = vec![None; 0x40];
        boxes[usize::from(BODY)] = volume(range(-4, 8));
        for i in [ATTACK, NEAR, NEAR + 1, REACH, REACH + 1, 0x22, 0x23] {
            boxes[usize::from(i)] = volume(range(-40, 80));
        }
        Rules {
            actions: vec![(0..32).map(action).collect(); 9],
            tables: Vec::new(),
            things: thing::Things::default(),
            looks: Looks::default(),
            boss: boss::tests::tables(),
            strongman: strongman::tests::tables(),
            juggler: juggler::tests::tables(),
            beach: beach::Tables::default(),
            factory: factory::Tables::default(),
            police: police::Tables::default(),
            energies: [[[6, 9, 11], [8; 3]]; ALL_KINDS],
            given: [[0; 3]; ALL_KINDS],
            distances: [32; 16],
            of_things: thing::tables()
                .map(|(kind, _)| (kind, (0..36).map(|place| action(2 * place)).collect()))
                .collect(),
            boxes_of_twins: boxes.clone(),
            boxes,
            directions: vec![[0x8000, 0x8000]; 64],
            decisions: DECISIONS.map(|(kind, _)| (kind, [[9, 0]; 6])),
            wander_steps: [20; 8],
            wander: [(0x200, [6, 1]); 4],
            circle_goals: [[0; 2]; 16],
            circles: [Circling { steps: [20; 8], paces: [(0x200, [6, 1]); 4], next: [0xC; 8] }; 2],
            watch_steps: [8; 4],
            leaps: [4, 7, 10, 12],
            thrown_over: [[[0, 0, PATH_END]; PATH]; 3],
            thrown_back: [[[0, 0, PATH_END]; PATH]; 3],
            thrown_off: [[[0, 0, PATH_END]; PATH]; 3],
        }
    }

    pub(crate) fn enemy(x: i32) -> Enemy {
        Enemy {
            animation: STAND,
            steps: 1,
            left_steps: 1,
            boxes: [0, BODY],
            place: [x * ONE, 60 * ONE, 160 * ONE],
            screen: [x as u16 + 128, 300],
            energy: 10,
            strength: 8,
            distance: [32, 0],
            ..Enemy::new(kind::COMMON, Doing::Decide)
        }
    }

    #[test]
    fn random_numbers_are_those_of_the_program() {
        let mut state = 0;
        let mixed = 0x2A6D_365A_u32.wrapping_mul(41);
        let sum = (mixed as u16).wrapping_add((mixed >> 16) as u16);
        assert_eq!(random(&mut state), sum);
        assert_eq!(state, u32::from(sum) << 16 | mixed & 0xFFFF);
        assert_ne!(random(&mut state), sum);
    }

    #[test]
    fn what_is_out_of_the_picture_is_not_there() {
        let rules = rules();
        let ground = crate::ground::Ground::flat(Floor::Still, 160);
        let around = crate::player::tests::around(&ground);
        assert!(enemy(100).draw(&rules, &around));
        assert!(!enemy(2000).draw(&rules, &around));
        assert!(enemy(2000).draw(&rules, &Around { camera: [1800, 0], ..around }));
        // The picture goes to look at the police, and comes back.
        let police = Some(police::Police::default());
        assert!(enemy(2000).draw(&rules, &Around { police, ..around }));
    }

    #[test]
    fn what_goes_up_too_fast_falls() {
        let ground = crate::ground::Ground::flat(Floor::Air, 200);
        let after = |speed: i32| {
            let mut world = crate::world::World::new(crate::player::tests::fighter());
            let falling =
                Enemy { doing: Doing::Down, done: 0x1B, speed: [0, 0, speed], ..enemy(100) };
            world.others[0] = Some(falling);
            let around = crate::player::tests::around(&ground);
            world.act(0, &rules(), &around);
            world.others[0].unwrap().speed[HEIGHT]
        };
        assert_eq!([0, 15 * ONE, 40 * ONE].map(after), [0x1_2000, 16 * ONE, 16 * ONE]);
        assert_eq!([-100 * ONE, -254 * ONE].map(after), [-100 * ONE + 0x1_2000, 16 * ONE]);
    }

    #[test]
    fn an_enemy_waits_to_be_in_the_picture_and_then_has_what_its_kind_has() {
        let ground = crate::ground::Ground::flat(Floor::Still, 160);
        let arrives = |behavior: u8, x: i32, camera: i16, level: u8| {
            let mut world = crate::world::World::new(crate::player::tests::fighter());
            world.stage.level = level;
            let new = Enemy {
                behavior,
                distances: 0x12,
                color: 1,
                ..Enemy::new(kind::COMMON, Doing::Arrive)
            };
            world.others[0] = Some(Enemy { place: [x * ONE, 0, 0], ..new });
            let around = Around { camera: [camera, 0], ..crate::player::tests::around(&ground) };
            world.act(0, &rules(), &around);
            world.others[0].unwrap()
        };
        let waits = arrives(0, 400, 0, 0);
        assert_eq!((waits.doing, waits.visible, waits.screen[0]), (Doing::Arrive, false, 528));
        let enemy = arrives(0, 300, 0, 0);
        assert_eq!((enemy.doing, enemy.visible), (Doing::Decide, true));
        assert_eq!((enemy.energy, enemy.strength, enemy.distance), (9, 8, [32, 32]));
        // More in the hardest level, some hide, and others wait until the picture leaves them behind.
        assert_eq!((arrives(0, 300, 0, 3).energy, arrives(4, 300, 0, 0).visible), (13, false));
        assert_eq!(arrives(0x81, 300, 299, 0).doing, Doing::Arrive);
        assert_eq!(
            (arrives(0x81, 300, 300, 0).doing, arrives(0x81, 300, 300, 0).behavior),
            (Doing::Decide, 1)
        );
    }

    #[test]
    fn knows_the_values_of_the_program() {
        assert_eq!(Doing::from_code(kind::COMMON, 0x0A), Doing::Hit);
        assert_eq!(Doing::from_code(kind::THROWER, 0x0A), Doing::Detour);
        assert_eq!(Doing::from_code(kind::HOLDER, 7), Doing::Wander);
        assert_eq!(Doing::from_code(kind::COMMON, 0x0D), Doing::Foreign);
        assert_eq!(Doing::from_code(kind::LEAPER, 3), Doing::Down);
        assert_eq!(Doing::from_code(kind::WHIPPER, 0x0A), Doing::BreakIn);
        assert_eq!(Doing::from_code(0x29, 7), Doing::Foreign);
    }
}
