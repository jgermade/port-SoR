//! The enemy at the end of the third round, who lifts the player, and its arms, which are another object.
//!
//! Its states are at `$014460`, and those of its arms at `$01579C`. It goes to the player and back, charges with an arm
//! ahead, and throws to the floor whoever it catches.

use super::{
    DEPTH, Doing, Enemy, HEIGHT, LAST, Rules, Scene, Touch, Who, X, boss::LOOKS, noise, struck,
    thing,
};
use crate::{
    DataError,
    player::{Contact, ONE, Slot, State, set_whole, whole},
    rom::Rom,
};

/// The enemy.
pub const KIND: u8 = 0x30;
/// Its arms, in front of it and of the player.
pub const ARMS: u8 = 0x31;
/// Nobody: what waits until both of them have died, when there are two.
pub const PAIR: u8 = 0x39;
/// The animations of the first two.
pub(super) const ANIMATIONS: u32 = 0x3_4B94;

/// Energy and strength, by level.
const VALUES: u32 = 0x1_45AE;
/// Where the arms are from the body, along and up.
const ARMS_AT: u32 = 0x3_5054;
/// Where it is from the player who holds or throws it, by player: first the lists along, and then those up.
const HELD_AT: u32 = 0x3_5060;

/// Its cells and colors in other moments: mirrored, and when it holds the player.
const TURNED: u16 = 0x2343;
const HOLDING: u16 = 0x23FE;

/// Places where the program looks for them.
const PLACES: usize = 32;
/// Places in the table of animations. The first two and the next three are of the arms.
const ARMS_REST: u8 = 0;
const ARMS_OUT: [u8; 2] = [0xE, 0xC];
const ARMS_BACK: [u8; 2] = [0x12, 0x10];
const ARMS_HOLD: [u8; 2] = [0x1C, 0x1E];
const WALK: u8 = 4;
const CHARGE: u8 = 8;
const STRIKE: u8 = 0x14;
const LIFT: u8 = 0x18;
const HURT: u8 = 0x20;
const FALLING: u8 = 0x24;
const CARRIED: [u8; 2] = [0x28, 0x2A];
const RISE: u8 = 0x2C;
const THROWN: [u8; 2] = [0x32, 0x30];

/// Where the floor is for it. It does not ask.
const FLOOR: i32 = 0xA0 * ONE;
const FLOOR_OF_LAST: i32 = 0xA8 * ONE;
/// The part of being hurt while the player holds it.
const WALKS: i32 = 6 * ONE;
const POINTS: u8 = 10;

/// What only it remembers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Memory {
    /// The arms. For [`PAIR`], the one that made it.
    pub arms: Option<Slot>,
    /// For [`PAIR`], the other one.
    pub other: Option<Slot>,
    /// It has died, and [`PAIR`] can take it away. For that one, bits of those that have no energy.
    pub gone: u8,
    /// Steps, or how many times it has moved the player.
    pub count: u8,
    /// To which side, or how much, by what it does.
    pub way: i16,
    /// How the speed changes in the air, along and up. The first one is also how much it shakes.
    pub pull: [i32; 2],
    /// The police is here, and whether the second player called it.
    pub warned: Option<bool>,
    /// The police called by the second player killed it, or by the first one.
    pub burnt: Option<bool>,
    /// It has let the player go.
    pub let_go: bool,
}

/// What the ROM says about it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Tables {
    values: [[u8; 2]; 4],
    arms_at: [[i16; 2]; 3],
    /// By player, by the way of being held, and by frame of the player.
    held_at: [[[[i16; 2]; 4]; 3]; 3],
}

impl Tables {
    pub fn read(rom: &Rom) -> Result<Self, DataError> {
        let word = |address| rom.u16(address).ok_or(DataError { address });
        let mut all = Self::default();
        for (at, values) in (VALUES..).step_by(2).zip(&mut all.values) {
            *values = rom.array(at).ok_or(DataError { address: at })?;
        }
        for (at, place) in (ARMS_AT..).step_by(2).zip(all.arms_at.as_flattened_mut()) {
            *place = word(at)? as i16;
        }
        for (list, held_at) in (HELD_AT..).step_by(2).zip(&mut all.held_at) {
            let lists = [HELD_AT + u32::from(word(list)?), HELD_AT + u32::from(word(list + 6)?)];
            for (i, place) in (0..).step_by(2).zip(held_at.as_flattened_mut()) {
                *place = [word(lists[0] + i)? as i16, word(lists[1] + i)? as i16];
            }
        }
        Ok(all)
    }
}

/// What the values of the program are for each kind.
pub(super) fn own(kind: u8) -> &'static [(u8, Doing)] {
    use Doing::*;
    match kind {
        KIND => &[
            (0, Arrive),
            (1, Approach),
            (2, Pause),
            (3, Retreat),
            (4, Hurt),
            (5, Reel),
            (6, Fall),
            (7, Charge),
            (8, Grip),
            (9, Throw),
            (0xA, Sprawl),
            (0xB, Held),
            (0xC, Die),
            (0xD, Lifted),
            (0xE, Rolled),
            (0xF, Choke),
        ],
        ARMS => &[(0, Appear), (1, Carried), (2, Hit), (3, Reach), (4, Grip)],
        PAIR => &[(0, Appear), (1, Carried)],
        _ => &[],
    }
}

/// Whether a kind is one of these.
pub fn is_here(kind: u8) -> bool {
    matches!(kind, KIND | ARMS | PAIR)
}

impl Enemy {
    pub(super) fn act_as_strongman(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        if !scene.player.here && !scene.mate.here {
            self.set_animated(scene, false);
            return true;
        }
        if scene.stage.knocks(0)
            && self.energy > 0
            && !matches!(self.doing, Doing::Fall | Doing::Held)
        {
            let other = |other: &Self| other.kind == KIND && other.doing != Doing::Fall;
            if scene.others.iter().take(PLACES).flatten().any(other) {
                scene.stage.knocked |= 1;
            }
            self.fly_off(scene);
            self.be_burnt(scene, None);
        } else if let Some(police) = scene.around.police {
            self.strong.warned = Some(police.by_second);
            return true;
        } else if let Some(by_second) = self.strong.warned.take() {
            self.be_burnt(scene, Some(by_second));
        }
        match self.doing {
            Doing::Arrive => self.begin_as_strongman(rules, scene),
            Doing::Approach => self.walk_to_target(rules, scene),
            Doing::Pause => self.choose_as_strongman(rules, scene),
            Doing::Retreat => self.walk_away(rules, scene),
            Doing::Hurt => {
                (self.timer, self.doing) = (10, Doing::Reel);
                self.stagger(rules, scene);
            }
            Doing::Reel => {
                if self.ends() {
                    self.turn_to(Doing::Retreat);
                } else {
                    self.shake();
                }
            }
            Doing::Fall => self.fall_as_strongman(rules, scene),
            Doing::Charge => self.charge_as_strongman(rules, scene),
            Doing::Grip => self.lift_player(rules, scene),
            Doing::Throw => self.be_carried_back(rules, scene),
            Doing::Sprawl => {
                if self.part == 0 {
                    self.timer = 8;
                    self.part = 1;
                    self.get_up(rules, scene);
                } else if self.ends() {
                    self.turn_to(Doing::Approach);
                }
            }
            Doing::Held => self.be_held_as_strongman(rules, scene),
            Doing::Die => return self.die_as_strongman(rules, scene),
            Doing::Lifted => self.be_grabbed_behind(rules, scene),
            Doing::Rolled => self.be_thrown_as_strongman(rules, scene),
            Doing::Choke => self.choke_as_strongman(rules, scene),
            _ => {}
        }
        true
    }

    /// What the police does to it when it goes away. The program does most of it too when a player comes back.
    fn be_burnt(&mut self, scene: &mut Scene, by_second: Option<bool>) {
        const DAMAGE: i16 = 10;
        if by_second.is_some() {
            self.energy -= DAMAGE;
            if self.energy <= 0 {
                self.strong.burnt = by_second;
            }
        }
        if self.doing == Doing::Grip {
            scene.player.let_go = true;
        }
        if self.doing != Doing::Arrive {
            self.fly_off(scene);
        }
    }

    /// Does something else, from its beginning.
    fn turn_to(&mut self, doing: Doing) {
        (self.doing, self.part) = (doing, 0);
    }

    /// Whether the steps have ended.
    fn ends(&mut self) -> bool {
        self.timer = self.timer.wrapping_sub(1);
        self.timer == 0
    }

    /// Looks for the nearest player from now on. The second one, if both are as far.
    fn choose_as_strong(&mut self, scene: &mut Scene) {
        let [first, second] = [0, 1].map(|seat| {
            let player = scene.see_fighter(seat);
            (player.here, (player.place[X] - self.place[X]).abs())
        });
        self.target = u8::from(second.0 && (!first.0 || second.1 <= first.1));
        scene.turn_to(self.target);
    }

    /// What touches it. A player who does it is the one it looks for from now on.
    fn is_touched_by(&mut self, rules: &Rules, scene: &mut Scene) -> Touch {
        let touch = self.touch(rules, scene);
        if let (true, Some(Who::Player(seat))) = (touch != Touch::None, self.toucher) {
            self.target = seat;
            scene.turn_to(seat);
        }
        touch
    }

    /// The points go to who has killed it.
    fn give_points(&mut self, rules: &Rules, scene: &mut Scene) {
        let seat = self.strong.burnt.take().map_or(self.target, u8::from);
        rules.things.reward(POINTS, scene.fighter(Some(Who::Player(seat))));
    }

    fn arms<'a>(&self, scene: &'a mut Scene) -> Option<&'a mut Self> {
        self.strong.arms.and_then(|slot| scene.others[usize::from(slot)].as_mut())
    }

    fn hide_arms(&self, scene: &mut Scene) {
        if let Some(arms) = self.arms(scene) {
            arms.visible = false;
        }
    }

    /// The arms go with the body.
    fn place_arms(&self, rules: &Rules, scene: &mut Scene, how: usize) {
        let [along, up] = rules.strongman.arms_at[how];
        if let Some(arms) = self.arms(scene) {
            arms.place = self.place;
            set_whole(&mut arms.place[X], whole(self.place[X]).wrapping_add(along));
            set_whole(&mut arms.place[HEIGHT], whole(self.place[HEIGHT]).wrapping_add(up));
        }
    }

    /// Looks to a side, and the arms too.
    fn look_with_arms(&mut self, scene: &mut Scene, left: bool) {
        let turned = |animation: u8| animation & !2 | u8::from(left) << 1;
        self.animation = turned(self.animation);
        if let Some(arms) = self.arms(scene) {
            arms.animation = turned(arms.animation);
        }
    }

    fn look_to_target(&mut self, scene: &mut Scene) {
        let left = scene.player.place[X] < self.place[X];
        self.look_with_arms(scene, left);
    }

    /// Begins an animation, looking to where it goes.
    fn pose(&mut self, rules: &Rules, scene: &mut Scene, attributes: u16, animation: u8) {
        self.attributes = attributes;
        self.show(rules, animation);
        self.look_with_arms(scene, self.speed[X] < 0);
    }

    /// Hurt, with the arms up.
    fn stagger(&mut self, rules: &Rules, scene: &mut Scene) {
        set_whole(&mut self.strong.pull[X], 1);
        self.pose(rules, scene, LOOKS, HURT | 2);
        self.look_to_target(scene);
        self.hide_arms(scene);
    }

    fn shake(&mut self) {
        let moved = whole(self.strong.pull[X]);
        shift(&mut self.place[X], moved);
        set_whole(&mut self.strong.pull[X], moved.wrapping_neg());
    }

    /// Ready to walk to the target.
    fn stand_as_strongman(&mut self, rules: &Rules, scene: &mut Scene) {
        self.pose(rules, scene, LOOKS, WALK | 2);
        if let Some(arms) = self.arms(scene) {
            (arms.visible, arms.stays, arms.animated) = (true, true, true);
            arms.attributes = LOOKS;
            arms.show(rules, ARMS_REST | 2);
            arms.doing = Doing::Carried;
        }
        self.place_arms(rules, scene, 0);
        (self.speed[X], self.speed[DEPTH]) = (WALKS, WALKS);
        self.head_to_target(scene);
    }

    /// Its speed goes to the target.
    fn head_to_target(&mut self, scene: &mut Scene) {
        let [x, depth] = [X, DEPTH].map(|i| scene.player.place[i] < self.place[i]);
        if x != (self.speed[X] < 0) {
            self.speed[X] = -self.speed[X];
            let left = self.speed[X] < 0;
            self.look_with_arms(scene, left);
        }
        if depth != (self.speed[DEPTH] < 0) {
            self.speed[DEPTH] = -self.speed[DEPTH];
        }
    }

    fn set_animated(&mut self, scene: &mut Scene, animated: bool) {
        self.animated = animated;
        if let Some(arms) = self.arms(scene) {
            arms.animated = animated;
        }
    }

    /// How far the target is, across and along.
    fn far_from_target(&self, scene: &Scene) -> [i16; 2] {
        [DEPTH, X].map(|i| {
            let far = whole(scene.player.place[i]).wrapping_sub(whole(self.place[i]));
            far.wrapping_abs()
        })
    }

    /// Falls to the back.
    fn fly_off(&mut self, scene: &Scene) {
        self.turn_to(Doing::Fall);
        self.strong.pull[X] = 0x3000;
        self.speed[HEIGHT] = -8 * ONE;
        self.speed[X] = 0x3_8000;
        if scene.player.animation & 2 != 0 {
            (self.speed[X], self.strong.pull[X]) = (-self.speed[X], -self.strong.pull[X]);
        }
    }

    /// Loses energy, and falls if there is none left.
    fn lose_energy(&mut self, scene: &Scene, damage: u8) {
        self.energy -= i16::from(damage);
        if self.energy <= 0 {
            self.fly_off(scene);
        }
    }

    /// What touches it. Says whether something did, and then it does not go on.
    fn is_met(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const PEPPER: u8 = thing::kind::PEPPER;
        match self.is_touched_by(rules, scene) {
            Touch::None => return false,
            Touch::Hits => match self.doing {
                Doing::Retreat => {
                    scene.player.contact = Contact::None;
                    return false;
                }
                Doing::Held => scene.player.contact = Contact::None,
                Doing::Charge => scene.player.message = 1,
                _ => {
                    self.struck &= !struck::ALONE;
                    self.turn_to(Doing::Grip);
                    (scene.player.contact, scene.player.message) = (Contact::Hit, 2);
                }
            },
            Touch::Struck => {
                scene.orders.ask(noise::HIT);
                self.doing = Doing::Hurt;
                if self.falls() {
                    self.fly_off(scene);
                }
                self.lose_energy(scene, scene.player.damage);
            }
            Touch::Near => {
                if let Some(doing) = Self::told(scene.player.message) {
                    self.turn_to(doing);
                }
            }
            Touch::Thrown(_) => {
                scene.orders.ask(noise::HIT);
                self.struck &= !struck::LET_GO;
                self.part = 0;
                let kind = self.toucher_kind(scene).unwrap_or(0);
                if kind == PEPPER {
                    self.doing = Doing::Choke;
                    return true;
                }
                let damage = if kind < PEPPER { self.toucher_damage(scene) } else { 1 };
                self.energy -= i16::from(damage);
                self.fly_off(scene);
            }
        }
        true
    }

    /// What it does when the player holds it, by the message.
    fn told(message: u8) -> Option<Doing> {
        match message {
            2 | 6 => Some(Doing::Lifted),
            0..=9 => Some(Doing::Held),
            10 => Some(Doing::Reel),
            _ => None,
        }
    }

    fn begin_as_strongman(&mut self, rules: &Rules, scene: &mut Scene) {
        scene.stage.knocks(0);
        self.stays = true;
        let slot = thing::free(scene.others, Some(scene.index), 0..PLACES).unwrap_or(PLACES);
        let mut arms = Self::new(ARMS, Doing::Appear);
        (arms.no_shadow, arms.in_front) = (true, self.in_front);
        scene.others[slot] = Some(arms);
        self.strong.arms = Some(slot as Slot);
        if self.distances != 0 && self.behavior & 1 == 0 {
            // The second one of two brings who waits for both.
            let mut pair = Self::new(PAIR, Doing::Appear);
            pair.strong.arms = Some(scene.index);
            if let Some(slot) = thing::free(scene.others, Some(scene.index), 0..PLACES) {
                scene.others[slot] = Some(pair);
            }
        }
        let [energy, strength] = rules.strongman.values[usize::from(scene.stage.level.min(3))];
        (self.energy, self.strength) = (energy.into(), strength);
        if self.behavior & 0xF != 0 {
            self.strength += 2;
            self.energy += if self.color >> 4 == 2 { 2 } else { 0 };
        } else {
            scene.stage.named = true;
        }
        self.turn_to(Doing::Approach);
        self.choose_as_strong(scene);
        self.stand_as_strongman(rules, scene);
    }

    fn walk_to_target(&mut self, rules: &Rules, scene: &mut Scene) {
        const FAR: [i16; 2] = [0x10, 0x18];
        if self.part == 0 {
            self.set_animated(scene, true);
            self.part = 1;
            self.stand_as_strongman(rules, scene);
            return self.look_to_target(scene);
        }
        if self.is_met(rules, scene) {
            return;
        }
        self.head_to_target(scene);
        let [across, along] = self.far_from_target(scene);
        if across < FAR[0] {
            self.set_animated(scene, false);
            (self.timer, self.doing) = (4, Doing::Pause);
            return;
        }
        self.place[DEPTH] += self.speed[DEPTH];
        if along >= FAR[1] {
            self.place[X] += self.speed[X];
        }
        self.place_arms(rules, scene, 0);
    }

    fn choose_as_strongman(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.is_met(rules, scene) {
            return;
        }
        if !self.ends() {
            return self.head_to_target(scene);
        }
        let [across, along] = self.far_from_target(scene);
        let alone = self.behavior & 0xF == 0;
        self.turn_to(if across >= if alone { 0x10 } else { 0x18 } {
            Doing::Approach
        } else if alone && (0x51..=0x70).contains(&along) && self.is_seen() {
            Doing::Retreat
        } else {
            Doing::Charge
        });
    }

    fn walk_away(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.part == 0 {
            self.set_animated(scene, true);
            self.stand_as_strongman(rules, scene);
            self.look_to_target(scene);
            (self.speed[X], self.speed[DEPTH]) = (-self.speed[X], 0);
            (self.part, self.timer) = (1, 0x14);
            return;
        }
        if self.is_met(rules, scene) {
            return;
        }
        if !self.is_seen() || self.ends() {
            self.set_animated(scene, false);
            self.choose_as_strong(scene);
            self.turn_to(Doing::Pause);
            self.timer = 4;
            return;
        }
        self.advance_all();
        self.place_arms(rules, scene, 0);
    }

    fn fall_as_strongman(&mut self, rules: &Rules, scene: &mut Scene) {
        match self.part {
            0 => {
                if self.energy <= 0 {
                    scene.orders.ask(noise::BOSS_CRY);
                }
                self.animated = false;
                self.pose(rules, scene, TURNED, FALLING);
                (self.strong.pull[1], self.speed[DEPTH], self.part) = (0x1_2000, 0, 1);
                self.stow_arms(scene);
            }
            1 if self.speed[HEIGHT] <= 0 => self.be_pulled(),
            1 => {
                (self.speed[HEIGHT], self.strong.pull[1]) = (0, 0xC000);
                (self.frame, self.part) = (self.frame + 1, 2);
            }
            2 => {
                self.come_down(scene);
                if self.part != 2 {
                    (self.timer, self.speed[HEIGHT]) = (6, 0);
                }
            }
            _ => {
                if !self.ends() {
                    return;
                }
                self.stop_being_thrown(scene);
                self.turn_to(Doing::Sprawl);
                if self.energy <= 0 {
                    self.doing = Doing::Die;
                    self.end_all(scene);
                }
            }
        }
    }

    /// The arms are not seen while it falls.
    fn stow_arms(&self, scene: &mut Scene) {
        if let Some(arms) = self.arms(scene) {
            (arms.visible, arms.animated, arms.frame) = (false, false, 0);
        }
    }

    fn be_pulled(&mut self) {
        self.speed[X] += self.strong.pull[X];
        self.speed[HEIGHT] += self.strong.pull[1];
        self.advance_all();
    }

    /// Falls, and goes up again from the floor until it has no speed.
    fn come_down(&mut self, scene: &mut Scene) {
        let floor = if scene.around.ground.round == LAST { FLOOR_OF_LAST } else { FLOOR };
        if whole(self.place[HEIGHT]) < whole(floor) {
            return self.be_pulled();
        }
        self.place[HEIGHT] = floor;
        scene.orders.ask(noise::CRASH);
        if self.speed[HEIGHT] <= ONE {
            self.speed[HEIGHT] = 0;
            (self.timer, self.part) = (0x1E, 3);
            return;
        }
        self.speed[HEIGHT] = -self.speed[HEIGHT] >> 3;
        self.advance_all();
    }

    /// The round is over when it has no energy, and the other one neither.
    fn end_all(&self, scene: &mut Scene) {
        if self.behavior & 1 != 0 {
            return;
        }
        match Self::pair(scene) {
            Some(pair) => pair.strong.gone |= 1 << (self.distances & 1),
            None => scene.end_fight(),
        }
    }

    /// Who waits for both, if they are two.
    fn pair<'a>(scene: &'a mut Scene) -> Option<&'a mut Self> {
        scene.others.iter_mut().take(PLACES).flatten().find(|other| other.kind == PAIR)
    }

    /// Whether the other one of two is still alive.
    fn is_other_alive(scene: &mut Scene) -> bool {
        let alive = |other: &Self| other.kind == KIND && other.doing != Doing::Die;
        Self::pair(scene).is_some() && scene.others.iter().take(PLACES).flatten().any(alive)
    }

    /// What waits for both of them. Says whether it is still there.
    pub(super) fn act_as_pair(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const BOTH: u8 = 3;
        if self.doing == Doing::Appear {
            (self.visible, self.stays, self.doing) = (false, true, Doing::Carried);
            let is_one = |other: &Option<Self>| other.is_some_and(|other| other.kind == KIND);
            self.strong.other = scene.others.iter().position(is_one).map(|slot| slot as Slot);
            self.behavior = self
                .strong
                .arms
                .and_then(|slot| scene.others[usize::from(slot)])
                .map_or(0, |maker| maker.behavior);
        }
        if self.strong.gone == BOTH {
            self.strong.gone = 0;
            scene.end_fight();
        }
        for (bit, slot) in [(1, self.strong.arms), (2, self.strong.other)] {
            let Some(slot) = slot.map(usize::from) else { continue };
            let Some(dead) = scene.others[slot].filter(|it| it.strong.gone != 0) else { continue };
            self.strong.count += bit;
            if let Some(arms) = dead.strong.arms {
                scene.others[usize::from(arms)] = None;
            }
            scene.others[slot] = None;
        }
        if self.strong.count != BOTH {
            return true;
        }
        if self.behavior != 0 {
            scene.stage.lose(&rules.looks, scene.around.ground.round, PAIR, 0);
            return false;
        }
        scene.stage.ends = true;
        true
    }

    fn charge_as_strongman(&mut self, rules: &Rules, scene: &mut Scene) {
        const SPEED: i32 = 12 * ONE;
        const NEAR: i16 = 0x10;
        match self.part {
            0 => {
                self.animated = true;
                self.pose(rules, scene, LOOKS, CHARGE | 2);
                (self.speed[X], self.speed[DEPTH]) = (-SPEED, 0);
                self.head_to_target(scene);
                self.part = 1;
                self.swing_arms(scene, Some(Doing::Hit));
            }
            1 => {
                if self.is_met(rules, scene) {
                    return;
                }
                if self.far_from_target(scene)[1] < NEAR {
                    self.animated = false;
                    (self.frame, self.timer, self.part) = (0, 2, 2);
                    if let Some(arms) = self.arms(scene) {
                        arms.strong.way = arms.strong.way & 0xFF | 0x100;
                    }
                    return;
                }
                self.advance_all();
                self.place_arms(rules, scene, 1);
                let seen = self.screen[0] as i16;
                if if self.speed[X] < 0 { seen <= 0x80 } else { seen >= 0x1C0 } {
                    self.stand_as_strongman(rules, scene);
                    self.head_to_target(scene);
                    self.turn_to(Doing::Pause);
                    self.timer = 1;
                }
            }
            2 => {
                if self.ends() {
                    (self.timer, self.part) = (0xF, 3);
                    self.pose(rules, scene, TURNED, STRIKE);
                    self.hide_arms(scene);
                }
            }
            _ => {
                if self.ends() {
                    self.struck &= !struck::ALONE;
                    self.turn_to(Doing::Retreat);
                }
                self.is_met(rules, scene);
                scene.player.contact = Contact::None;
            }
        }
    }

    /// Tells the arms to where it goes.
    fn swing_arms(&self, scene: &mut Scene, doing: Option<Doing>) {
        let right = self.speed[X] >= 0;
        if let Some(arms) = self.arms(scene) {
            arms.doing = doing.unwrap_or(arms.doing);
            arms.strong.way = arms.strong.way & 0xFF | i16::from(right) << 8;
        }
    }

    /// Catches the player, and throws them to the floor.
    fn lift_player(&mut self, rules: &Rules, scene: &mut Scene) {
        // The program compares the state with its sign, so it goes on with all of the last ones.
        if scene.player.state != State::Caught && (scene.player.state as u8) < 0x80 {
            if scene.player.let_go || self.frame == 3 {
                self.frame = 3;
            } else {
                self.strong.let_go = true;
            }
            return self.leave_player();
        }
        if self.part == 0 {
            let left = scene.player.place[X] < self.place[X];
            self.strong.way = if left { -1 } else { 1 };
            self.pose(rules, scene, HOLDING, LIFT);
            self.look_to_target(scene);
            (self.animated, self.strong.count, self.part) = (false, 0, 1);
            if let Some(arms) = self.arms(scene) {
                (arms.visible, arms.animated, arms.doing) = (false, false, Doing::Grip);
                arms.strong.way = self.strong.way;
            }
            (scene.player.contact, scene.player.message) = (Contact::Hit, 2);
            scene.player.place = self.place;
            set_whole(&mut scene.player.place[DEPTH], whole(self.place[DEPTH]) + 1);
            self.move_player(scene);
            return self.place_arms(rules, scene, 1);
        }
        if !self.ends() {
            if self.strong.count == 0 {
                (scene.player.contact, scene.player.message) = (Contact::Hit, 2);
                if self.timer == 1 {
                    scene.player.message = 0xB;
                }
            }
            return;
        }
        self.strong.count += 1;
        self.frame += 1;
        match self.strong.count {
            0 | 1 => {}
            2 => {
                self.attributes = LOOKS;
                if let Some(arms) = self.arms(scene) {
                    arms.visible = true;
                }
            }
            3 => {
                self.attributes = HOLDING;
                if let Some(arms) = self.arms(scene) {
                    arms.frame += 1;
                }
                scene.player.let_go = true;
                scene.player.left = self.left();
            }
            _ => {
                self.frame = 3;
                return self.leave_player();
            }
        }
        self.move_player(scene);
    }

    fn leave_player(&mut self) {
        self.struck &= !struck::ALONE;
        self.turn_to(Doing::Retreat);
    }

    /// The player goes with the arms, for some steps.
    fn move_player(&mut self, scene: &mut Scene) {
        const STEPS: [u8; 4] = [8, 4, 0x14, 0x14];
        const MOVED: [[i16; 2]; 4] = [[-28, 0], [32, -32], [8, -60], [-64, 16]];
        let i = usize::from(self.strong.count & 3);
        self.timer = STEPS[i];
        let [along, up] = MOVED[i];
        let along = if self.strong.way < 0 { along } else { -along };
        shift(&mut scene.player.place[X], along);
        shift(&mut scene.player.place[HEIGHT], up);
    }

    /// Goes to where the player has it.
    fn follow_player_hands(&mut self, rules: &Rules, scene: &Scene, how: usize) {
        let held_at = &rules.strongman.held_at[usize::from(scene.player.number).min(2)][how];
        let [along, up] = held_at[usize::from(scene.player.frame).min(3)];
        let along = if self.strong.way < 0 { -along } else { along };
        shift(&mut self.place[X], along);
        shift(&mut self.place[HEIGHT], up);
    }

    fn go_to_toucher(&mut self, scene: &Scene) {
        match self.toucher {
            Some(Who::Player(_)) => self.place = scene.player.place,
            Some(Who::Other(slot)) => {
                if let Some(other) = &scene.others[usize::from(slot)] {
                    self.place = other.place;
                }
            }
            None => {}
        }
    }

    /// The player throws it backwards.
    fn be_carried_back(&mut self, rules: &Rules, scene: &mut Scene) {
        const FACE_DOWN: u8 = 3;
        let frame = scene.player.frame;
        match self.part {
            0 if frame == 0 => {}
            0 => {
                (self.strong.count, self.attributes) = (frame, TURNED);
                self.frame += 1;
                self.part = 1;
                self.follow_player_hands(rules, scene, 1);
            }
            1 if frame == self.strong.count => {}
            1 => {
                self.strong.count = frame;
                if frame == FACE_DOWN {
                    Self::shake_street(scene);
                    scene.orders.ask(noise::CRASH);
                    (self.timer, self.part) = (10, 2);
                } else {
                    self.frame += 1;
                    if self.frame >= 2 {
                        (self.frame, self.attributes) = (2, LOOKS);
                    }
                }
                self.follow_player_hands(rules, scene, 1);
            }
            _ => {
                if !self.ends() {
                    return;
                }
                (self.frame, self.attributes) = (3, TURNED);
                self.speed[HEIGHT] = -4 * ONE;
                self.strong.pull = [0x2000, 0x8000];
                self.speed[X] = WALKS;
                if !self.left() {
                    self.strong.pull[X] = -self.strong.pull[X];
                    self.speed[X] = -self.speed[X];
                }
                self.struck &= !struck::ALONE;
                self.turn_to(Doing::Fall);
                self.energy -= 5;
            }
        }
    }

    /// Gets up, with the arms on the floor.
    fn get_up(&mut self, rules: &Rules, scene: &mut Scene) {
        self.pose(rules, scene, LOOKS, RISE | 2);
        if let Some(arms) = self.arms(scene) {
            (arms.visible, arms.animated, arms.attributes) = (true, false, LOOKS);
            arms.show(rules, ARMS_REST | 2);
        }
        self.head_to_target(scene);
        if self.doing == Doing::Sprawl {
            self.look_to_target(scene);
        }
        self.look_with_arms(scene, self.left());
        self.place_arms(rules, scene, 2);
    }

    /// Held by the player from the front, who says what comes.
    fn be_held_as_strongman(&mut self, rules: &Rules, scene: &mut Scene) {
        const FAR: i16 = 0x18;
        match self.part {
            0 => {
                self.stand_as_strongman(rules, scene);
                self.set_animated(scene, false);
                self.go_to_toucher(scene);
                let left = !self.toucher_looks_left(scene);
                self.animation = self.animation & !2 | u8::from(left) << 1;
                let x = whole(self.place[X]) + if left { FAR } else { -FAR };
                set_whole(&mut self.place[X], x);
                self.place[HEIGHT] = i32::from(self.floor(scene.around, [0; 3]).1) << 16;
                self.look_to_target(scene);
                (self.timer, self.part) = (0x28, 1);
                self.place_arms(rules, scene, 0);
            }
            1 => self.do_as_told(rules, scene),
            2 => {
                // It looks to where it went, not to who holds it.
                scene.orders.ask(noise::HIT);
                (self.timer, self.part) = (10, 3);
                set_whole(&mut self.strong.pull[X], 1);
                self.pose(rules, scene, LOOKS, HURT | 2);
                self.hide_arms(scene);
            }
            3 => {
                if self.ends() {
                    self.part = 0;
                } else {
                    self.shake();
                }
            }
            _ => {
                if self.ends() {
                    self.energy -= i16::from(scene.player.damage);
                    if scene.player.contact == Contact::Touching {
                        self.struck |= struck::LET_GO;
                    }
                    self.fly_off(scene);
                }
            }
        }
    }

    fn toucher_looks_left(&self, scene: &Scene) -> bool {
        match self.toucher {
            Some(Who::Player(_)) => scene.player.animation & 2 != 0,
            Some(Who::Other(slot)) => {
                scene.others[usize::from(slot)].is_some_and(|other| other.left())
            }
            None => false,
        }
    }

    fn do_as_told(&mut self, rules: &Rules, scene: &mut Scene) {
        let alone = self.struck & struck::ALONE != 0;
        self.struck &= !struck::ALONE;
        if alone {
            return self.turn_to(Doing::Retreat);
        }
        if self.ends() {
            if scene.player.message != 9 {
                self.struck |= struck::LET_GO;
                return self.turn_to(Doing::Retreat);
            }
            if self.is_touched_by(rules, scene) == Touch::Hits {
                (scene.player.contact, scene.player.message) = (Contact::Hit, 2);
                return self.turn_to(Doing::Grip);
            }
            scene.player.contact = Contact::None;
            return self.turn_to(Doing::Retreat);
        }
        match scene.player.message {
            0 => {
                scene.player.contact = Contact::None;
                self.turn_to(Doing::Retreat);
            }
            3 => {
                self.part = 2;
                self.lose_energy(scene, scene.player.damage);
                if self.doing == Doing::Fall {
                    self.struck |= struck::LET_GO;
                }
            }
            4 => (self.timer, self.part) = (6, 4),
            5 | 7 => self.turn_to(Doing::Rolled),
            6 => self.turn_to(Doing::Lifted),
            9 => self.timer = 0x1E,
            _ => {}
        }
    }

    fn die_as_strongman(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const BLINKS: u8 = 0x3C;
        const HIDDEN: u8 = 0x28;
        match self.part {
            0 => {
                scene.stage.beaten |= self.behavior & 1 == 0 && !Self::is_other_alive(scene);
                if self.behavior & 0xF != 0 {
                    (self.timer, self.part) = (0x50, 4);
                    self.give_points(rules, scene);
                } else {
                    (self.timer, self.part) = (0x14, 1);
                    self.get_up(rules, scene);
                }
            }
            1 => {
                if self.ends() {
                    (self.timer, self.part) = (0x14, 2);
                    self.pose(rules, scene, LOOKS, HURT | 2);
                    self.hide_arms(scene);
                }
            }
            2 => {
                if self.ends() {
                    (self.timer, self.strong.way, self.part) = (10, -2, 3);
                    self.speed[X] = -self.speed[X];
                    self.speed[DEPTH] = 0;
                    self.animated = false;
                    self.pose(rules, scene, TURNED, FALLING);
                    self.frame += 1;
                    self.place[HEIGHT] = FLOOR;
                    scene.orders.ask(noise::CRASH);
                    self.stow_arms(scene);
                }
            }
            3 => {
                if self.ends() {
                    self.place[HEIGHT] = FLOOR;
                    (self.timer, self.part) = (0x50, 4);
                    self.give_points(rules, scene);
                } else {
                    let height = whole(self.place[HEIGHT]) + self.strong.way;
                    set_whole(&mut self.place[HEIGHT], height);
                    self.strong.way = -self.strong.way;
                }
            }
            4 => {
                if self.ends() {
                    self.part = 5;
                    return true;
                }
                if self.timer > BLINKS {
                    return true;
                }
                (self.no_shadow, self.shadow) = (true, false);
                if self.timer < HIDDEN {
                    self.visible = false;
                } else if self.timer & 1 != 0 {
                    self.visible = !self.visible;
                }
            }
            _ => {
                const LESSER: u8 = 2;
                if self.color >> 4 != LESSER && Self::pair(scene).is_some() {
                    self.strong.gone = 1;
                    return true;
                }
                if let Some(arms) = self.strong.arms {
                    scene.others[usize::from(arms)] = None;
                }
                if self.color >> 4 != 0 {
                    scene.stage.lose(&rules.looks, scene.around.ground.round, KIND, self.color);
                    return false;
                }
                (scene.stage.beaten, scene.stage.ends) = (true, true);
            }
        }
        true
    }

    /// Held by the player from behind, who may throw it.
    fn be_grabbed_behind(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.part == 0 {
            (self.animated, self.attributes) = (false, LOOKS);
            let left = scene.player.animation & 2 != 0;
            self.strong.way = if left { 1 } else { -1 };
            self.show(rules, CARRIED[usize::from(left)]);
            self.go_to_toucher(scene);
            self.follow_player_hands(rules, scene, 0);
            (self.speed[DEPTH], self.timer, self.part) = (0, 0x1E, 1);
            return self.hide_arms(scene);
        }
        let alone = self.struck & struck::ALONE != 0;
        self.struck &= !struck::ALONE;
        if alone || self.ends() {
            return self.turn_to(Doing::Retreat);
        }
        match scene.player.message {
            6 => self.turn_to(Doing::Throw),
            2 => {}
            _ => self.turn_to(Doing::Retreat),
        }
    }

    /// The player throws it ahead.
    fn be_thrown_as_strongman(&mut self, rules: &Rules, scene: &mut Scene) {
        match self.part {
            0 => {
                self.animated = false;
                self.hide_arms(scene);
                let right = (scene.player.animation & 2 != 0) == (scene.player.number == 2);
                self.strong.way = if right { 1 } else { -1 };
                self.attributes = TURNED;
                self.show(rules, THROWN[usize::from(right)]);
                (self.frame, self.part) = (self.frame + 1, 1);
                self.be_thrown(scene);
                self.go_to_toucher(scene);
                self.follow_player_hands(rules, scene, 2);
                let side = i32::from(self.strong.way);
                self.speed = [4 * ONE * side, 0, -10 * ONE];
                self.strong.pull = [0x4000 * side, 0x1_2000];
            }
            1 if whole(self.speed[HEIGHT]) < 0 => self.be_pulled(),
            1 => {
                let side = self.strong.way;
                shift(&mut self.place[X], 0x30 * side);
                self.speed[X] = 4 * ONE * i32::from(side);
                (self.speed[HEIGHT], self.strong.pull[1]) = (0x2_8000, 0x1_2000);
                (self.frame, self.part) = (self.frame + 1, 2);
            }
            2 if whole(self.place[HEIGHT]) < whole(FLOOR) => {
                self.speed[HEIGHT] += self.strong.pull[1];
                self.advance_all();
            }
            2 => {
                Self::shake_street(scene);
                scene.orders.ask(noise::CRASH);
                self.place[HEIGHT] = FLOOR;
                self.speed[HEIGHT] = -3 * ONE;
                (self.timer, self.part) = (0, 3);
                self.advance_all();
            }
            3 => {
                self.come_down(scene);
                if self.timer != 0x1E {
                    return;
                }
                self.stop_being_thrown(scene);
                self.energy -= 4;
                if self.energy > 0 {
                    self.speed[X] >>= 1;
                    self.speed[HEIGHT] = 0;
                    (self.timer, self.part) = (5, 4);
                } else {
                    scene.orders.ask(noise::BOSS_CRY);
                    self.turn_to(Doing::Die);
                    self.end_all(scene);
                }
            }
            _ => {
                if self.ends() {
                    self.struck &= !struck::ALONE;
                    self.turn_to(Doing::Sprawl);
                } else {
                    self.advance_all();
                }
            }
        }
    }

    /// In a cloud of pepper.
    fn choke_as_strongman(&mut self, rules: &Rules, scene: &mut Scene) {
        match self.part {
            0 | 1 => {
                if self.part == 0 {
                    self.strong.way = 3;
                }
                (self.timer, self.part) = (10, 2);
                self.pose(rules, scene, LOOKS, HURT | 2);
                self.look_to_target(scene);
                self.hide_arms(scene);
            }
            2 => {
                if self.ends() {
                    (self.timer, self.part) = (10, 3);
                    self.stand_as_strongman(rules, scene);
                    self.set_animated(scene, false);
                }
                self.is_met(rules, scene);
            }
            _ => {
                if self.ends() {
                    self.strong.way -= 1;
                    if self.strong.way <= 0 {
                        self.choose_as_strong(scene);
                        self.stand_as_strongman(rules, scene);
                        self.head_to_target(scene);
                        self.turn_to(Doing::Pause);
                        self.timer = 1;
                        return;
                    }
                    self.part = 1;
                }
                self.is_met(rules, scene);
            }
        }
    }

    pub(super) fn act_as_arms(&mut self, rules: &Rules) {
        let told = whole_byte(self.strong.way);
        let forget = self.strong.way & 0xFF;
        match self.doing {
            Doing::Appear => {
                (self.visible, self.shadow) = (true, false);
                (self.no_shadow, self.stays, self.animated) = (true, true, true);
                self.attributes = LOOKS;
                self.show(rules, ARMS_REST | 2);
                self.doing = Doing::Carried;
            }
            Doing::Hit => {
                self.attributes = TURNED;
                self.strong.way = forget;
                self.show(rules, ARMS_OUT[usize::from(told)]);
                self.doing = Doing::Reach;
            }
            Doing::Reach if told => {
                self.strong.way = forget;
                self.show(rules, ARMS_BACK[usize::from(self.left())]);
                self.doing = Doing::Carried;
            }
            Doing::Grip => {
                self.attributes = HOLDING;
                self.animation = ARMS_HOLD[usize::from(self.strong.way < 0)];
                (self.frame, self.strong.way, self.doing) = (0, 0, Doing::Carried);
            }
            _ => {}
        }
    }
}

/// Moves something some pixels.
fn shift(place: &mut i32, by: i16) {
    let to = whole(*place).wrapping_add(by);
    set_whole(place, to);
}

/// The program looks only at the high byte of some words.
fn whole_byte(word: i16) -> bool {
    word >> 8 != 0
}

#[cfg(test)]
pub(super) mod tests {
    use super::{super::thing::tests::Street, *};
    use crate::{player::Pad, police, stage::flag};

    const NOTHING: Pad = Pad { held: 0, pressed: 0 };
    const FLIES: State = State::Knocked;

    pub fn tables() -> Tables {
        Tables {
            values: [[0x20, 0x10], [0x20, 0x20], [0x20, 0x40], [0x34, 0x40]],
            arms_at: [[-4, -43], [0, -43], [-4, -27]],
            held_at: [[[[32, 0], [48, 0], [8, -12], [68, 0]]; 3]; 3],
        }
    }

    /// The player is at 200, and the end of the round has come.
    fn street(x: i32, energy: i16) -> Street {
        let mut street = Street::new();
        street.world.stage.flags = flag::LAST;
        street.world.stage.level = 1;
        for (kind, actions) in &mut street.rules.of_things {
            if is_here(*kind) {
                for boxes in actions.iter_mut().flatten().flat_map(|(_, boxes)| boxes).flatten() {
                    boxes[0] = 0;
                }
            }
        }
        let place = [x * ONE, 60 * ONE, FLOOR];
        street.world.others[0] = Some(Enemy { place, ..Enemy::new(KIND, Doing::Arrive) });
        street.step(NOTHING);
        let this = man(&mut street);
        assert_eq!((this.doing, this.energy, this.strength), (Doing::Approach, 0x20, 0x20));
        this.energy = energy;
        street
    }

    fn man(street: &mut Street) -> &mut Enemy {
        street.world.others[0].as_mut().unwrap()
    }

    #[test]
    fn it_has_arms_that_go_with_it() {
        let mut street = street(380, 0x20);
        assert!(street.world.stage.named);
        for _ in 0..4 {
            street.step(NOTHING);
        }
        let this = *man(&mut street);
        let arms = street.world.others[usize::from(this.strong.arms.unwrap())].unwrap();
        assert_eq!((arms.kind, arms.doing, arms.visible), (ARMS, Doing::Carried, true));
        assert_eq!(whole(arms.place[HEIGHT]), whole(this.place[HEIGHT]) - 43);
        assert_eq!((this.left(), arms.left()), (true, true));
    }

    #[test]
    fn it_comes_near_and_charges() {
        let mut street = street(380, 0x20);
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Charge));
        let from = man(&mut street).place[X];
        assert!(street.until(|world| world.others[0].unwrap().part == 2));
        assert!(man(&mut street).place[X] < from);
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Retreat));
    }

    #[test]
    fn it_lifts_who_it_catches_and_throws_them() {
        let mut street = street(230, 0x20);
        let this = man(&mut street);
        (this.doing, this.part) = (Doing::Grip, 0);
        let player = &mut street.world.player;
        (player.state, player.held, player.other) =
            (State::Caught, Some(Who::Other(0)), Some(Who::Other(0)));
        assert!(street.until(|world| world.player.state == State::Tossed));
        assert!(street.until(|world| world.player.state == FLIES));
        let player = &street.world.player;
        assert!(player.place[HEIGHT] < FLOOR && player.can_land && !player.let_go);
        assert_eq!(player.owed, Some(0x20));
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Retreat));
    }

    #[test]
    fn who_escapes_is_not_thrown() {
        let mut street = street(230, 0x20);
        let this = man(&mut street);
        (this.doing, this.part) = (Doing::Grip, 0);
        street.step(NOTHING);
        let this = *man(&mut street);
        assert_eq!((this.doing, this.strong.let_go), (Doing::Retreat, true));
        assert_eq!(street.world.player.state, State::Stand);
    }

    #[test]
    fn the_police_hurts_it_when_it_goes_away() {
        let mut street = street(380, 0x20);
        street.step(NOTHING);
        let place = man(&mut street).place;
        street.world.police = Some(police::Police::default());
        for _ in 0..40 {
            street.step(NOTHING);
        }
        let this = *man(&mut street);
        assert_eq!((this.place, this.energy, this.strong.warned), (place, 0x20, Some(false)));
        street.world.police = None;
        street.step(NOTHING);
        assert_eq!((man(&mut street).energy, street.doing(0)), (0x16, Some(Doing::Fall)));
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Sprawl));
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Approach));
    }

    #[test]
    fn it_falls_when_a_player_comes_back() {
        let mut street = street(380, 0x20);
        street.world.stage.knocked = 3;
        street.step(NOTHING);
        assert_eq!((street.doing(0), street.world.stage.knocked), (Some(Doing::Fall), 2));
        assert_eq!(man(&mut street).energy, 0x20);
    }

    #[test]
    fn the_round_ends_when_it_dies() {
        let mut street = street(380, 0);
        let this = man(&mut street);
        (this.doing, this.part) = (Doing::Fall, 0);
        street.world.others[5] =
            Some(Enemy { visible: true, attributes: 1, ..super::super::tests::enemy(300) });
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Die));
        assert_eq!(street.world.others[5].unwrap().doing, Doing::Down);
        assert!(!street.world.stage.ends);
        assert!(street.until(|world| world.stage.beaten && world.stage.ends));
        assert!(street.world.others.iter().flatten().all(|other| other.kind != ARMS));
    }

    #[test]
    fn it_does_what_the_player_who_holds_it_says() {
        let held = |message| {
            let mut street = street(230, 0x20);
            let this = man(&mut street);
            (this.doing, this.toucher) = (Doing::Held, Some(Who::Player(0)));
            let ground = crate::ground::Ground::flat(crate::ground::Floor::Still, 160);
            for _ in 0..2 {
                street.world.player.message = message;
                let around = crate::player::tests::around(&ground);
                street.world.act(0, &street.rules, &around);
            }
            (man(&mut street).doing, man(&mut street).part)
        };
        assert_eq!(held(0), (Doing::Retreat, 0));
        assert_eq!(held(1), (Doing::Held, 1));
        assert_eq!(held(3), (Doing::Held, 2));
        assert_eq!(held(4), (Doing::Held, 4));
        assert_eq!(
            [5, 6, 7].map(held).map(|(doing, _)| doing),
            [Doing::Rolled, Doing::Lifted, Doing::Rolled]
        );
    }

    #[test]
    fn thrown_it_reaches_the_floor_and_gets_up() {
        let mut street = street(230, 0x20);
        let this = man(&mut street);
        (this.doing, this.part, this.toucher) = (Doing::Rolled, 0, Some(Who::Player(0)));
        street.step(NOTHING);
        assert!(street.world.thrown.contains(&Some(0)));
        assert!(street.until(|world| world.others[0].unwrap().place[HEIGHT] < FLOOR));
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Sprawl));
        assert_eq!((man(&mut street).energy, street.world.thrown), (0x1C, [None; 5]));
    }

    #[test]
    fn two_have_to_die_for_the_round_to_end() {
        let mut street = street(380, 0x20);
        let place = man(&mut street).place;
        street.world.others[5] = Some(Enemy { place, ..Enemy::new(KIND, Doing::Arrive) });
        let mut pair = Enemy::new(PAIR, Doing::Appear);
        pair.strong.arms = Some(5);
        street.world.others[6] = Some(pair);
        street.step(NOTHING);
        let is_there = |street: &Street, slot: usize| street.world.others[slot].is_some();
        for (slot, ends) in [(5, false), (0, true)] {
            street.world.others[slot].as_mut().unwrap().strong.gone = 1;
            street.step(NOTHING);
            street.step(NOTHING);
            assert!(!is_there(&street, slot) && is_there(&street, 6));
            assert_eq!(street.world.stage.ends, ends);
        }
    }
}
