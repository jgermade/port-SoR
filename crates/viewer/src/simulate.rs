//! Plays what a recording of the original has, and compares every step. See `tools/compare_play.sh`.

use crate::{
    compare::{DONE, MODE, PLAYER, PLAYING, RAM, ROUND, word},
    progress::{PIECES, Progress},
};
use port_sor_core::{
    enemy::{
        self, Doing, Enemy, Who, beach, boss, bridge, factory, fiery, kind, lift, strongman, thing,
        trio, twins,
    },
    ground::Ground,
    orders::Orders,
    player::{Around, Contact, Fighter, Obstacle, Pad, Placed, Rules, Slot, State},
    police::{self, Police, Way},
    rom::Rom,
    stage::Phase,
    world::{OBJECTS, World},
};
use std::{
    collections::BTreeMap,
    error::Error,
    fmt::Debug,
    fs::File,
    io::{BufReader, Read},
};

/// The value of [`DONE`] when the players have acted, but not the other objects.
const PLAYERS_DONE: u8 = 2;
const COUNT: usize = 0xFB08;
/// What one of those that we do not have throws. It is not one of the enemies of the round.
const THROWN_KIND: u8 = 0x28;
/// The places where the round puts what it brings.
const ENEMIES: usize = 32;
const CAMERA: [usize; 2] = [0xE002, 0xE00E];
/// What the program of the round waits for. When it goes from one value to the other, the picture stops, and the enemies
/// that are behind come back.
const SCRIPT: usize = 0xFB14;
const STOPS: [u16; 2] = [2, 4];
/// The level, from 0.
const FADE_IN: usize = 0xFA1F;
/// The picture of the others moves up, or to the left.
const ROUNDS_LIKE_THE_FIRST: u16 = 6;
const LEVEL: usize = 0xFFC6;
const THROWN: usize = 0xFB24;
const RANDOM: usize = 0xFF40;
const GROUND: usize = 0xA000;
const GROUND_WIDTH: usize = 0xE02E;
/// The objects after the two players, of 128 bytes.
const OTHERS: usize = 0xB900;
/// Not zero while something that is not ours moves the players.
const SCENES: [usize; 2] = [0xFA73, 0xFA56];
/// The scene of the police: whether there is one, the depth of the fire, and whether it has ended.
const POLICE: [usize; 3] = [0xFA1A, 0xFB40, 0xFA41];
/// What the picture does, where it was, whether the car has been made, and whether the fire has been heard.
const CAMERA_STATE: usize = 0xE000;
const CAMERA_BEFORE: usize = 0xE08C;
const CAR_MADE: usize = 0xFA1D;
const HEARD: usize = 0xFA51;
/// Where the picture is, and where it was in the step before.
const SEEN: usize = 0xE002;
const WAS_SEEN: usize = 0xE01E;
/// The moment of the waves, the color of the rain and the steps that it has left, and the name of the last enemy.
const WAVE: usize = 0xFB1B;
const RAIN: usize = 0xFA5E;
const NAMED: usize = 0xF50E;
/// There is wind.
const WIND: usize = 0xFA54;
/// They do not come if one of these is not 0. The last ones are only for the lift.
const ALONE: [usize; 4] = [0xFA1F, 0xFA0D, 0xFA14, 0xFA15];
/// Lives of the first player, and then the times that they can call them. Those of the other one are after [`NEXT`].
const LIVES: usize = 0xFF20;
const NEXT: usize = 3;
/// Who counts for the enemies, a bit for each player.
pub const HERE: usize = 0xFF18;
/// A player has come back, and the one of the end of the round falls.
const KNOCKED: usize = 0xFA53;
/// The lift of the seventh round goes up.
const RISES: usize = 0xFA15;
const SCORES: [usize; 2] = [0xFF09, 0xFF11];

fn long(data: &[u8], at: usize) -> i32 {
    i32::from(word(data, at)) << 16 | i32::from(word(data, at + 2))
}

/// The number of the object that a pointer has.
fn slot(pointer: u16) -> Option<Slot> {
    let index = usize::from(pointer).checked_sub(OTHERS)? / 0x80;
    (index < OBJECTS).then_some(index as Slot)
}

/// Whoever a pointer means.
fn who(pointer: u16) -> Option<Who> {
    const SECOND: u16 = 0xB880;
    match pointer {
        0 => None,
        pointer => Some(slot(pointer).map_or(Who::Player(u8::from(pointer == SECOND)), Who::Other)),
    }
}

/// A player in a step of the original, or why it is not something that we do.
pub fn read(ram: &[u8], seat: usize) -> Result<Fighter, &'static str> {
    let object = &ram[PLAYER + 0x80 * seat..][..0x80];
    let has = |at: usize, bit: u8| object[at] >> bit & 1 != 0;
    if object[0] != 1 || has(0x59, 4) || SCENES.iter().any(|at| ram[*at] != 0) {
        return Err("a scene");
    }
    let (state, left) = match (State::from_code(object[0x30]), object[0x30]) {
        (Some(state), _) => state,
        (None, 0..=1) => return Err("the start"),
        _ => return Err("held by an enemy"),
    };
    let place = |at: usize| -> Option<Placed> {
        let place = std::array::from_fn(|i| word(object, at + 2 * i) as i16);
        // Without one, there is this in the second player.
        const NONE: Placed = [0x10; 6];
        (place != [0; 6] && place != NONE).then_some(place)
    };
    let state_or =
        |at: usize, other| State::from_code(object[at]).map_or(other, |(state, _)| state);
    Ok(Fighter {
        here: true,
        counted: ram[HERE] >> seat & 1 != 0,
        gone: false,
        no_shadow: false,
        number: object[0x50],
        climbs: has(0x59, 6),
        shakes: false,
        state,
        left,
        place: [0x10, 0x14, 0x18].map(|at| long(object, at)),
        speed: [0x1C, 0x20, 0x24].map(|at| long(object, at)),
        animation: object[0x09],
        frame: object[0x0A],
        list: object[0x0C],
        left_steps: object[0x0D],
        kept: (object[0x5A], object[0x5B]),
        keep: has(0x58, 1),
        walked: has(0x58, 0),
        keep_speed: has(0x58, 2),
        again: has(0x58, 5),
        series: state_or(0x5D, State::Hit4),
        series_steps: object[0x5C],
        landed: has(0x59, 0),
        stopped: has(0x59, 7).then_some(object[0x4F]),
        safe: has(0x4B, 1).then_some(object[0x49]),
        attack: place(0x64),
        body: place(0x70),
        energy: word(object, 0x32) as i16,
        contact: match object[0x7C] {
            0 => Contact::None,
            1 => Contact::Hit,
            2 => Contact::Landed,
            _ => Contact::Touching,
        },
        other: who(word(object, 0x7E)),
        message: object[0x7D],
        behind: has(1, 7),
        in_front: has(1, 4),
        held: who(word(object, 0x4C)),
        hold_steps: object[0x63],
        knee: state_or(0x61, State::Knee3),
        knees: has(0x58, 6),
        passed: has(0x4B, 7),
        passing_back: object[0x4A] != 0,
        hurt: has(0x59, 1),
        bounces: object[0x40],
        owed: (has(0x4B, 2) || object[0x56] != 0).then_some(object[0x56]),
        can_land: object[0x45] != 0,
        let_go: object[0x44] != 0,
        returning: has(0x4B, 0),
        on_feet: has(0x46, 0),
        chance: has(0x58, 7).then_some(object[0x62]),
        thrown_steps: object[0x4E],
        down_steps: object[0x41],
        damage: object[0x34],
        knocks: has(0x42, 0),
        struck: object[0x37],
        calls: ram[LIVES + NEXT * seat + 1],
        armed: object[0x60],
        leaving: 0,
        weapon: slot(word(object, 0x5E)),
        shadow: has(1, 5),
        lives: ram[LIVES + NEXT * seat],
        score: score(ram, seat),
        orders: Orders::default(),
    })
}

/// Six digits.
pub fn score(ram: &[u8], seat: usize) -> u32 {
    decimal(&ram[SCORES[seat]..][..3])
}

/// A number with two digits in each byte.
pub fn decimal(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0, |sum, two| sum * 100 + u32::from(two >> 4) * 10 + u32::from(two & 15))
}

fn read_police(ram: &[u8]) -> Option<Police> {
    let [here, line, ends] = POLICE;
    (ram[here] != 0).then(|| Police {
        line: word(ram, line) as i16,
        ends: ram[ends] != 0,
        view: word(ram, CAMERA[0]) as i16,
        way: match word(ram, CAMERA_STATE) {
            5..=7 => Way::Away,
            8..=10 => Way::Back,
            _ => Way::Here,
        },
        from: long(ram, CAMERA_BEFORE),
        car: ram[CAR_MADE] != 0,
        heard: ram[HEARD] & 2 != 0,
        colors: None,
        ..Police::default()
    })
}

/// The number of the player that an enemy looks at.
fn target(who: Option<Who>) -> u8 {
    if let Some(Who::Player(seat)) = who { seat } else { 0 }
}

/// An object that is not a player. The ones that we do not play are foreign.
pub fn read_other(ram: &[u8], index: usize) -> Option<Enemy> {
    let object = &ram[OTHERS + index * 0x80..][..0x80];
    let pair = |at: usize| [word(object, at), word(object, at + 2)];
    let thing = thing::is_thing(object[0]);
    let enemy = (0x20..0x2B).contains(&object[0]) && object[0] != police::KIND;
    let is_boss = boss::is_here(object[0]) || strongman::is_here(object[0]);
    let only = |has: bool, at: usize| if has { object[at] } else { 0 };
    let who = |at: usize| who(word(object, at));
    let arrow = object[0] == thing::kind::ARROW;
    // Who has not found a weapon is a common one from then on.
    let armed = matches!(object[0], kind::KNIFER | kind::BATTER | kind::COMMON);
    let all = (object[0] != 0).then(|| Enemy {
        kind: object[0],
        doing: if object[0] == police::KIND {
            Doing::Police
        } else {
            Doing::from_code(object[0], object[0x30])
        },
        done: object[0x31],
        visible: object[1] & 1 == 0,
        animated: object[1] & 4 != 0,
        animation: object[9],
        frame: object[0x0A],
        steps: object[0x0C],
        left_steps: object[0x0D],
        boxes: [object[2], object[3]],
        place: [0x10, 0x14, 0x18].map(|at| long(object, at)),
        speed: [0x1C, 0x20, 0x24].map(|at| long(object, at)),
        screen: [word(object, 0x28), word(object, 0x2C)],
        energy: word(object, 0x32) as i16,
        strength: object[0x34],
        struck: object[0x37],
        toucher: who(0x3E),
        target: match object[0] {
            kind::AXE => 0,
            _ if enemy => target(who(0x42)),
            strongman::KIND => target(who(0x5C)),
            enemy::shutter::KIND => target(who(0x42)),
            kind if boss::is_boss(kind) || matches!(kind, boss::BOOMERANG | fiery::FIRE) => {
                target(who(0x64))
            }
            _ => 0,
        },
        behavior: object[0x40],
        goal: pair(0x60).map(|word| word as i16),
        // The arrow and the wind have where the picture was.
        pace: match object[0] {
            thing::kind::WIND if object[0x30] != 0 => word(ram, SEEN),
            beach::RAIN if object[0x30] == 0 && object[0x0B] == 0 => word(ram, SEEN),
            _ => word(object, if arrow { 0x52 } else { 0x64 }),
        },
        distance: pair(0x66).map(|word| word as i16),
        part: object[if thing { 0x56 } else { 0x4A }],
        grip: object[0x4B],
        timer: object[0x50],
        // What a shadow has there is what somebody wrote for the thing that was in its place before.
        second_timer: if object[0] == thing::kind::SHADOW { 0 } else { object[0x51] },
        // The others have something else there.
        third_timer: if matches!(object[0], kind::LEAPER | kind::WHIPPER | kind::JUGGLER) {
            object[0x52]
        } else {
            0
        },
        seen_speed: if matches!(object[0], kind::LEAPER | kind::JUGGLER | kind::AXE) {
            word(object, 0x54) as i16
        } else {
            0
        },
        blinks: (object[0x46], object[0x47]),
        wandered: (word(object, 0x6C), object[0x6E]),
        stays: object[1] & 8 != 0,
        shadow: object[1] & 0x20 != 0,
        no_shadow: object[1] & 0x40 != 0,
        armed: armed && object[0x48] & 8 != 0,
        weapon: if armed { slot(word(object, 0x6A)) } else { None },
        cried: enemy && object[0x48] & 16 != 0,
        holder: match object[0] {
            kind::AXE => who(0x42),
            _ if thing && !arrow => who(0x52),
            _ => None,
        },
        contact: only(thing, 0x7C),
        broken: object[0] == thing::kind::BOTTLE && object[0x54] != 0,
        drop: only(thing, 0x41),
        solid: object[0x3A] & 1 != 0,
        puffs: only(object[0] == thing::kind::PEPPER, 0x59),
        points: only(!thing, 0x39),
        color: only(enemy || object[0] == thing::kind::LAMP, 0x49),
        distances: only(enemy, 0x41),
        behind: object[1] & 0x80 != 0,
        in_front: object[1] & 0x10 != 0,
        on_screen: object[1] & 2 != 0,
        attributes: if enemy || is_boss || object[0] == enemy::shutter::KIND {
            word(object, 0x0E)
        } else {
            0
        },
        boss: boss::Memory::default(),
        strong: strongman::Memory::default(),
        trio: if matches!(object[0], kind::TRIO | kind::LEAPER) {
            trio::Memory {
                leader: slot(word(object, 0x70)),
                mates: [0x72, 0x74].map(|at| slot(word(object, at))),
                ready: object[0x76],
                to_left: object[0x77] != 0,
            }
        } else {
            trio::Memory::default()
        },
    });
    match object[0] {
        kind if beach::is_here(kind) => all.map(|common| Enemy {
            part: object[0x0B],
            timer: object[if kind == beach::RAIN { 0x51 } else { 0x50 }],
            second_timer: if kind == beach::RAIN { object[0x52] } else { 0 },
            holder: None,
            ..common
        }),
        kind if bridge::is_here(kind) => all.map(|common| Enemy { part: object[0x0B], ..common }),
        kind if lift::is_here(kind) => all.map(|common| Enemy {
            timer: if kind == lift::SWITCH { object[0x60] } else { 0 },
            second_timer: 0,
            holder: None,
            goal: [0; 2],
            ..common
        }),
        factory::BOX => all.map(|common| Enemy { part: object[0x0B], ..common }),
        factory::PRESS => all.map(|common| Enemy {
            done: object[0x52],
            second_timer: object[0x57],
            puffs: object[0x55] / 2,
            holder: None,
            ..common
        }),
        factory::ROD => {
            all.map(|common| Enemy { holder: who(0x50), timer: 0, second_timer: 0, ..common })
        }
        police::CAR | police::FIRE | police::ROCKETS => {
            all.map(|common| read_police_object(object, common))
        }
        kind if strongman::is_here(kind) => {
            all.map(|common| read_strongman(object, common, ram[POLICE_BY_SECOND] != 0))
        }
        _ if is_boss => all.map(|common| read_boss(object, common)),
        _ => all,
    }
}

/// The car of the police and its fire use the bytes of the others for other things too.
fn read_police_object(object: &[u8], common: Enemy) -> Enemy {
    let is_car = object[0] == police::CAR;
    let Enemy { visible, animated, animation, frame, steps, left_steps, .. } = common;
    Enemy {
        done: object[0x30],
        part: object[0x0B],
        timer: object[if is_car { 0x53 } else { 0x51 }],
        second_timer: object[if is_car { 0x55 } else { 0x53 }],
        points: if is_car { 0 } else { object[0x55] },
        puffs: if is_car { 0 } else { object[0x57] },
        goal: [if is_car { word(object, 0x60) as i16 } else { 0 }, 0],
        holder: slot(word(object, 0x50)).filter(|_| is_car).map(Who::Other),
        attributes: word(object, 0x0E),
        in_front: common.in_front,
        boxes: common.boxes,
        place: common.place,
        speed: common.speed,
        screen: common.screen,
        visible,
        animated,
        animation,
        frame,
        steps,
        left_steps,
        ..Enemy::new(object[0], if is_car { Doing::Drive } else { Doing::Burn })
    }
}

/// The one of the end of the third round, and its arms.
fn read_strongman(object: &[u8], common: Enemy, by_second: bool) -> Enemy {
    let own = object[0] == strongman::KIND;
    let pair = object[0] == strongman::PAIR;
    let kept = |at: usize| if own { long(object, at) } else { 0 };
    let Enemy { doing, visible, animated, animation, frame, steps, left_steps, .. } = common;
    let Enemy { boxes, place, speed, screen, energy, strength, struck, toucher, target, .. } =
        common;
    let Enemy { stays, shadow, no_shadow, in_front, behavior, attributes, .. } = common;
    Enemy {
        doing,
        visible,
        animated,
        animation,
        frame,
        steps,
        left_steps,
        boxes,
        place,
        speed,
        screen,
        energy,
        strength,
        struck,
        toucher,
        target,
        stays,
        shadow,
        no_shadow,
        in_front,
        behavior,
        attributes,
        part: object[0x5B],
        timer: object[0x55],
        distances: object[0x41],
        color: object[0x49],
        strong: strongman::Memory {
            arms: slot(word(object, 0x50)).filter(|_| own || pair),
            other: slot(word(object, 0x52)).filter(|_| pair),
            gone: match () {
                () if pair => object[0x59],
                () if own => object[0x68],
                () => 0,
            },
            count: object[if pair { 0x58 } else { 0x5A }],
            way: if pair { 0 } else { word(object, 0x58) as i16 },
            pull: [kept(0x5E), kept(0x62)],
            warned: (own && object[0x67] != 0).then_some(by_second),
            burnt: (own && object[0x69] & 1 != 0).then_some(object[0x6A] & 1 != 0),
            let_go: object[0x44] != 0,
        },
        ..Enemy::new(object[0], doing)
    }
}

/// Those of the end of a round use the bytes of the others for other things.
fn read_boss(object: &[u8], common: Enemy) -> Enemy {
    let fiery = object[0] == fiery::KIND;
    let own = boss::is_boss(object[0]);
    let twin = object[0] == twins::KIND;
    let kept = |has: bool, at: usize| if has { object[at] } else { 0 };
    let who = |at: usize| who(word(object, at));
    Enemy {
        boss: boss::Memory {
            strength: object[0x4A],
            floor: long(object, 0x4C),
            far: [word(object, 0x50), word(object, 0x52)],
            side: [object[0x60] != 0, object[0x61] != 0],
            hold: object[0x66],
            plan: object[0x67],
            wait: object[0x78],
            coming: kept(own, if fiery || twin { 0x79 } else { 0x5C }),
            near: object[0x6A] & 1 != 0,
            barred: object[0x77] != 0,
            weave: object[0x6B],
            bounces: object[0x63],
            damage: object[0x6C],
            attacker: who(0x70),
            partner: slot(word(object, 0x6E)),
            falling: object[0x7B],
            dodges: own && object[0x6D] != 0,
            pair: kept(own, 0x5D),
            other: slot(word(object, 0x5E)).filter(|_| own && object[0x5D] != 0),
            told: own && object[0x58] != 0,
            chosen: ((fiery || twin || object[0] == enemy::clawed::KIND)
                && word(object, 0x72) == 0xB880)
                .into(),
            keeps: (fiery || twin) && object[0x74] != 0,
            pause: kept(fiery, 0x68),
            lay: (fiery || twin) && object[0x4B] & 1 != 0,
            waited: twin && object[0x7A] & 1 != 0,
            warned: own && object[0x56] & 1 != 0,
            still: if own && object[0x30] == 0xA {
                [word(object, 0x54), object[0x76].into()]
            } else {
                [0; 2]
            },
        },
        timer: object[0x62],
        animation: common.animation,
        strength: object[0x34],
        struck: object[0x37],
        toucher: common.toucher,
        target: common.target,
        place: common.place,
        speed: common.speed,
        screen: common.screen,
        boxes: common.boxes,
        energy: common.energy,
        visible: common.visible,
        animated: common.animated,
        frame: common.frame,
        steps: common.steps,
        left_steps: common.left_steps,
        stays: common.stays,
        shadow: common.shadow,
        no_shadow: common.no_shadow,
        behind: common.behind,
        in_front: common.in_front,
        on_screen: common.on_screen,
        solid: common.solid,
        attributes: common.attributes,
        done: common.done,
        behavior: common.behavior,
        drop: kept(own, 0x41),
        ..Enemy::new(object[0], common.doing)
    }
}

/// Whether an object that we do not have breaks in this step: it goes away, or begins to do something else.
fn breaks(before: &[u8], ram: &[u8]) -> bool {
    const ENEMIES: usize = 32;
    (0..ENEMIES).any(|index| {
        let [was, now] = [before, ram].map(|ram| read_other(ram, index));
        let state = OTHERS + index * 0x80 + 0x30;
        was.is_some() && !is_ours(&was) && (now.is_none() || before[state] != ram[state])
    })
}

fn is_ours(other: &Option<Enemy>) -> bool {
    other.is_some_and(|enemy| enemy.doing != Doing::Foreign)
}

/// Whether the second player has called the police.
const POLICE_BY_SECOND: usize = 0xFA1C;

/// What the player will find in the next step.
fn obstacles(ram: &[u8]) -> Vec<Obstacle> {
    let objects = ram[OTHERS..].chunks_exact(0x80).take(OBJECTS);
    objects
        .filter(|object| object[0x3A] & 1 != 0)
        .map(|object| Obstacle {
            kind: object[0],
            x: word(object, 0x10) as i16,
            depth: word(object, 0x14) as i16,
            moving: long(object, 0x1C) != 0,
        })
        .collect()
}

/// How many steps were like the original, and the first differences.
#[derive(Default)]
struct Tally {
    steps: u32,
    wrong: u32,
    run: u32,
    longest: u32,
    begun: u32,
    states: BTreeMap<String, u32>,
    waits: BTreeMap<&'static str, u32>,
}

impl Tally {
    fn wait(&mut self, why: &'static str) {
        *self.waits.entry(why).or_insert(0) += 1;
        self.run = 0;
    }

    /// Counts a step. Says whether both are the same.
    fn compare<T: Debug + PartialEq>(
        &mut self,
        name: String,
        what: String,
        ours: &T,
        theirs: &T,
    ) -> bool {
        self.steps += 1;
        self.run += 1;
        self.longest = self.longest.max(self.run);
        *self.states.entry(name).or_insert(0) += 1;
        let same = ours == theirs;
        if !same {
            self.wrong += 1;
            self.run = 0;
            if self.wrong <= 12 {
                println!("{what}\n  ours   {ours:x?}\n  theirs {theirs:x?}");
            }
        }
        same
    }

    fn print(&self, who: &str) {
        let Self { steps, wrong, longest, begun, states, waits, .. } = self;
        println!(
            "{who}: {steps} steps played, up to {longest} in a row, begun {begun} times; {wrong} differ"
        );
        println!("  what they did: {states:?}");
        println!("  left out because of: {waits:?}");
    }
}

/// What does not change in a round.
struct Known {
    players: Rules,
    enemies: enemy::Rules,
    ground: Ground,
}

/// The buttons are those that the original used in each step, and the camera and the objects that we do not have are
/// its own. All the rest is ours for as long as it does things that we have; then we wait, and begin again from the
/// original.
pub fn play(rom: &Rom, path: &str) -> Result<(), Box<dyn Error>> {
    let mut file = BufReader::new(File::open(path)?);
    let (mut ram, mut before) = (vec![0; RAM], vec![0; RAM]);
    let mut known: Option<Known> = None;
    let mut world: Option<World> = None;
    // Whether the player of our world goes on from the step before.
    let mut playing = false;
    // The player has just called the police.
    let mut called = false;
    let mut last = None;
    let (mut player, mut enemies) = (Tally::default(), Tally::default());
    let mut progress: Option<Progress> = None;
    let mut fades = None;
    let mut wrong = 0;
    // The record before was a part of a step.
    let mut used = None;
    loop {
        if used != last {
            std::mem::swap(&mut ram, &mut before);
            used = last;
        }
        if file.read_exact(&mut ram).is_err() {
            break;
        }
        if ram[MODE] != PLAYING {
            (world, last) = (None, None);
            if let Some(progress) = progress.take() {
                progress.print();
                wrong += progress.wrong;
            }
            continue;
        }
        let round = word(&ram, ROUND);
        if known.as_ref().is_none_or(|known| known.ground.round != round) {
            known = Some(Known {
                players: Rules::read(rom, ram[PLAYER + 0x50])?,
                enemies: enemy::Rules::read(rom)?,
                ground: Ground::read(rom, round)?,
            });
        }
        let count = word(&ram, COUNT);
        if let Some(known) = &known
            && ram[FADE_IN] != 0
            && ram[DONE] == 1
            && fades != Some(count)
        {
            fades = Some(count);
            match &mut progress {
                Some(progress) => progress.fade(&ram, &known.ground),
                None if round < ROUNDS_LIKE_THE_FIRST => {
                    progress = Progress::new(rom, &ram, &known.ground)?;
                }
                None => {}
            }
            // What is there from another round does not count.
            before.copy_from_slice(&ram);
        }
        let camera = CAMERA.map(|at| word(&ram, at) as i16);
        let around = |ground, obstacles, now: &[u8]| Around {
            ground,
            obstacles,
            camera,
            steps: count,
            easy: word(&ram, LEVEL) == 0,
            police: read_police(now),
            alone: now[ALONE[0]] != 0
                || word(now, ROUND) == 6 && ALONE[1..].iter().any(|at| now[*at] != 0),
        };
        // Each step waits twice for the picture: when the players have acted, and when the other objects have.
        if ram[DONE] == PLAYERS_DONE && last != Some((count, PLAYERS_DONE)) {
            let follows = last == Some((count.wrapping_sub(1), 1));
            // Sometimes a part ends just when the picture does, and is not recorded.
            let half = last.is_some() && !follows;
            last = Some((count, PLAYERS_DONE));
            let object = &ram[PLAYER..PLAYER + 0x80];
            if let Some(progress) = &mut progress {
                if half {
                    progress.pass(&ram);
                    progress.stage.loader.unpack();
                } else {
                    progress.first(&before, &ram, count);
                }
            }
            let Some(Known { players, ground, .. }) = &known else { continue };
            let theirs = read(&ram, 0);
            let ours = world.as_mut().filter(|_| follows);
            match (theirs, ours) {
                (Ok(theirs), Some(world)) if playing => {
                    let (map, width) = ground.map();
                    if ram[GROUND..GROUND + map.len()] != *map
                        || word(&ram, GROUND_WIDTH) as usize != width
                    {
                        return Err("the floor is another one".into());
                    }
                    let obstacles = obstacles(&before);
                    let pad = Pad { held: object[0x54], pressed: object[0x55] };
                    let calls = world.player.calls;
                    world.move_player(players, pad, &around(ground, &obstacles, &before));
                    called = world.player.calls != calls;
                    let what = format!("player, step {count}: {pad:x?}");
                    if !player.compare(format!("{:?}", theirs.state), what, &world.player, &theirs)
                    {
                        world.player = theirs;
                    }
                }
                (theirs, world) => {
                    playing = theirs.is_ok();
                    player.wait(theirs.err().unwrap_or("nothing: we begin"));
                    player.begun += u32::from(playing);
                    let Ok(theirs) = theirs else { continue };
                    if let Some(world) = world {
                        world.player = theirs
                    };
                }
            }
        } else if ram[DONE] == 1 && last == Some((count, PLAYERS_DONE)) {
            last = Some((count, 1));
            // Both parts of the step are here only now.
            let Some(Known { enemies: rules, ground, .. }) = &known else { continue };
            let acted = read(&before, 0);
            let Ok(theirs) = read(&ram, 0).and_then(|theirs| acted.map(|_| theirs)) else {
                (world, playing) = (None, false);
                if let Some(progress) = &mut progress {
                    progress.pass(&ram);
                }
                continue;
            };
            let ours = world.get_or_insert(World::new(theirs));
            if let Ok(acted) = acted {
                ours.player = acted
            }
            ours.random = long(&before, RANDOM) as u32;
            ours.thrown = std::array::from_fn(|i| slot(word(&before, THROWN + 2 * i)));
            let mut foreign = false;
            let called = std::mem::take(&mut called);
            for (index, other) in ours.others.iter_mut().enumerate() {
                let mut now = read_other(&before, index);
                if let Some(wind) = &mut now
                    && (wind.kind == thing::kind::WIND && wind.doing != Doing::Appear
                        || wind.kind == beach::RAIN
                            && (wind.doing, wind.part) == (Doing::Appear, 0))
                {
                    // The picture has moved in this step, and the wind has not seen it yet.
                    wind.pace = word(&before, WAS_SEEN);
                }
                if !is_ours(&now) {
                    if now.is_none() && is_ours(other) {
                        println!("enemy {index}, step {count}: gone\n  ours   {other:x?}");
                        enemies.wrong += 1;
                    }
                    foreign |= now.is_some() && index < 32;
                    *other = now;
                } else if !is_ours(other) {
                    enemies.begun += 1;
                    if called {
                        println!("enemy {index}, step {count}: the police is not here");
                        enemies.wrong += 1;
                    }
                    *other = now;
                } else if *other != now {
                    // The player only leaves messages.
                    let mut told = *other;
                    if let (Some(told), Some(now)) = (&mut told, now) {
                        told.struck = now.struck;
                        if called && matches!(told.kind, thing::kind::WIND | beach::RAIN) {
                            // The picture is already where the scene begins.
                            told.pace = now.pace;
                        }
                    }
                    if told != now && called {
                        // The player who calls changes them all.
                        println!(
                            "enemy {index}, step {count}: called\n  ours   {other:x?}\n  theirs {now:x?}"
                        );
                        enemies.wrong += 1;
                    } else if told != now {
                        enemies.wait("changed by the original");
                    }
                    *other = now;
                }
            }
            ours.police = read_police(&before);
            ours.stage = match &progress {
                Some(progress) => progress.stage.clone(),
                None => Progress::stage_of(&before),
            };
            ours.stage.knocked = before[KNOCKED];
            ours.stage.wind = before[WIND] != 0;
            ours.stage.wave = before[WAVE];
            ours.stage.rain = (before[RAIN], before[RAIN + 1]);
            ours.stage.lift.moves = before[RISES] != 0;
            ours.stage.named = word(&before, NAMED) != 0;
            if ours.police.is_some() {
                // The car waits for its cells, whichever they are.
                let waits = long(&before, PIECES) != 0;
                ours.stage.loader.queue = if waits { vec![(0, 0, 1)] } else { Vec::new() };
            }
            let obstacles = obstacles(&before);
            let around = around(ground, &obstacles, &before);
            let acting: Vec<bool> = ours.others.iter().map(is_ours).collect();
            let foreigners: Vec<bool> =
                ours.others.iter().map(|other| other.is_some() && !is_ours(other)).collect();
            for (index, foreigner) in foreigners.iter().enumerate() {
                // Those that have just been made act in this same step.
                if is_ours(&ours.others[index]) {
                    ours.act(index, rules, &around);
                } else {
                    if ours.others[index].is_none() {
                        // Nothing acts, but what was there will not be drawn.
                        ours.act(index, rules, &around);
                    }
                    let boxes = ours.others[index].map(|other| other.boxes);
                    let mut now = read_other(&ram, index);
                    // Those that we do not have count for the round too.
                    if *foreigner
                        && let Some(lost) = read_other(&before, index)
                        && (0x20..0x2B).contains(&lost.kind)
                        && lost.kind != THROWN_KIND
                        && now.is_none_or(|now| now.kind != lost.kind)
                    {
                        ours.lose(rules, round, &lost);
                        // The round may have put another one there.
                        now = None;
                    }
                    if *foreigner && now.is_some() {
                        ours.cast_shadow(index);
                    }
                    ours.others[index] = now
                        .filter(|now| *foreigner || now.doing == Doing::Foreign)
                        .map(|other| Enemy {
                            boxes: boxes.unwrap_or(other.boxes),
                            doing: Doing::Foreign,
                            ..other
                        });
                    // One that has just been made acts too, if it is after the one that made it.
                    if !*foreigner
                        && let Some(new) = &mut ours.others[index]
                        && std::mem::take(&mut new.shadow)
                    {
                        ours.cast_shadow(index);
                    }
                    // It may have touched the player.
                    if theirs.other == Some(Who::Other(index as Slot)) {
                        let player = &mut ours.player;
                        if player.other != theirs.other || player.contact != theirs.contact {
                            (player.contact, player.message) = (theirs.contact, theirs.message);
                            player.other = theirs.other;
                        }
                    }
                }
            }
            // They are drawn after the police goes.
            ours.draw(rules, &Around { police: read_police(&ram), ..around });
            // The objects that are not ours choose too, and then ours find other random numbers.
            let theirs_random = long(&ram, RANDOM) as u32;
            let mut later = ours.random;
            let others_chose = foreign
                && later != theirs_random
                && (0..16).any(|_| {
                    enemy::random(&mut later);
                    later == theirs_random
                });
            // The round puts these ones, and not another object.
            let mut put = [false; OBJECTS];
            if progress.is_some() && ours.stage.phase == Phase::Next {
                for index in 0..ENEMIES {
                    put[index] =
                        ours.others[index].is_some() && !foreigners[index] && !acting[index];
                    if put[index] {
                        ours.others[index] = None;
                    }
                }
            }
            let stops = match &mut progress {
                Some(progress) => {
                    progress.stage = ours.stage.clone();
                    progress.second(&ram, count, &mut ours.others, ground)
                }
                None => [&before, &ram].map(|ram| word(ram, SCRIPT)) == STOPS,
            };
            if stops {
                ours.come_back(&around);
            }
            // Those of the original make others too.
            let made = |index: &usize| {
                let new = [ours.others[*index], read_other(&ram, *index)];
                let comes = progress.is_some()
                    && new.iter().flatten().any(|new| new.doing == Doing::Arrive);
                (!foreigners.contains(&true) || comes) && new.iter().any(is_ours)
            };
            let compared: Vec<usize> =
                (0..OBJECTS).filter(|index| acting[*index] || put[*index] || made(index)).collect();
            for index in compared {
                let now = read_other(&ram, index);
                let was = read_other(&before, index).map_or(Doing::Foreign, |enemy| enemy.doing);
                let what = format!("enemy {index}, step {count}: {was:?} foreign {foreign}");
                if let (None, Some(ours), Some(now)) =
                    (&progress, &mut ours.others[index], read_other(&ram, index))
                    // An axe is made and has its cells in the same step.
                    && (was == Doing::Arrive || was == Doing::Foreign && now.kind == enemy::kind::JUGGLER + 1)
                {
                    // The program does not find the cells of an enemy that is not in its lists.
                    ours.attributes = now.attributes;
                }
                // What something leaves is not read for the things that we do not have.
                if let (Some(ours), Some(now)) = (&mut ours.others[index], &now)
                    && now.doing == Doing::Foreign
                {
                    ours.drop = now.drop;
                }
                // Another object may have taken its place.
                let now = now.filter(|now| {
                    ours.others[index].is_some() || now.doing != Doing::Foreign || put[index]
                });
                // The car and the fire of the police.
                let of_scene = |other: &Option<Enemy>| {
                    other.is_some_and(|other| matches!(other.doing, Doing::Drive | Doing::Burn))
                };
                if of_scene(&ours.others[index]) || of_scene(&now) {
                    enemies.wait("the scene of the police, which only `game` compares");
                } else if others_chose && ours.others[index] != now {
                    enemies.wait("another object chose first");
                } else if progress.is_none()
                    && index < ENEMIES
                    && ours.others[index].is_none()
                    && now.is_some_and(|now| matches!(now.doing, Doing::Arrive | Doing::Appear))
                {
                    enemies.wait("the round puts it");
                } else if ours.others[index] != now && was == Doing::Fly && breaks(&before, &ram) {
                    enemies.wait("a weapon broke an object that is not ours");
                } else {
                    enemies.compare(format!("{was:?}"), what, &ours.others[index], &now);
                }
                ours.others[index] = now;
            }
            if playing && ours.player != theirs {
                player.wait("moved by another object");
                if !foreign {
                    println!(
                        "player, step {count}: after\n  ours   {:x?}\n  theirs {theirs:x?}",
                        ours.player
                    );
                    player.wrong += 1;
                }
            }
            ours.player = theirs;
            playing = !theirs.has_fallen() && !theirs.is_lost();
        }
    }
    player.print("the player");
    enemies.print("the enemies");
    if let Some(progress) = progress {
        progress.print();
        wrong += progress.wrong;
    }
    wrong += player.wrong + enemies.wrong;
    if player.steps > 0 && wrong == 0 { Ok(()) } else { Err("it is not the same".into()) }
}
