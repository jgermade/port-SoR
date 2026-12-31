//! The enemy at the end of the first round, and its boomerang, and what those of other rounds share with it.
//!
//! The program has four of these enemies, which share most of their code; the others are in [`super::clawed`],
//! [`super::fiery`] and [`super::twins`]. The states of the first one are at `$016CE4`, and those of the boomerang at `$017262`. When it is alone it follows plans: it goes round the player, throws
//! the boomerang, and waits for it to come back.

use super::{
    DEPTH, Doing, Enemy, HEIGHT, LAST, Rules, STAND, Scene, Touch, Who, X, clawed, fiery, noise,
    thing, twins,
};
use crate::{
    DataError,
    player::{Contact, Fighter, ONE, Slot, set_whole, whole},
    rom::Rom,
    stage::flag,
};

/// The enemy of the first round.
pub const KIND: u8 = 0x56;
/// What it throws.
pub const BOOMERANG: u8 = 0x96;
/// The animations of both.
pub(super) const ANIMATIONS: u32 = 0x2_E8B4;

/// The first of the four kinds that share the tables, which have a value for each one.
const FIRST: u8 = 0x55;
const HERE: usize = 4;
const STRENGTHS: u32 = 0x1_7F26;
const ENERGIES: u32 = 0x1_7F2A;
const POINTS: u32 = 0x1_6564;
/// How far from the player it is when it is held or thrown, by the message of the player.
const HELD_AT: [(u8, u32); 5] =
    [(1, 0x1_7D76), (2, 0x1_7DB0), (5, 0x1_7DF4), (6, 0x1_7E90), (7, 0x1_7ED6)];
/// How it moves in some moments of being thrown, along and up.
const MOVED: u32 = 0x1_68A4;
/// Where the boomerang is in the hands: for each animation a place in this same table, and there a number by frame.
const IN_HANDS: u32 = 0x1_7494;
const IN_HANDS_SIZE: usize = 0x54;
/// Along, across, up, and the animation of the boomerang.
const HANDS: u32 = 0x1_73A0;

/// Its cells and colors.
pub(super) const LOOKS: u16 = 0x225C;
/// The furthest place across the street.
const EDGE: i32 = 0x70;
/// The boomerang takes one of the places before this one.
pub(super) const PLACES: usize = 49;

/// Places in the table of animations.
const STRIKE: u8 = 4;
const HURT: u8 = 8;
const HELD: u8 = 0xC;
const HELD_BEHIND: u8 = 0x10;
pub(super) const LIFTED: u8 = 0x14;
const FALLING: u8 = 0x18;
const LYING: u8 = 0x1C;
const UPSIDE_DOWN: u8 = 0x20;
const TURN: u8 = 0x24;
const WALK: u8 = 0x28;
const READY: u8 = 0x2C;
const AIM: u8 = 0x30;
const THROW: u8 = 0x34;
const IN_HAND: u8 = 0x38;
const FLYING: u8 = 0x40;

/// Bits of [`Memory::hold`]: the player is near enough to hold it, and which way.
mod hold {
    pub const NEAR: u8 = 1;
    pub const FRONT: u8 = 1 << 1;
    pub const BEHIND: u8 = 1 << 2;
    pub const THROWN: u8 = 1 << 3;
}

/// Values of [`Memory::plan`].
mod plan {
    pub const START: u8 = 0;
    pub const READY: u8 = 1;
    pub const TURN: u8 = 2;
    pub const WALK: u8 = 3;
    pub const GO_BACK: u8 = 4;
    pub const LINE_UP: u8 = 5;
    pub const AIM: u8 = 6;
    pub const CATCH: u8 = 7;
    pub const CHARGE: u8 = 8;
    pub const COME_IN: u8 = 9;
}

/// What is not the same for each of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Values {
    strength: u8,
    energy: u8,
    points: u8,
    held_at: [(u8, i8); 5],
    moved: [[i8; 2]; 5],
}

impl Values {
    fn read(rom: &Rom, place: u32) -> Result<Self, DataError> {
        let byte = |address| rom.u8(address).ok_or(DataError { address });
        let mut held_at = HELD_AT.map(|(message, _)| (message, 0));
        for (held, (_, address)) in held_at.iter_mut().zip(HELD_AT) {
            held.1 = byte(address + place)? as i8;
        }
        let mut moved = [[0; 2]; 5];
        for (at, moved) in (MOVED + 2 * place..).step_by(8).zip(&mut moved) {
            *moved = [byte(at)? as i8, byte(at + 1)? as i8];
        }
        Ok(Self {
            strength: byte(STRENGTHS + place)?,
            energy: byte(ENERGIES + place)?,
            points: byte(POINTS + place)?,
            held_at,
            moved,
        })
    }
}

/// What the ROM says about them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Tables {
    /// From [`FIRST`] on.
    values: [Values; HERE],
    in_hands: [u8; IN_HANDS_SIZE],
    hands: [[u8; 4]; 14],
}

impl Tables {
    pub fn read(rom: &Rom) -> Result<Self, DataError> {
        let mut hands = [[0; 4]; 14];
        for (address, hand) in (HANDS..).step_by(4).zip(&mut hands) {
            *hand = rom.array(address).ok_or(DataError { address })?;
        }
        Ok(Self {
            values: [
                Values::read(rom, 0)?,
                Values::read(rom, 1)?,
                Values::read(rom, 2)?,
                Values::read(rom, 3)?,
            ],
            in_hands: rom.array(IN_HANDS).ok_or(DataError { address: IN_HANDS })?,
            hands,
        })
    }

    fn of(&self, kind: u8) -> &Values {
        &self.values[usize::from(kind.wrapping_sub(FIRST)) % HERE]
    }

    /// Where the boomerang is while its owner does something, if it is seen.
    fn hand(&self, owner: &Enemy) -> Option<[u8; 4]> {
        let list = *self.in_hands.get(usize::from(owner.animation / 2))?;
        let place = usize::from(list) + usize::from(owner.frame);
        let number = *self.in_hands.get(place).filter(|_| list != 0)?;
        self.hands.get(usize::from(number)).copied()
    }
}

/// What the enemies of the end of a round, and what they throw, remember.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Memory {
    /// How much it hurts, which for others is [`Enemy::strength`].
    pub strength: u8,
    /// How high the floor is, with 16 bits of fraction.
    pub floor: i32,
    /// How far the player is along and across, and whether that is to the left and to the back.
    pub far: [u16; 2],
    /// See [`Self::far`].
    pub side: [bool; 2],
    /// Bits: the player is near enough to hold it, holds it from the front or from behind, or throws it.
    pub hold: u8,
    /// Which part of what it does alone.
    pub plan: u8,
    /// Steps of that part.
    pub wait: u8,
    /// Steps to come into the picture. For the twins, what they tell the player whom they have.
    pub coming: u8,
    /// The player is near.
    pub near: bool,
    /// The player cannot be hit now.
    pub barred: bool,
    /// Steps that it goes to the front, and then to the back. For the boomerang, those that it goes away.
    pub weave: u8,
    /// Times that it still has to touch the floor.
    pub bounces: u8,
    /// What it has to lose, and who hurt it.
    pub damage: u8,
    /// See [`Self::damage`].
    pub attacker: Option<Who>,
    /// The boomerang, or whose it is.
    pub partner: Option<Slot>,
    /// Steps that the boomerang falls after being hit. For the twins, a bit says whether they throw.
    pub falling: u8,
    /// It has already stood still for the police that is here.
    pub warned: bool,
    /// Steps until the fire of the police hurts it, and until it is on the floor.
    pub still: [u16; 2],
    /// Nothing hurts it now, because it is avoiding who jumps to it.
    pub dodges: bool,
    /// Which one of two it is, or 0 if it is the only one, and where the other one is.
    pub pair: u8,
    /// See [`Self::pair`].
    pub other: Option<Slot>,
    /// The other one has already told everybody that both have no energy.
    pub told: bool,
    /// The player that the one with claws, the one with fire or a twin has chosen.
    pub chosen: u8,
    /// The one with fire goes on with that one until it has run, and a twin until it stops.
    pub keeps: bool,
    /// Steps until the one with fire does something else.
    pub pause: u8,
    /// The one with fire, or a twin, was on the floor before this.
    pub lay: bool,
    /// The twin who throws has already waited once.
    pub waited: bool,
}

/// What the values of the program are for each kind.
pub(super) fn own(kind: u8) -> &'static [(u8, Doing)] {
    use Doing::*;
    match kind {
        KIND | clawed::KIND | fiery::KIND | twins::KIND => &[
            (0, Arrive),
            (1, Decide),
            (2, Hit),
            (3, Hurt),
            (4, Held),
            (5, Sprawl),
            (6, Overturned),
            (7, Lifted),
            (8, Rolled),
            (9, Choke),
            (0xA, Stop),
        ],
        clawed::CLAWS | clawed::ECHO => &[(0, Carried)],
        fiery::FIRE => &[(0, Carried), (1, Fly)],
        BOOMERANG => &[(0, Carried), (1, Fly), (2, ComeBack), (3, Bounce)],
        _ => &[],
    }
}

/// Whether a kind is one of these enemies, or of what they have.
pub fn is_here(kind: u8) -> bool {
    is_boss(kind) || matches!(kind, BOOMERANG | clawed::CLAWS | clawed::ECHO | fiery::FIRE)
}

/// Whether a kind is one of these enemies.
pub fn is_boss(kind: u8) -> bool {
    matches!(kind, KIND | clawed::KIND | fiery::KIND | twins::KIND)
}

/// Whom one of these enemies looks at in the rest of a step: the player, or what has just hit it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Seen {
    pub place: [i32; 3],
    pub speed: [i32; 3],
    pub left: bool,
    /// It hits from the air.
    pub jumps: bool,
}

/// Whether the rest of the step is still to be done.
type Goes = bool;
const ENDS: Goes = false;
const GOES: Goes = true;

impl Enemy {
    pub(super) fn act_as_boss(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        let twin = self.kind == twins::KIND;
        if twin {
            // It only hurts when it hits.
            self.strength = 0;
        }
        if self.doing != Doing::Arrive && !scene.player.counted && !scene.mate.counted {
            self.animated = false;
            return true;
        }
        self.animated = true;
        if self.stops_for_police(scene) {
            return true;
        }
        let left = self.leave_knocked(scene);
        if core::mem::replace(&mut scene.stage.knocked, left) != 0
            && matches!(self.doing, Doing::Decide | Doing::Hit | Doing::Stop)
        {
            self.fall_over(rules, scene.around.ground.round != LAST, 3);
            return true;
        }
        let clawed = self.kind == clawed::KIND;
        if clawed {
            self.stop_dodging();
        }
        let fiery = self.kind == fiery::KIND;
        if fiery {
            // It only hurts when it falls on somebody.
            self.strength = 0;
        }
        if twin && self.doing == Doing::Arrive && self.waits_for_cells(scene) {
            return true;
        }
        match self.doing {
            Doing::Arrive => self.begin_as_boss(rules, scene),
            Doing::Decide if twin => self.plan_as_twin(rules, scene),
            Doing::Hit if twin => self.strike_as_twin(rules, scene),
            Doing::Decide if clawed => self.plan_with_claws(rules, scene),
            Doing::Hit if clawed => self.strike_with_claws(rules, scene),
            Doing::Decide if fiery => self.plan_with_fire(rules, scene),
            Doing::Hit if fiery => self.strike_with_fire(rules, scene),
            Doing::Overturned if fiery => self.fall_on_player(rules, scene),
            Doing::Lifted if fiery => self.fall_from_behind(rules, scene),
            Doing::Rolled if fiery => self.fall_to_front(rules, scene),
            Doing::Decide => self.plan(rules, scene),
            Doing::Hit => self.punch_as_boss(rules, scene),
            Doing::Hurt => self.fly_back(rules, scene),
            Doing::Held => self.be_held(rules, scene),
            Doing::Sprawl => return self.sprawl(rules, scene),
            Doing::Overturned => self.be_overturned(rules, scene),
            Doing::Lifted => self.be_lifted(rules, scene),
            Doing::Rolled => self.be_rolled(rules, scene),
            Doing::Choke => self.choke(rules, scene),
            Doing::Stop => self.wait_for_fire(rules, scene),
            _ => {}
        }
        true
    }

    /// Whether the police has just come, and it stands still where it is.
    fn stops_for_police(&mut self, scene: &Scene) -> bool {
        /// Until the fire comes, or the rockets of the second player.
        const STEPS: [u16; 2] = [300, 390];
        const IN_THE_AIR: u16 = 20;
        let Some(police) = scene.around.police else {
            self.boss.warned = false;
            return false;
        };
        if self.doing == Doing::Arrive
            || core::mem::replace(&mut self.boss.warned, true)
            || self.doing == Doing::Stop
            || self.energy <= 0
        {
            return false;
        }
        self.boss.attacker = Some(Who::Player(police.by_second.into()));
        self.boss.still = [STEPS[usize::from(police.by_second)], IN_THE_AIR];
        (self.boss.hold, self.boss.plan, self.boss.near) = (0, plan::START, false);
        self.boss.pause = 0;
        (self.doing, self.animated) = (Doing::Stop, false);
        true
    }

    /// What is left of [`crate::stage::Stage::knocked`] for the other one, if there are two.
    fn leave_knocked(&self, scene: &Scene) -> u8 {
        match self.boss.pair {
            0 => 0,
            pair => scene.stage.knocked & !(1 << (pair - 1)),
        }
    }

    /// The nearest of the players. Each one of two enemies prefers one of them, but the program only looks at whether
    /// the other player is near. Nobody else while it is held.
    pub(super) fn choose_player(&self, scene: &Scene) -> u8 {
        const NEAR: u16 = 0x78;
        let [first, second] = [0, 1].map(|seat| scene.see_fighter(seat));
        if self.boss.hold != 0 {
            return self.target;
        }
        if !(first.counted && second.counted) {
            return u8::from(second.counted);
        }
        let far = [first, second]
            .map(|player| whole(player.place[X]).wrapping_sub(whole(self.place[X])).unsigned_abs());
        let other = usize::from(self.boss.pair == 1);
        match self.boss.pair {
            0 => u8::from(far[1] < far[0]),
            _ if far[other] < NEAR => 1 - other as u8,
            _ if far[1 - other] < NEAR => other as u8,
            _ => u8::from(far[1] < far[0]),
        }
    }

    /// Two come at once, and the second one finds the first one.
    fn find_other(&mut self, scene: &mut Scene) {
        const ENEMIES: usize = 32;
        let slot = scene.index;
        let others = scene.others.iter_mut().enumerate().take(ENEMIES);
        let mut others = others.filter_map(|(i, other)| Some((i, other.as_mut()?)));
        if let Some((i, other)) = others.find(|other| other.1.kind == self.kind) {
            (self.boss.pair, self.boss.other) = (2, Some(i as Slot));
            (other.boss.pair, other.boss.other) = (1, Some(slot));
        }
    }

    /// The other one is alone from now on.
    fn leave_other(&self, scene: &mut Scene) {
        let other = self.boss.other.filter(|_| self.boss.pair != 0);
        if let Some(other) = other.and_then(|slot| scene.others[usize::from(slot)].as_mut()) {
            (other.boss.pair, other.boss.other, other.behavior) = (0, None, 0);
        }
    }

    /// Whether the other one of two has energy.
    fn has_other(&self, scene: &Scene) -> bool {
        let other = self.boss.other.filter(|_| self.boss.pair != 0);
        other.and_then(|slot| scene.others[usize::from(slot)]).is_some_and(|other| other.energy > 0)
    }

    /// The fire hurts it wherever it is.
    fn wait_for_fire(&mut self, rules: &Rules, scene: &mut Scene) {
        const DAMAGE: i16 = 10;
        let [steps, in_the_air] = &mut self.boss.still;
        if *steps > 0 {
            *steps -= 1;
            if *in_the_air > 0 {
                *in_the_air -= 1;
                if *in_the_air == 0 {
                    self.place[HEIGHT] = self.boss.floor;
                    self.begin(rules, STAND, self.left());
                }
            }
            return;
        }
        self.energy -= DAMAGE;
        if self.energy <= 0 {
            self.cry_as_boss(scene);
        }
        self.fall_over(rules, self.left(), if self.energy <= 0 { 4 } else { 3 });
    }

    fn begin_as_boss(&mut self, rules: &Rules, scene: &mut Scene) {
        const EASIEST: u8 = 0;
        const HARD: u8 = 2;
        const HARDEST: u8 = 3;
        let level = scene.stage.level;
        let Values { mut strength, mut energy, .. } = *rules.boss.of(self.kind);
        match level {
            EASIEST => strength /= 2,
            HARD.. => strength *= 2,
            _ => {}
        }
        if level >= HARDEST {
            energy += 5;
        }
        // In a game with two there can be more than one.
        self.behavior &= !0x80;
        if self.behavior != 0 {
            self.find_other(scene);
        }
        self.target = match self.kind {
            clawed::KIND => self.choose_for_claws(scene).0,
            fiery::KIND => self.choose_with_fire(scene),
            twins::KIND => self.choose_as_twin(scene),
            _ => self.choose_player(scene),
        };
        scene.turn_to(self.target);
        if scene.stage.flags & flag::LAST != 0 {
            self.behavior = 0;
        } else {
            strength += 2;
            energy += if scene.around.ground.round == LAST { 2 } else { 0 };
        }
        (self.visible, self.animated, self.stays) = (true, true, true);
        (self.energy, self.strength, self.boss.strength) = (energy.into(), strength, strength);
        if self.kind == fiery::KIND {
            self.strength = 0;
        }
        self.boss.floor = self.place[HEIGHT];
        self.attributes = LOOKS;
        if self.kind == twins::KIND {
            self.strength = 0;
            self.begin_as_twin(scene);
        }
        if self.kind == clawed::KIND {
            self.speed[X] = -ONE;
        }
        self.doing = Doing::Decide;
        self.begin(rules, STAND, false);
    }

    /// Falls because a player comes back, or because of the fire of the police.
    fn fall_over(&mut self, rules: &Rules, left: bool, speed: i32) {
        self.speed = [if left { speed } else { -speed } * ONE, 0, -5 * ONE];
        (self.boss.bounces, self.timer, self.boss.plan) = (2, 0x1E, plan::START);
        (self.doing, self.animated, self.boss.still) = (Doing::Hurt, true, [0; 2]);
        self.begin(rules, HURT, left || self.boss.side[X]);
        self.slide_on();
    }

    pub(super) fn stand_still(&mut self) {
        self.speed = [0; 3];
    }

    /// Begins an animation looking at the player.
    pub(super) fn turn(&mut self, rules: &Rules, animation: u8) {
        self.begin(rules, animation, self.boss.side[X]);
    }

    /// Goes on with what it does alone.
    pub(super) fn be_alone(&mut self, rules: &Rules) {
        self.doing = Doing::Decide;
        self.turn(rules, STAND);
    }

    /// Moves without leaving the street.
    pub(super) fn slide_on(&mut self) {
        self.place[X] = self.place[X].wrapping_add(self.speed[X]);
        let depth = self.place[DEPTH].wrapping_add(self.speed[DEPTH]);
        self.place[DEPTH] = depth.clamp(0, EDGE * ONE);
        let height = self.place[HEIGHT].wrapping_add(self.speed[HEIGHT]);
        // Without sign: what is above the picture goes to the floor.
        self.place[HEIGHT] = (height as u32).min(self.boss.floor as u32) as i32;
    }

    pub(super) fn is_down(&self) -> bool {
        whole(self.place[HEIGHT]) == whole(self.boss.floor)
    }

    /// Whom the program goes on with after [`Self::suffer_as_boss`].
    pub(super) fn seen(&self, scene: &Scene, touch: Touch) -> Seen {
        if let (Touch::Thrown(true), Some(Who::Other(slot))) = (touch, self.toucher)
            && let Some(Enemy { place, speed, animation, .. }) = scene.others[usize::from(slot)]
        {
            return Seen { place, speed, left: animation & 2 != 0, jumps: false };
        }
        let Fighter { place, speed, animation, .. } = *scene.player;
        Seen { place, speed, left: animation & 2 != 0, jumps: clawed::jumps(scene.player) }
    }

    /// How far a place is, along or across.
    pub(super) fn see(&mut self, i: usize, place: i16) {
        let far = place.wrapping_sub(whole(self.place[i]));
        (self.boss.side[i], self.boss.far[i]) = (far < 0, far.unsigned_abs());
    }

    pub(super) fn see_player(&mut self, scene: &Scene) {
        for i in [X, DEPTH] {
            self.see(i, whole(scene.player.place[i]));
        }
        self.animation = self.animation & !2 | u8::from(self.boss.side[X]) << 1;
    }

    /// Whether the player cannot be hit now.
    pub(super) fn see_whether_barred(&mut self, scene: &Scene) {
        self.boss.barred = scene.player.hurt
            || scene.player.safe.is_some()
            || matches!(scene.player.state as u8, 0x5A..=0x5F);
    }

    fn attacker_x(&self, scene: &Scene) -> i16 {
        match self.boss.attacker {
            Some(Who::Player(seat)) => whole(scene.see_fighter(seat).place[X]),
            Some(Who::Other(slot)) => {
                scene.others[usize::from(slot)].map_or(0, |other| whole(other.place[X]))
            }
            None => 0,
        }
    }

    /// What it has in common in most of what it does. `None` if that is all in this step.
    pub(super) fn suffer_as_boss(&mut self, rules: &Rules, scene: &mut Scene) -> Option<Touch> {
        if self.take_damage(rules, scene) == ENDS || self.obey(rules, scene) == ENDS {
            return None;
        }
        self.touch_as_boss(rules, scene)
    }

    /// Loses what the step before says.
    fn take_damage(&mut self, rules: &Rules, scene: &mut Scene) -> Goes {
        let damage = core::mem::take(&mut self.boss.damage);
        if damage == 0 || self.boss.dodges {
            return GOES;
        }
        self.stand_still();
        self.energy = self.energy.wrapping_sub(damage.into());
        let mut from = self.attacker_x(scene);
        let flies = if self.energy <= 0 {
            self.cry_as_boss(scene);
            true
        } else {
            scene.orders.ask(noise::HIT);
            self.falls() || !self.is_down()
        };
        if flies {
            if self.boss.hold != 0 || self.energy <= 0 {
                self.boss.hold = 0;
                self.struck |= super::struck::LET_GO;
            }
            (self.speed[X], self.speed[HEIGHT]) = (-5 * ONE, -5 * ONE);
            (self.timer, self.boss.bounces) = (0x1E, 2);
        } else {
            self.timer = 8;
            if self.boss.hold != 0 {
                from = whole(scene.player.place[X]);
            }
        }
        (self.doing, self.boss.plan) = (Doing::Hurt, plan::START);
        let mut left = from.wrapping_sub(whole(self.place[X])) < 0;
        if left {
            self.speed[X] = -self.speed[X];
        }
        left ^= self.boss.hold & hold::BEHIND != 0;
        self.slide_on();
        self.begin(rules, HURT, left);
        ENDS
    }

    /// Its last shout. The time does not count any more.
    fn cry_as_boss(&mut self, scene: &mut Scene) {
        scene.stage.beaten |= scene.stage.flags & flag::LAST != 0 && !self.has_other(scene);
        scene.orders.ask(if self.kind == twins::KIND { noise::WHIPPER } else { noise::BOSS_CRY });
    }

    /// Does what the player who holds it says.
    fn obey(&mut self, rules: &Rules, scene: &mut Scene) -> Goes {
        if self.boss.hold & hold::NEAR == 0 {
            return GOES;
        }
        scene.turn_to(self.target);
        let message = scene.player.message;
        let first = |hold: &mut u8, bit: u8| {
            let new = *hold & bit == 0;
            if new {
                *hold = *hold & hold::NEAR | bit;
            }
            new
        };
        match message {
            0 | 8 => {
                let held = core::mem::take(&mut self.boss.hold) & !hold::NEAR != 0;
                if held {
                    self.be_alone(rules);
                    return ENDS;
                }
            }
            1 | 2 => {
                let bit = if message == 1 { hold::FRONT } else { hold::BEHIND };
                if first(&mut self.boss.hold, bit) {
                    self.animation = if message == 1 { HELD } else { HELD_BEHIND };
                    self.be_put_by(rules, scene, message);
                    self.boss.plan = plan::START;
                    self.doing = Doing::Held;
                    self.stand_still();
                    self.begin(rules, self.animation, self.left());
                    return ENDS;
                }
            }
            3 | 4 => {
                self.struck |= if message == 4 { super::struck::DOWN } else { 0 };
                (self.boss.damage, self.boss.attacker) =
                    (message - 1, Some(Who::Player(scene.seat)));
            }
            // The program keeps the wrong bit of the last one.
            5..=7 if message == 7 || first(&mut self.boss.hold, hold::THROWN) => {
                self.boss.hold &= hold::NEAR | hold::THROWN;
                self.animation = if message == 6 { HELD_BEHIND } else { HELD };
                self.be_put_by(rules, scene, message);
                self.doing = match message {
                    5 => Doing::Overturned,
                    6 => Doing::Lifted,
                    _ => Doing::Rolled,
                };
                self.timer = if message == 7 { 0x32 } else { 0x2D };
                self.boss.bounces = 3;
                self.stand_still();
                self.be_thrown(scene);
                return ENDS;
            }
            _ => {}
        }
        GOES
    }

    /// Goes to the hands of the player.
    fn be_put_by(&mut self, rules: &Rules, scene: &Scene, message: u8) {
        let held_at = &rules.boss.of(self.kind).held_at;
        let far = held_at.iter().find(|(of, _)| *of == message).map_or(0, |held| held.1);
        let far = i32::from(far) * ONE;
        let left = scene.player.animation & 2 != 0;
        let ahead = matches!(message, 1 | 7);
        // It looks at the player, or shows the back.
        self.animation = self.animation & !2 | u8::from(left != ahead) << 1;
        let place = scene.player.place;
        self.place = [
            place[X].wrapping_add(if left == ahead { -far } else { far }),
            place[DEPTH],
            self.boss.floor,
        ];
    }

    /// Looks for what touches it. `None` if the step ends there.
    fn touch_as_boss(&mut self, rules: &Rules, scene: &mut Scene) -> Option<Touch> {
        if self.kind == twins::KIND {
            self.fill_register(rules, scene);
        }
        let touch = self.touch(rules, scene);
        if let (Touch::Hits | Touch::Struck | Touch::Near, Some(Who::Player(seat))) =
            (touch, self.toucher)
        {
            if touch == Touch::Near && self.boss.hold & hold::NEAR != 0 {
                if seat != scene.seat {
                    // Somebody has it already.
                    let other = scene.fighter(self.toucher);
                    (other.contact, other.message) = (Contact::None, 0);
                    scene.turn_to(self.target);
                }
                return Some(touch);
            }
            scene.turn_to(seat);
        }
        match touch {
            Touch::None => {}
            Touch::Hits => scene.player.message = 0,
            Touch::Near => {
                self.boss.hold |= hold::NEAR;
                self.target = scene.seat;
            }
            Touch::Thrown(false) => self.boss.hold &= !hold::NEAR,
            Touch::Struck if self.boss.dodges && self.timer == 0 => {
                (scene.player.contact, scene.player.message) = (Contact::None, 0);
            }
            Touch::Struck => {
                if self.timer == 0 {
                    (self.boss.damage, self.boss.attacker) =
                        (scene.player.damage, Some(Who::Player(scene.seat)));
                }
            }
            Touch::Thrown(true) if self.timer == 0 => {
                let Some(Who::Other(slot)) = self.toucher else { return Some(touch) };
                let Some(other) = scene.others[usize::from(slot)] else { return Some(touch) };
                if self.boss.dodges {
                    if let Some(other) = scene.others[usize::from(slot)]
                        .as_mut()
                        .filter(|it| thing::is_thing(it.kind))
                    {
                        other.contact = 0;
                    }
                    return Some(touch);
                }
                let weapon = usize::from(slot) >= thing::HANDS.start;
                if weapon && other.kind == thing::kind::PEPPER {
                    if self.place[HEIGHT] == self.boss.floor {
                        self.boss.attacker = other.holder;
                        (self.doing, self.timer) = (Doing::Choke, 0x1E);
                        self.begin(rules, STAND, self.left());
                        return None;
                    }
                    return Some(touch);
                }
                (self.boss.damage, self.boss.attacker) =
                    if weapon { (other.strength, other.holder) } else { (1, other.toucher) };
                self.struck |= super::struck::DOWN;
                scene.orders.ask(noise::HIT);
            }
            Touch::Thrown(true) => {}
        }
        Some(touch)
    }

    /// What it does alone.
    fn plan(&mut self, rules: &Rules, scene: &mut Scene) {
        self.struck &= super::struck::DOWN;
        scene.turn_to(self.choose_player(scene));
        self.see_whether_barred(scene);
        self.see_player(scene);
        let Some(touch) = self.suffer_as_boss(rules, scene) else { return };
        let seen_one = self.seen(scene, touch);
        let partner = self.boss.partner.and_then(|slot| scene.others[usize::from(slot)]);
        let in_hand = partner.is_some_and(|partner| partner.doing == Doing::Carried);
        let mut player = [seen_one.speed[X], seen_one.place[DEPTH]].map(whole);
        if self.boss.plan < plan::AIM && !in_hand && self.take_boomerang(rules, scene) {
            // The program goes on as if the new boomerang, which is at no place yet, were the player.
            player = [0; 2];
        }
        self.boss.near = false;
        let seen = self.screen[0] as i16;
        if !(0x80..0x1C0).contains(&seen) {
            self.speed[X] = if seen < 0x120 { 4 * ONE } else { -4 * ONE };
            let back = player[1] >= 0x38;
            self.speed[DEPTH] = if back { -4 * ONE } else { 4 * ONE };
            let steps = if self.boss.pair == 2 { 0x46 } else { 0x48 };
            (self.boss.coming, self.boss.plan) = (steps, plan::COME_IN);
            if self.animation & !2 != WALK {
                self.turn(rules, WALK);
            }
            return self.slide_on();
        }
        if !self.boss.barred {
            let [along, across] = self.boss.far;
            self.boss.near = along < 0x78;
            if self.boss.plan != plan::CHARGE && (0x28..0x78).contains(&along) && across < 0x14 {
                return self.charge_at(rules);
            }
            if self.reaches_player(player[0]) {
                (self.boss.plan, self.boss.wait) = (plan::START, 0);
                self.doing = Doing::Hit;
                scene.orders.ask(noise::SWING);
                let frame = self.frame;
                self.turn(rules, STRIKE);
                if frame != 2 {
                    self.frame = 1;
                }
                return;
            }
        }
        self.follow_plan(rules, scene, seen_one.left);
    }

    /// Whether it can hit the player from here. It depends on whether the player comes or goes away.
    fn reaches_player(&self, speed: i16) -> bool {
        let left = self.boss.side[X];
        let reach = match if left { speed.wrapping_neg() } else { speed } {
            // The program looks here at something of the player that is never there while they play.
            0 if left => 0x50,
            0 => 0x68,
            1.. => 0x50,
            _ => 0x78,
        };
        let [along, across] = self.boss.far;
        along < reach && across < if self.boss.side[DEPTH] { 8 } else { 0x10 }
    }

    /// Goes fast to the player.
    fn charge_at(&mut self, rules: &Rules) {
        self.boss.plan = plan::CHARGE;
        self.speed[X] = if self.boss.side[X] { -4 * ONE } else { 4 * ONE };
        if self.animation != STAND {
            self.turn(rules, STAND);
        }
        self.slide_on();
    }

    fn follow_plan(&mut self, rules: &Rules, scene: &mut Scene, looks_left: bool) {
        const SLOW: i32 = ONE + ONE / 2;
        let left = self.boss.side[X];
        let [along, across] = self.boss.far;
        // Most parts begin again when the player is near.
        let asks = |boss: &mut Memory| core::mem::take(&mut boss.near);
        let ends = |boss: &mut Memory| {
            boss.wait = boss.wait.wrapping_sub(1);
            boss.wait == 0
        };
        match self.boss.plan {
            plan::START => {
                if self.boss.wait == 0 {
                    if !asks(&mut self.boss) {
                        self.stand_still();
                        if along < 0xC0 {
                            return self.line_up();
                        }
                        return self.next_part(rules, READY);
                    }
                    self.boss.wait = 0x20;
                    self.speed[X] = if left { SLOW } else { -SLOW };
                }
                self.boss.wait = self.boss.wait.wrapping_sub(1);
                self.avoid();
                self.slide_on();
            }
            plan::READY => {
                if ends(&mut self.boss) {
                    if asks(&mut self.boss) {
                        return self.start_again(rules);
                    }
                    // It goes away from the one who is near.
                    self.stand_still();
                    self.speed[X] = if left == (along < 0x80) { ONE } else { -ONE };
                    self.next_part(rules, WALK);
                }
            }
            plan::TURN => {
                if !ends(&mut self.boss) {
                    self.sway();
                    return self.stay_in_picture();
                }
                if asks(&mut self.boss) {
                    return self.start_again(rules);
                }
                self.stand_still();
                if along >= 0x14 {
                    return self.line_up();
                }
                self.next_part(rules, TURN);
            }
            plan::WALK => {
                if !ends(&mut self.boss) {
                    return self.stay_in_picture();
                }
                if asks(&mut self.boss) {
                    return self.start_again(rules);
                }
                let speed = if across < 0x90 { ONE } else { SLOW };
                self.stand_still();
                self.speed[X] = if left { -speed } else { speed };
                self.next_part(rules, WALK);
            }
            plan::GO_BACK => {
                if !ends(&mut self.boss) {
                    self.sway();
                    return self.stay_in_picture();
                }
                if asks(&mut self.boss) {
                    return self.start_again(rules);
                }
                self.line_up();
            }
            plan::LINE_UP => {
                if asks(&mut self.boss) {
                    return self.start_again(rules);
                }
                let depth = i32::from(whole(self.place[DEPTH]));
                if depth == 0 || depth == EDGE {
                    self.speed[DEPTH] = -self.speed[DEPTH];
                } else if across < 0x14 {
                    self.stand_still();
                    self.next_part(rules, AIM);
                    self.boss.wait = 0x24;
                    return;
                }
                self.stay_in_picture();
            }
            plan::AIM => {
                if !ends(&mut self.boss) {
                    return self.stay_in_picture();
                }
                self.boss.plan = plan::CATCH;
                self.turn(rules, THROW);
            }
            plan::CATCH => self.catch(rules, scene, looks_left),
            plan::CHARGE => {
                self.boss.near = false;
                if along >= 0xE0 || along < 0x28 && across >= 0x10 {
                    (self.speed[X], self.boss.plan) = (0, plan::START);
                }
                let speed = match across {
                    0x20.. => 4,
                    0x10.. => 2,
                    8.. => 1,
                    _ => 0,
                } * ONE;
                self.speed[DEPTH] = if self.boss.side[DEPTH] { -speed } else { speed };
                self.slide_on();
            }
            plan::COME_IN => {
                self.boss.coming = self.boss.coming.wrapping_sub(1);
                if self.boss.coming == 0 {
                    (self.boss.plan, self.speed[X]) = (plan::START, 0);
                }
                self.slide_on();
            }
            _ => {}
        }
    }

    fn start_again(&mut self, rules: &Rules) {
        (self.boss.plan, self.boss.wait) = (plan::START, 0);
        self.turn(rules, STAND);
    }

    fn next_part(&mut self, rules: &Rules, animation: u8) {
        self.boss.wait = 0x1C;
        self.boss.plan += 1;
        self.turn(rules, animation);
    }

    /// Goes to the depth of the player.
    fn line_up(&mut self) {
        self.stand_still();
        self.boss.plan = plan::LINE_UP;
        self.speed[DEPTH] = if self.boss.side[DEPTH] { -ONE } else { ONE };
    }

    /// Keeps some distance across the street from who is near.
    pub(super) fn avoid(&mut self) {
        let speed = match self.boss.far[1] {
            _ if self.boss.side[DEPTH] => -4,
            0..8 => -4,
            8..0x12 => -1,
            0x12..0x16 => 0,
            0x16..0x1A => 1,
            0x1A..0x20 => 2,
            _ => 4,
        };
        self.speed[DEPTH] = speed * ONE;
    }

    /// Goes to the front, and then to the back.
    fn sway(&mut self) {
        self.boss.weave = self.boss.weave.wrapping_add(1);
        let back = (0x20..0x40).contains(&self.boss.weave);
        if self.boss.weave >= 0x40 {
            self.boss.weave = 0;
        }
        self.speed[DEPTH] = if back { -ONE } else { ONE };
    }

    fn stay_in_picture(&mut self) {
        let seen = self.screen[0] as i16;
        let x = whole(self.place[X]);
        let out = [0x40i16.wrapping_sub(seen), 0x200i16.wrapping_sub(seen)];
        if out[0] >= 0 {
            set_whole(&mut self.place[X], x.wrapping_add(out[0]));
        } else if out[1] < 0 {
            set_whole(&mut self.place[X], x.wrapping_add(out[1]));
        }
        let more = match seen {
            ..0x60 => 1,
            0x60..0x1E0 => 0,
            _ => -1,
        };
        let speed = whole(self.speed[X]).wrapping_add(more);
        set_whole(&mut self.speed[X], speed);
        self.slide_on();
    }

    /// Waits for the boomerang.
    fn catch(&mut self, rules: &Rules, scene: &mut Scene, looks_left: bool) {
        if core::mem::take(&mut self.boss.near) {
            return self.start_again(rules);
        }
        let [along, across] = self.boss.far;
        if looks_left == self.boss.side[X] && along < 0xE0 && across < 0x14 {
            return self.charge_at(rules);
        }
        let slot = self.boss.partner.map(usize::from);
        let Some((slot, partner)) = slot.and_then(|slot| Some((slot, scene.others[slot]?))) else {
            return self.start_again(rules);
        };
        if partner.doing != Doing::ComeBack {
            return self.stay_in_picture();
        }
        let depth = (whole(self.place[DEPTH]) as u16).cmp(&partner.boss.far[1]);
        self.speed[DEPTH] = -(depth as i32) * ONE;
        let hand = whole(self.place[X]).wrapping_add(if self.left() { -0x18 } else { 0x18 });
        if hand.wrapping_sub(whole(partner.place[X])).unsigned_abs() >= 8 {
            return self.stay_in_picture();
        }
        scene.others[slot] = None;
        self.start_again(rules);
    }

    /// Has a new boomerang in the hand, if there is a place for it.
    fn take_boomerang(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        let first = usize::from(scene.index) + 1;
        let Some(slot) = (first..PLACES).find(|slot| scene.others[*slot].is_none()) else {
            return false;
        };
        self.boss.partner = Some(slot as Slot);
        let mut new = Self::new(BOOMERANG, Doing::Carried);
        (new.strength, new.attributes) = (self.boss.strength, LOOKS);
        (new.animated, new.stays) = (true, true);
        (new.boss.floor, new.boss.partner) = (self.boss.floor, Some(scene.index));
        new.target = self.target;
        new.begin(rules, IN_HAND, false);
        scene.others[slot] = Some(new);
        true
    }

    fn punch_as_boss(&mut self, rules: &Rules, scene: &mut Scene) {
        self.struck &= super::struck::DOWN;
        let Some(touch) = self.suffer_as_boss(rules, scene) else { return };
        if touch == Touch::Hits {
            // This knocks down.
            scene.player.message = 1;
        }
        if self.frame == 8 {
            self.be_alone(rules);
        }
    }

    /// Hit, or thrown back.
    fn fly_back(&mut self, rules: &Rules, scene: &mut Scene) {
        self.see(X, self.attacker_x(scene));
        if self.boss.bounces != 0 {
            if self.place[HEIGHT] == self.boss.floor {
                self.boss.bounces -= 1;
                if self.boss.bounces == 0 {
                    (self.speed[X], self.speed[HEIGHT]) = (0, 0);
                } else {
                    self.speed[HEIGHT] = -3 * ONE;
                    self.animation += 4;
                }
                scene.orders.ask(noise::CRASH);
            } else {
                self.speed[HEIGHT] += ONE;
                if self.speed[HEIGHT] == 0 && self.boss.bounces == 2 {
                    self.animation += 0xC;
                }
            }
        } else if self.animation & !2 <= HURT {
            let shake = if self.timer & 1 == 1 { -2 } else { 2 };
            let x = whole(self.place[X]).wrapping_add(shake);
            set_whole(&mut self.place[X], x);
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer != 0 {
            return self.slide_on();
        }
        if self.boss.hold != 0 {
            self.doing = Doing::Held;
            let front = self.boss.hold & hold::FRONT != 0;
            self.begin(rules, if front { HELD } else { HELD_BEHIND }, self.left());
        } else if self.animation & !2 <= HURT {
            self.be_alone(rules);
        } else {
            self.lie_down(rules, scene);
        }
    }

    /// After falling. If it has no energy, the others fall too, and nobody else comes.
    fn lie_down(&mut self, rules: &Rules, scene: &mut Scene) {
        self.boss.hold = 0;
        self.doing = Doing::Sprawl;
        if self.energy > 0 {
            self.timer = 8;
            return self.turn(rules, LYING);
        }
        self.timer = 0x6E;
        if scene.stage.flags & flag::LAST == 0 || self.has_other(scene) || self.boss.told {
            return;
        }
        let other = self.boss.other.filter(|_| self.boss.pair != 0);
        if let Some(other) = other.and_then(|slot| scene.others[usize::from(slot)].as_mut()) {
            other.boss.told = true;
        }
        scene.end_fight();
    }

    fn be_held(&mut self, rules: &Rules, scene: &mut Scene) {
        self.see(X, whole(scene.player.place[X]));
        if self.suffer_as_boss(rules, scene).is_none() {
            return;
        }
        if self.struck & super::struck::ALONE != 0 {
            self.struck &= !super::struck::ALONE;
            self.boss.hold = 0;
            return self.be_alone(rules);
        }
        if self.boss.hold & hold::NEAR == 0 {
            self.be_alone(rules);
        }
    }

    fn sprawl(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const HIDDEN: u8 = 0x5A;
        self.timer = self.timer.wrapping_sub(1);
        if self.energy > 0 {
            self.boss.lay = matches!(self.kind, fiery::KIND | twins::KIND);
            if self.timer == 0 {
                self.be_alone(rules);
            }
            return true;
        }
        self.visible = self.timer > HIDDEN && self.timer & 2 != 0;
        let last = scene.stage.flags & flag::LAST != 0;
        if self.timer == HIDDEN {
            // The program gives them to the second player if it is not the first one, whoever it is.
            let seat = u8::from(self.boss.attacker != Some(Who::Player(0)));
            let player = scene.fighter(Some(Who::Player(seat)));
            if player.here || player.counted {
                rules.things.reward(rules.boss.of(self.kind).points, player);
            }
            if !last {
                self.leave_other(scene);
                scene.stage.lose(&rules.looks, scene.around.ground.round, self.kind, self.color);
                return false;
            }
        }
        if self.timer != 0 {
            return true;
        }
        scene.stage.ends |= self.boss.pair == 0;
        self.leave_other(scene);
        false
    }

    /// Falls a bit faster. Says whether it touches the floor.
    pub(super) fn sink(&mut self) -> bool {
        if self.is_down() {
            return true;
        }
        let speed = whole(self.speed[HEIGHT]).wrapping_add(2);
        set_whole(&mut self.speed[HEIGHT], speed);
        false
    }

    /// Goes where a throw puts it.
    pub(super) fn be_moved(&mut self, rules: &Rules, moment: usize, looks_away: bool, sign: i16) {
        let [along, up] = rules.boss.of(self.kind).moved[moment].map(i16::from);
        if looks_away {
            self.animation |= 2;
        }
        let place = [whole(self.place[X]).wrapping_add(sign * along), whole(self.place[HEIGHT])];
        set_whole(&mut self.place[X], place[0]);
        set_whole(&mut self.place[HEIGHT], place[1].wrapping_add(up));
    }

    pub(super) fn shake_street(scene: &mut Scene) {
        scene.stage.shaken = true;
        scene.orders.ask(noise::CRASH);
    }

    /// Loses energy in a throw. Says whether it is alive.
    fn crash(&mut self, scene: &mut Scene, damage: i16) -> bool {
        self.energy = self.energy.wrapping_sub(damage);
        if self.energy <= 0 {
            self.cry_as_boss(scene);
        }
        self.energy > 0
    }

    /// The end of a step of a throw.
    pub(super) fn go_on_flying(&mut self, rules: &Rules, scene: &mut Scene) {
        self.timer = self.timer.wrapping_sub(1);
        if self.timer != 0 {
            return self.slide_on();
        }
        self.stop_being_thrown(scene);
        self.lie_down(rules, scene);
    }

    /// Thrown over the player.
    fn be_overturned(&mut self, rules: &Rules, scene: &mut Scene) {
        const LEAVES: u8 = 0x29;
        if self.boss.bounces != 0 && self.timer == LEAVES {
            self.animation = UPSIDE_DOWN;
            let left = scene.player.animation & 2 != 0;
            set_whole(&mut self.speed[HEIGHT], -5);
            set_whole(&mut self.speed[X], if left { -8 } else { 8 });
            self.animation |= u8::from(left) << 1;
            let x = whole(self.place[X]).wrapping_add(if left { -0x20 } else { 0x20 });
            let height = whole(self.place[HEIGHT]).wrapping_sub(0x40);
            set_whole(&mut self.place[X], x);
            set_whole(&mut self.place[HEIGHT], height);
        } else if self.boss.bounces != 0 && self.timer < LEAVES && self.sink() {
            self.boss.bounces -= 1;
            match self.boss.bounces {
                0 => {
                    (self.speed[X], self.speed[HEIGHT]) = (0, 0);
                    scene.orders.ask(noise::CRASH);
                }
                1 => {
                    self.speed[X] >>= 1;
                    set_whole(&mut self.speed[HEIGHT], -2);
                    if self.crash(scene, 4) {
                        scene.orders.ask(noise::CRASH);
                    }
                }
                _ => {
                    set_whole(&mut self.speed[HEIGHT], -8);
                    self.animation -= 8;
                    Self::shake_street(scene);
                }
            }
        }
        self.go_on_flying(rules, scene);
    }

    /// Lifted from behind, and thrown on its head.
    fn be_lifted(&mut self, rules: &Rules, scene: &mut Scene) {
        const MOMENTS: [u8; 3] = [0x28, 0x24, 0x20];
        const LEAVES: u8 = 0x1D;
        if self.boss.bounces != 0
            && let Some(moment) = MOMENTS.iter().position(|moment| *moment == self.timer)
        {
            match moment {
                0 => self.animation = LIFTED,
                1 => {}
                _ => {
                    self.crash(scene, 5);
                    Self::shake_street(scene);
                    self.animation = UPSIDE_DOWN;
                }
            }
            self.boss.bounces -= 1;
            let left = scene.player.animation & 2 != 0;
            self.be_moved(rules, moment, left, if left { 1 } else { -1 });
        }
        let mut leaves = None;
        if self.timer == LEAVES {
            leaves = Some(-6 * ONE);
        } else if self.timer < LEAVES && self.sink() && self.speed[X] != 0 {
            if self.animation & !2 == FALLING {
                (self.speed[X], self.speed[HEIGHT]) = (0, 0);
            } else {
                self.begin(rules, FALLING, !self.boss.side[X]);
                leaves = Some(-3 * ONE);
            }
        }
        if let Some(speed) = leaves {
            (self.speed[X], self.speed[HEIGHT]) = (if self.left() { -speed } else { speed }, speed);
            scene.orders.ask(noise::CRASH);
        }
        self.go_on_flying(rules, scene);
    }

    /// Thrown to the front.
    fn be_rolled(&mut self, rules: &Rules, scene: &mut Scene) {
        let right = scene.player.animation & 2 == 0;
        let sign = if right { -1 } else { 1 };
        match self.timer {
            _ if self.boss.bounces == 0 => {}
            0x2D => {
                self.animation = UPSIDE_DOWN;
                self.be_moved(rules, 3, right, sign);
                set_whole(&mut self.speed[X], 0);
            }
            0x29 => {
                set_whole(&mut self.speed[HEIGHT], -8);
                self.be_moved(rules, 4, right, sign);
                set_whole(&mut self.speed[X], 7 * sign);
            }
            0x2A.. => {}
            now => {
                if now == 0x21 {
                    self.animation = self.animation.wrapping_sub(0xC);
                }
                if self.sink() {
                    self.boss.bounces -= 1;
                    match self.boss.bounces {
                        0 => {
                            (self.speed[X], self.speed[HEIGHT]) = (0, 0);
                            scene.orders.ask(noise::CRASH);
                        }
                        1 => {
                            Self::shake_street(scene);
                            self.speed[X] >>= 1;
                            set_whole(&mut self.speed[HEIGHT], -6);
                            self.crash(scene, 4);
                        }
                        _ => {
                            set_whole(&mut self.speed[HEIGHT], -2);
                            self.animation += 4;
                            scene.orders.ask(noise::CRASH);
                        }
                    }
                }
            }
        }
        self.go_on_flying(rules, scene);
    }

    /// In a cloud of pepper.
    fn choke(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.suffer_as_boss(rules, scene).is_none() {
            return;
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            (self.boss.plan, self.boss.pause) = (plan::START, 0);
            return self.be_alone(rules);
        }
        self.animated = false;
        self.begin(rules, if self.timer & 2 != 0 { STAND } else { HELD }, self.left());
    }

    pub(super) fn act_as_boomerang(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const WIND: i32 = 0x7000;
        const ACROSS: i32 = 0x3000;
        let owner = self.boss.partner.and_then(|slot| scene.others[usize::from(slot)]);
        let Some(owner) = owner else { return false };
        match self.doing {
            Doing::Carried => self.follow_hand(rules, scene, &owner),
            Doing::Bounce => {
                self.boss.falling = self.boss.falling.wrapping_sub(1);
                if self.boss.falling == 0 {
                    return false;
                }
                self.slide_on();
            }
            Doing::Fly | Doing::ComeBack => {
                let touch = self.touch(rules, scene);
                if touch != Touch::None {
                    scene.turn_to_who(self.toucher);
                }
                match touch {
                    Touch::Near => scene.player.contact = Contact::None,
                    Touch::Hits => scene.player.message = 1,
                    Touch::Struck => {
                        self.boss.falling = 0xB;
                        set_whole(&mut self.speed[HEIGHT], -0xB);
                        set_whole(&mut self.speed[DEPTH], 4);
                        self.speed[X] = -(self.speed[X] >> 3);
                        self.doing = Doing::Bounce;
                        scene.orders.ask(noise::BOOMERANG_FALLS);
                        return true;
                    }
                    _ => {}
                }
                self.speed[X] += if self.animation == FLYING { -WIND } else { WIND };
                if self.doing == Doing::Fly {
                    self.speed[DEPTH] -= ACROSS;
                    self.boss.weave = self.boss.weave.wrapping_sub(1);
                    if self.boss.weave == 0 {
                        // The program means to look at the player, but looks at nothing, and it goes to the back.
                        self.see(X, 0);
                        self.see(DEPTH, 0);
                        self.boss.far[1] = 0;
                        (self.speed[X], self.speed[DEPTH]) = (0, 0);
                        self.doing = Doing::ComeBack;
                        scene.orders.ask(noise::BOOMERANG);
                    }
                } else {
                    let depth = whole(self.place[DEPTH]).wrapping_sub(self.boss.far[1] as i16);
                    if depth.unsigned_abs() < 4 {
                        self.speed[DEPTH] = 0;
                    } else {
                        self.speed[DEPTH] += if self.boss.side[DEPTH] { -ACROSS } else { ACROSS };
                    }
                    if !(-0x80..0x2C0).contains(&(self.screen[0] as i16)) {
                        return false;
                    }
                }
                self.slide_on();
            }
            _ => {}
        }
        true
    }

    /// In the hand of its owner, who may throw it.
    fn follow_hand(&mut self, rules: &Rules, scene: &mut Scene, owner: &Self) {
        const AWAY: u8 = 0x20;
        // The program means to hide it when its owner chokes too, but it asks that to the wrong place.
        let hand = rules.boss.hand(owner);
        (self.visible, self.no_shadow) = (hand.is_some(), hand.is_none());
        let Some([along, across, up, animation]) = hand else { return };
        let [x, depth, height] = owner.place.map(whole);
        set_whole(&mut self.place[X], x.wrapping_add(i16::from(along as i8)));
        set_whole(&mut self.place[DEPTH], depth.wrapping_add(across.into()));
        set_whole(&mut self.place[HEIGHT], height.wrapping_sub(up.into()));
        if animation == self.animation {
            return;
        }
        if animation >= FLYING {
            self.speed[X] = if animation == FLYING { 0xE * ONE } else { -0xE * ONE };
            self.speed[DEPTH] = 0x4_8000;
            (self.doing, self.boss.weave) = (Doing::Fly, AWAY);
            scene.orders.ask(noise::BOOMERANG);
        }
        self.begin(rules, animation, animation & 2 != 0);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::{super::thing::tests::Street, *};
    use crate::{
        ground::{Floor, Ground},
        player::{Pad, State, tests::around},
        police,
    };

    const NOTHING: Pad = Pad { held: 0, pressed: 0 };
    /// Where the boomerang goes when there is nothing else.
    const SECOND: usize = 1;

    /// The boomerang is seen in the hand of who aims, and leaves it when it is thrown.
    pub fn tables() -> Tables {
        let mut in_hands = [0; IN_HANDS_SIZE];
        // To the left and to the right; lists of up to ten frames.
        for (animation, list, hand) in
            [(AIM, 0x20, 0), (AIM | 2, 0x20, 0), (THROW, 0x2A, 1), (THROW | 2, 0x34, 2)]
        {
            in_hands[usize::from(animation / 2)] = list;
            in_hands[usize::from(list)..][..10].fill(hand);
        }
        let mut hands = [[0; 4]; 14];
        for (hand, animation) in hands.iter_mut().zip([IN_HAND, FLYING, FLYING | 2]) {
            *hand = [8, 1, 40, animation];
        }
        let held_at = HELD_AT.map(|(message, _)| (message, 20));
        let moved = [[4, 8]; 5];
        let values = [Values { strength: 16, energy: 10, points: 3, held_at, moved }; HERE];
        Tables { values, in_hands, hands }
    }

    /// The player is at 200, and the end of the round has come.
    fn street(x: i32) -> Street {
        let mut street = Street::new();
        street.world.stage.flags = flag::LAST;
        street.world.stage.level = 1;
        // Nothing of what is made up for the others reaches here.
        for (kind, actions) in &mut street.rules.of_things {
            if is_here(*kind) {
                for boxes in actions.iter_mut().flatten().flat_map(|(_, boxes)| boxes).flatten() {
                    boxes[0] = 0;
                }
            }
        }
        let place = [x * ONE, 60 * ONE, 160 * ONE];
        street.world.others[0] = Some(Enemy { place, ..Enemy::new(KIND, Doing::Arrive) });
        street.step(NOTHING);
        assert_eq!(street.doing(0), Some(Doing::Decide));
        street
    }

    fn boss(street: &mut Street) -> &mut Enemy {
        street.world.others[0].as_mut().unwrap()
    }

    #[test]
    fn it_waits_for_the_police_and_the_fire_hurts_it() {
        let mut street = street(260);
        let floor = boss(&mut street).boss.floor;
        boss(&mut street).place[HEIGHT] = floor - 30 * ONE;
        street.world.police = Some(police::Police::default());
        street.step(NOTHING);
        assert_eq!(street.doing(0), Some(Doing::Stop));
        let place = boss(&mut street).place;
        (0..19).for_each(|_| street.step(NOTHING));
        assert_eq!(boss(&mut street).place, place);
        street.step(NOTHING);
        assert_eq!(boss(&mut street).place[HEIGHT], floor);
        (0..280).for_each(|_| street.step(NOTHING));
        assert_eq!((street.doing(0), boss(&mut street).energy), (Some(Doing::Stop), 10));
        street.step(NOTHING);
        assert_eq!((street.doing(0), boss(&mut street).energy), (Some(Doing::Hurt), 0));
        assert!(street.world.stage.beaten);
        // It does not wait again for the same police.
        (0..60).for_each(|_| street.step(NOTHING));
        assert_ne!(street.doing(0), Some(Doing::Stop));
    }

    #[test]
    fn it_is_stronger_in_the_harder_levels() {
        let at = |level| {
            let mut street = Street::new();
            street.world.stage.flags = flag::LAST;
            street.world.stage.level = level;
            street.world.others[0] = Some(Enemy::new(KIND, Doing::Arrive));
            street.step(NOTHING);
            (boss(&mut street).energy, boss(&mut street).strength)
        };
        assert_eq!([0, 1, 2, 3].map(at), [(10, 8), (10, 16), (10, 32), (15, 32)]);
    }

    #[test]
    fn it_throws_the_boomerang_and_waits_for_it() {
        let mut street = street(380);
        let mut seen = alloc::vec::Vec::new();
        for _ in 0..600 {
            street.step(NOTHING);
            let doing = street.world.others[SECOND].filter(|other| other.kind == BOOMERANG);
            let doing = doing.map(|other| other.doing);
            if seen.last() != Some(&doing) {
                seen.push(doing);
            }
        }
        let first = [Some(Doing::Carried), Some(Doing::Fly), Some(Doing::ComeBack)];
        assert!(seen.windows(3).any(|some| some == first), "{seen:?}");
    }

    #[test]
    fn a_hit_hurts_and_without_energy_it_dies_with_the_others() {
        let mut street = street(380);
        let struck = |street: &mut Street, damage| {
            let boss = &mut boss(street).boss;
            (boss.damage, boss.attacker) = (damage, Some(Who::Player(0)));
            street.step(NOTHING);
            assert_eq!(street.doing(0), Some(Doing::Hurt));
        };
        struck(&mut street, 3);
        assert_eq!((boss(&mut street).energy, street.world.stage.beaten), (7, false));
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Decide));
        street.world.others[5] =
            Some(Enemy { visible: true, attributes: 1, ..super::super::tests::enemy(300) });
        struck(&mut street, 9);
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Sprawl));
        assert!(street.until(|world| world.others[..32].iter().all(Option::is_none)));
        assert!(street.world.stage.beaten && street.world.stage.ends);
    }

    #[test]
    fn it_knocks_down_who_is_near() {
        let mut street = street(260);
        let has_boxes = |(kind, _): &&mut (u8, _)| *kind == KIND;
        let actions = street.rules.of_things.iter_mut().find(has_boxes).unwrap();
        for boxes in actions.1[usize::from(STRIKE / 2)..][..2].iter_mut().flatten() {
            boxes.1.iter_mut().flatten().for_each(|boxes| boxes[0] = super::super::tests::ATTACK);
        }
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Hit));
        assert!(street.until(|world| world.player.state == State::Knocked));
    }

    #[test]
    fn it_falls_when_a_player_comes_back() {
        let mut street = street(380);
        street.world.knock_all(false);
        street.step(NOTHING);
        assert_eq!(street.doing(0), Some(Doing::Hurt));
        assert_eq!(street.world.stage.knocked, 0);
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Decide));
        assert_eq!(boss(&mut street).energy, 10);
    }

    #[test]
    fn of_two_each_one_chooses_a_player() {
        let mut street = street(300);
        let mut second = Fighter { counted: true, ..street.world.player };
        let mut choose = |xs: [i32; 2], pair: u8, hold: u8| {
            let world = &mut street.world;
            world.player.place[X] = xs[0] * ONE;
            second.place[X] = xs[1] * ONE;
            world.mate = second;
            let mut this = world.others[0].take().unwrap();
            let ground = Ground::flat(Floor::Still, 160);
            let around = around(&ground);
            (this.boss.pair, this.boss.hold, this.target) = (pair, hold, 0);
            let chosen = this.choose_player(&Scene {
                around: &around,
                player: &mut world.player,
                mate: &mut world.mate,
                seat: 0,
                others: &mut world.others,
                index: 0,
                thrown: &mut world.thrown,
                random: &mut world.random,
                stage: &mut world.stage,
                police: &mut world.police,
                left_over: &mut 0,
                orders: &mut world.orders,
            });
            world.others[0] = Some(this);
            chosen
        };
        // Alone, the one that is nearer.
        assert_eq!([[290, 350], [200, 310]].map(|xs| choose(xs, 0, 0)), [0, 1]);
        // With another one, each has its own player if the other player is near.
        assert_eq!([1, 2].map(|pair| choose([290, 310], pair, 0)), [0, 1]);
        // While it holds somebody it does not choose.
        assert_eq!(choose([200, 310], 0, 1), 0);
    }
}
