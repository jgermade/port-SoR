//! The enemy at the end of the fourth round, which breathes fire while it runs, and falls on who tries to throw it.
//!
//! Its states are at `$0174F4`. It has most of them from [`super::boss`]: here is only what it does alone, and how it
//! is thrown. Its fire is another object.

use super::{DEPTH, Doing, Enemy, HEIGHT, Rules, Scene, Touch, X, boss::PLACES, noise, whole};
use crate::player::{Contact, ONE, Slot, set_whole};

/// The enemy.
pub const KIND: u8 = 0x57;
/// Its fire.
pub const FIRE: u8 = 0x97;
/// The animations of both.
pub(super) const ANIMATIONS: u32 = 0x2_EF62;

/// The cells and colors of its fire.
const FIRE_LOOKS: u16 = 0x025C;
const HALF: i32 = ONE / 2;
const FASTEST: i32 = 6 * ONE;

/// Places in the table of animations.
const RUN: u8 = 4;
const CRUSHED: u8 = 0x18;
const THROWN: u8 = 0x34;
const BREATHE_IN: u8 = 0x24;
const FLAME_BEGINS: u8 = 0x38;
const FLAME: u8 = 0x3C;
const TURN: u8 = 0x30;

/// The parts of a hit.
mod part {
    pub const RUN: u8 = 3;
    /// It has gone past the player.
    pub const GO_PAST: u8 = 4;
}

impl Enemy {
    pub(super) fn plan_with_fire(&mut self, rules: &Rules, scene: &mut Scene) {
        let Some(()) = self.begin_with_fire(rules, scene) else { return };
        if self.boss.plan != 0 {
            // It turns.
            self.boss.pause = self.boss.pause.wrapping_sub(1);
            if self.boss.pause == 0 {
                self.boss.plan = 0;
                self.be_alone(rules);
            }
            return;
        }
        let ahead = if self.boss.pair == 2 { ONE } else { HALF };
        if self.left() != self.boss.side[X] {
            self.stand_still();
            (self.boss.plan, self.boss.pause) = (1, 10);
            return self.turn(rules, TURN);
        }
        // The program turns only the pixels round, and so the second one is faster to the left.
        self.speed[X] = if self.left() { ahead ^ !0xFFFF } else { ahead };
        let [along, across] = self.boss.far;
        let away = match across {
            ..0x50 => -HALF,
            0x50..0x60 => 0,
            _ => HALF,
        };
        self.speed[DEPTH] = if self.boss.side[DEPTH] { -away } else { away };
        if along >= 0xB0 {
            return self.walk_in_picture();
        }
        (self.boss.pause, self.doing) = (5, Doing::Hit);
        self.go_on_as(rules, BREATHE_IN, self.boss.side[X]);
    }

    /// What it does first in a step. `None` if that is all.
    fn begin_with_fire(&mut self, rules: &Rules, scene: &mut Scene) -> Option<()> {
        self.struck &= super::struck::DOWN;
        let seat = self.choose_with_fire(scene);
        scene.turn_to(seat);
        self.boss.lay = false;
        for i in [X, DEPTH] {
            self.see(i, whole(scene.player.place[i]));
        }
        self.suffer_as_boss(rules, scene).map(|_| ())
    }

    /// Which player it looks for. When there are two of them, it goes on with the same one until it has run, and two
    /// enemies change each time that they fall.
    pub(super) fn choose_with_fire(&mut self, scene: &Scene) -> u8 {
        if self.boss.hold != 0 {
            return self.target;
        }
        let players = [0, 1].map(|seat| scene.see_fighter(seat));
        let chosen = if !(players[0].counted && players[1].counted) {
            players[1].counted.into()
        } else {
            self.boss.wait ^= u8::from(self.boss.lay);
            let changed = self.boss.wait & 1;
            match self.boss.pair {
                1 => changed,
                2.. => 1 - changed,
                _ if core::mem::replace(&mut self.boss.keeps, true) => return self.boss.chosen,
                _ => {
                    // The one who is further.
                    let far = players.map(|player| {
                        whole(player.place[X]).wrapping_sub(whole(self.place[X])).unsigned_abs()
                    });
                    (far[1] >= far[0]).into()
                }
            }
        };
        self.boss.chosen = chosen;
        chosen
    }

    /// Has another animation at the same frame.
    fn go_on_as(&mut self, rules: &Rules, animation: u8, left: bool) {
        let (frame, left_steps) = (self.frame, self.left_steps);
        self.begin(rules, animation, left);
        (self.frame, self.left_steps) = (frame, left_steps);
    }

    /// Goes on, but not out of the picture.
    fn walk_in_picture(&mut self) {
        let seen = self.screen[0] as i16;
        let out = match seen {
            ..0x50 => seen - 0x50,
            _ => (seen - 0x1F0).max(0),
        };
        let x = whole(self.place[X]).wrapping_sub(out);
        set_whole(&mut self.place[X], x);
        self.slide_on();
    }

    pub(super) fn strike_with_fire(&mut self, rules: &Rules, scene: &mut Scene) {
        const WAITS: [(u8, u8); 3] = [(0x28, 5), (0x2C, 10), (RUN, 0)];
        let Some(()) = self.begin_with_fire(rules, scene) else { return };
        let [along, across] = self.boss.far;
        match self.boss.plan {
            plan @ 0..part::RUN => {
                self.boss.pause = self.boss.pause.wrapping_sub(1);
                if self.boss.pause != 0 {
                    return self.walk_in_picture();
                }
                let (animation, steps) = WAITS[usize::from(plan)];
                if plan + 1 == part::RUN {
                    self.breathe(rules, scene);
                    scene.orders.ask(noise::BREATH);
                    self.speed[X] = if self.left() { -2 * ONE } else { 2 * ONE };
                    // It aims to where the player is now.
                    let aim = (i32::from(across) << 8) / i32::from((along / 2).max(1));
                    let aim = (aim << 8).min(FASTEST);
                    self.speed[DEPTH] = if self.boss.side[DEPTH] { -aim } else { aim };
                } else {
                    self.boss.pause = steps;
                }
                self.boss.plan += 1;
                self.go_on_as(rules, animation, self.left());
            }
            part::RUN => {
                if self.left() != self.boss.side[X] && along >= 0x50 {
                    (self.boss.plan, self.boss.coming) = (part::GO_PAST, 0x14);
                }
                let faster = |speed: i32| {
                    let fast = (speed.abs() + 0x2000).min(FASTEST);
                    if speed < 0 { -fast } else { fast }
                };
                self.speed[X] = faster(self.speed[X]);
                if across >= 8 {
                    self.speed[DEPTH] = faster(self.speed[DEPTH]);
                }
                self.slide_on();
            }
            _ => {
                self.boss.coming = self.boss.coming.wrapping_sub(1);
                if self.boss.coming != 0 && (0x50..0x1F0).contains(&(self.screen[0] as i16)) {
                    return self.slide_on();
                }
                (self.boss.keeps, self.boss.plan, self.doing) = (false, 0, Doing::Decide);
                self.go_on_as(rules, super::STAND, self.left());
            }
        }
    }

    fn breathe(&mut self, rules: &Rules, scene: &mut Scene) {
        let after = usize::from(scene.index) + 1..PLACES;
        let Some(slot) = after.into_iter().find(|slot| scene.others[*slot].is_none()) else {
            return;
        };
        self.boss.partner = Some(slot as Slot);
        let mut fire = Self::new(FIRE, Doing::Carried);
        (fire.attributes, fire.animated, fire.stays) = (FIRE_LOOKS, true, true);
        (fire.strength, fire.target) = (self.boss.strength, self.target);
        fire.boss.partner = Some(scene.index);
        fire.begin(rules, FLAME_BEGINS, false);
        fire.follow_mouth(self);
        scene.others[slot] = Some(fire);
    }

    fn follow_mouth(&mut self, owner: &Self) {
        const AHEAD: i16 = 0x14;
        let left = owner.left();
        self.animation = self.animation & !2 | u8::from(left) << 1;
        let up = if matches!(owner.frame, 0 | 0x15) { 0x33 } else { 0x34 };
        for (i, far) in [(X, if left { -AHEAD } else { AHEAD }), (DEPTH, 4), (HEIGHT, -up)] {
            set_whole(&mut self.place[i], whole(owner.place[i]).wrapping_add(far));
        }
    }

    /// Says whether it is still there.
    pub(super) fn act_as_flame(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const LAST_FRAME: u8 = 2;
        let touch = self.touch(rules, scene);
        if touch != Touch::None {
            scene.turn_to_who(self.toucher);
        }
        match touch {
            Touch::Near => scene.player.contact = Contact::None,
            // This knocks down.
            Touch::Hits => scene.player.message = 1,
            _ => {}
        }
        let owner = self.boss.partner.and_then(|slot| scene.others[usize::from(slot)]);
        let Some(owner) = owner else { return false };
        if self.doing == Doing::Carried {
            if self.left_steps == 1 && self.frame == LAST_FRAME {
                self.begin(rules, FLAME, false);
                self.doing = Doing::Fly;
            }
        } else if owner.doing != Doing::Hit {
            return false;
        }
        self.follow_mouth(&owner);
        true
    }

    /// It is too heavy, and falls on who tries to throw it.
    fn crush(&mut self, scene: &mut Scene, steps: u8) {
        (scene.player.contact, scene.player.message) = (Contact::Hit, 1);
        self.strength = self.boss.strength;
        self.timer -= steps;
        self.boss.bounces -= 1;
        let depth = whole(self.place[DEPTH]).wrapping_add(1);
        set_whole(&mut self.place[DEPTH], depth);
    }

    /// Who has no energy left falls while they hold it.
    fn let_who_holds_it_fall(scene: &mut Scene) {
        if scene.player.energy == 0 {
            scene.player.hurt = false;
        }
    }

    /// Over the player, or it seems so.
    pub(super) fn fall_on_player(&mut self, rules: &Rules, scene: &mut Scene) {
        const LEAVES: u8 = 0x29;
        const CRUSHES: u8 = 0x24;
        if self.boss.bounces == 0 {
            return self.go_on_flying(rules, scene);
        }
        if self.timer < CRUSHES {
            Self::let_who_holds_it_fall(scene);
        }
        match self.timer {
            LEAVES => {
                self.animation = THROWN;
                set_whole(&mut self.speed[HEIGHT], -5);
                let up = whole(self.place[HEIGHT]).wrapping_sub(0x30);
                set_whole(&mut self.place[HEIGHT], up);
                let left = scene.player.animation & 2 != 0;
                self.animation |= u8::from(left) << 1;
                set_whole(&mut self.speed[X], 0);
                let x = whole(self.place[X]).wrapping_add(if left { -0x10 } else { 0x10 });
                set_whole(&mut self.place[X], x);
            }
            0x1B => scene.player.speed[HEIGHT] = 0,
            now if now < LEAVES => {
                if now == CRUSHES {
                    self.crush(scene, 8);
                }
                if self.sink() {
                    self.boss.bounces -= 1;
                    match self.boss.bounces {
                        0 => {
                            (self.speed[X], self.speed[HEIGHT]) = (0, 0);
                            scene.orders.ask(noise::CRASH);
                        }
                        1 => {
                            self.speed[X] >>= 1;
                            set_whole(&mut self.speed[HEIGHT], -2);
                            Self::shake_street(scene);
                        }
                        _ => {
                            set_whole(&mut self.speed[HEIGHT], -8);
                            self.animation -= 8;
                            Self::shake_street(scene);
                        }
                    }
                }
            }
            _ => {}
        }
        self.go_on_flying(rules, scene);
    }

    /// Lifted from behind.
    pub(super) fn fall_from_behind(&mut self, rules: &Rules, scene: &mut Scene) {
        const LIFTED: u8 = 0x28;
        const CRUSHES: u8 = 0x26;
        let mut leaves = None;
        if self.boss.bounces != 0 {
            if self.timer < CRUSHES {
                Self::let_who_holds_it_fall(scene);
            }
            match self.timer {
                LIFTED => {
                    self.animation = super::boss::LIFTED;
                    self.boss.bounces -= 1;
                    let left = scene.player.animation & 2 != 0;
                    self.be_moved(rules, 0, left, if left { 1 } else { -1 });
                }
                CRUSHES => {
                    self.crush(scene, 10);
                    let up = whole(self.place[HEIGHT]).wrapping_sub(8);
                    set_whole(&mut self.place[HEIGHT], up);
                    let x = whole(self.place[X]);
                    let x = x.wrapping_add(if self.left() { -0x10 } else { 0x10 });
                    set_whole(&mut self.place[X], x);
                    leaves = Some([-1, -2]);
                }
                0x1B => scene.player.speed[HEIGHT] = 0,
                _ => {}
            }
        }
        if leaves.is_none() && self.timer < 0x1D && self.sink() && self.speed[X] != 0 {
            if self.animation & !2 == CRUSHED {
                (self.speed[X], self.speed[HEIGHT]) = (0, 0);
            } else {
                self.begin(rules, CRUSHED, !self.boss.side[X]);
                leaves = Some([-3, -3]);
            }
        }
        if let Some([along, up]) = leaves {
            self.speed[X] = if self.left() { -along } else { along } * ONE;
            self.speed[HEIGHT] = up * ONE;
            scene.orders.ask(noise::CRASH);
        }
        self.go_on_flying(rules, scene);
    }

    /// Thrown to the front.
    pub(super) fn fall_to_front(&mut self, rules: &Rules, scene: &mut Scene) {
        const LEAVES: u8 = 0x2D;
        const CRUSHES: u8 = 0x29;
        if self.boss.bounces == 0 || self.timer > LEAVES {
            return self.go_on_flying(rules, scene);
        }
        if self.timer < CRUSHES {
            Self::let_who_holds_it_fall(scene);
        }
        if self.timer == LEAVES {
            self.animation = THROWN;
            set_whole(&mut self.speed[HEIGHT], -4);
            let right = scene.player.animation & 2 == 0;
            self.be_moved(rules, 3, right, if right { -1 } else { 1 });
            set_whole(&mut self.speed[X], 0);
            return self.go_on_flying(rules, scene);
        }
        match self.timer {
            CRUSHES => self.crush(scene, 8),
            0x27 => scene.player.speed[HEIGHT] = 0,
            _ => {}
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
                }
                _ => {
                    set_whole(&mut self.speed[HEIGHT], -2);
                    self.animation += 4;
                    scene.orders.ask(noise::CRASH);
                }
            }
        }
        self.go_on_flying(rules, scene);
    }
}

#[cfg(test)]
mod tests {
    use super::super::thing::tests::{NOTHING, Street};
    use super::*;
    use crate::player::Fighter;

    /// It is at this place, and a player at 200.
    fn street(x: i32) -> Street {
        let mut street = Street::new();
        let place = [x * ONE, 60 * ONE, 160 * ONE];
        street.world.others[0] = Some(Enemy { place, ..Enemy::new(KIND, Doing::Arrive) });
        street.step(NOTHING);
        assert_eq!(street.doing(0), Some(Doing::Decide));
        street
    }

    #[test]
    fn it_breathes_fire_while_it_runs() {
        let mut street = street(330);
        assert!(street.until(|world| world.others[1].is_some_and(|fire| fire.kind == FIRE)));
        let [boss, fire] = [0, 1].map(|slot| street.world.others[slot].unwrap());
        assert_eq!((boss.doing, boss.boss.plan, boss.strength), (Doing::Hit, part::RUN, 0));
        assert!(boss.speed[X] < 0 && fire.place[X] < boss.place[X]);
        assert!(street.world.orders.iter().any(|sound| sound == noise::BREATH));
        // It goes out when the one that breathes it stops.
        street.world.others[1].as_mut().unwrap().doing = Doing::Fly;
        street.world.others[0].as_mut().unwrap().doing = Doing::Decide;
        street.step(NOTHING);
        assert!(street.world.others[1].is_none());
    }

    #[test]
    fn it_goes_past_and_turns() {
        let mut street = street(330);
        assert!(street.until(|world| world.others[0].unwrap().boss.plan == part::GO_PAST));
        assert!(whole(street.world.others[0].unwrap().place[X]) < 200);
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Decide));
        assert!(street.until(|world| !world.others[0].unwrap().left()));
    }

    #[test]
    fn it_stays_with_the_player_who_was_further() {
        let mut street = street(260);
        street.world.mate = Fighter {
            counted: true,
            place: [380 * ONE, 60 * ONE, 160 * ONE],
            ..street.world.player
        };
        street.world.others[0].as_mut().unwrap().boss.keeps = false;
        street.step(NOTHING);
        let target = |street: &Street| street.world.others[0].unwrap().boss.chosen;
        assert_eq!(target(&street), 1);
        street.world.mate.place[X] = 270 * ONE;
        street.step(NOTHING);
        assert_eq!(target(&street), 1);
        // If that one goes, there is only the other one.
        street.world.mate = Fighter::absent();
        street.step(NOTHING);
        assert_eq!(target(&street), 0);
    }

    #[test]
    fn who_throws_it_is_crushed() {
        let mut street = street(230);
        let boss = street.world.others[0].as_mut().unwrap();
        (boss.doing, boss.timer, boss.boss.bounces, boss.boss.strength) =
            (Doing::Overturned, 0x25, 3, 32);
        set_whole(&mut boss.place[HEIGHT], 100);
        street.step(NOTHING);
        street.step(NOTHING);
        let boss = street.world.others[0].unwrap();
        assert_eq!((boss.boss.bounces, boss.strength), (2, 32));
        assert_eq!(street.world.player.message, 1);
    }
}
