//! The enemies of kinds `$20` and `$23`: they have a knife, or something longer. Without it they are like those of kind
//! `$22`.

use super::{DEPTH, Doing, Enemy, Rules, Scene, X, kind, thing, whole};
use crate::orders::noise;

/// The animations that only these kinds have.
const WALKING_WITH_KNIFE: u8 = 0x1C;
const THROWING_KNIFE: u8 = 0x28;
const STABBING: u8 = 0x2C;
const RUNNING_WITH_KNIFE: u8 = 0x38;
/// With a bat, and a little further with a pipe.
const WALKING: u8 = 0x20;
const HITTING: u8 = 0x30;
const WITH_PIPE: u8 = 4;
/// From where they stab.
const STAB: u8 = 0x14;

impl Enemy {
    /// Thrown, or knocked down. They lose what they have, and then most of them are another kind of enemy.
    pub(super) fn be_disarmed(&mut self, scene: &mut Scene) {
        if self.kind == kind::KNIFER {
            // This is where the ones of kind `$22` go down too.
            self.doing = Doing::Fall;
            if self.energy < 0 {
                return self.drop_weapon(scene);
            }
            if self.behavior == 1 {
                return;
            }
        }
        (self.kind, self.behavior, self.doing) = (kind::COMMON, 0, Doing::Down);
        self.drop_weapon(scene);
    }

    /// Running past the player with the knife ahead.
    pub(super) fn run_past(&mut self, rules: &Rules, scene: &mut Scene) {
        const PACE: u16 = 0x500;
        if self.first(0) {
            if !self.choose_target(scene) {
                return;
            }
            if !core::mem::replace(&mut self.armed, true)
                && !self.take_weapon(thing::kind::KNIFE, scene)
            {
                return;
            }
            self.begin_to_player(rules, RUNNING_WITH_KNIFE, scene.player);
            let goal = [X, DEPTH].map(|i| whole(scene.player.place[i]));
            self.aim(rules, scene.around, goal, PACE);
            self.animated = true;
            if self.is_far() {
                return;
            }
        }
        match self.is_touched(rules, scene) {
            None => return,
            Some(true) => scene.fighter(self.toucher).message = 1,
            Some(false) => {}
        }
        if !self.has_done(1) {
            let [player, x] = [whole(scene.player.place[X]), whole(self.place[X])];
            if if self.speed[X] < 0 { player <= x } else { player >= x } {
                return self.walk(scene);
            }
            self.done |= 1 << 1;
            self.set_steps(6, 6);
        }
        let less = if self.speed[X] < 0 { 0x3000 } else { -0x3000 };
        self.speed[X] = self.speed[X].wrapping_add(less);
        if whole(self.speed[X].wrapping_abs()) as i8 >= 1 {
            self.walk(scene);
        } else {
            self.go(Doing::Wait);
        }
    }

    /// Going near the player, with the weapon that each kind has.
    pub(super) fn come_armed(&mut self, rules: &Rules, scene: &mut Scene) {
        let knife = self.kind == kind::KNIFER;
        if self.first(0) {
            // The one with a bat gets ready before looking for somebody.
            if !knife {
                (self.animated, self.pace) = (true, 0x280);
            }
            if !self.choose_target(scene) {
                return;
            }
            if knife {
                (self.animated, self.pace) = (true, 0x240);
            }
            self.begin_to_player(rules, self.walking(), scene.player);
            self.left_steps = 1;
        }
        let weapon = match (knife, self.behavior) {
            (true, _) => thing::kind::KNIFE,
            (false, 0) => thing::kind::BAT,
            (false, _) => thing::kind::PIPE,
        };
        if !self.armed && !self.take_weapon(weapon, scene)
            || self.is_touched(rules, scene).is_none()
        {
            return;
        }
        self.go_beside(scene.player);
        if self.head_for_goal(rules, scene.around) {
            self.go(Doing::Wait);
        } else {
            self.walk(scene);
        }
    }

    fn walking(&self) -> u8 {
        match (self.kind, self.behavior) {
            (kind::KNIFER, _) => WALKING_WITH_KNIFE,
            (_, 0) => WALKING,
            _ => WALKING + WITH_PIPE,
        }
    }

    /// Standing for a moment before using it.
    pub(super) fn wait_armed(&mut self, rules: &Rules, scene: &mut Scene) {
        const NEAR: i16 = 0x60;
        let knife = self.kind == kind::KNIFER;
        if self.first(0) {
            if knife {
                self.look_at(scene.player);
            } else {
                self.begin_to_player(rules, self.walking(), scene.player);
                self.frame = 1;
            }
            (self.timer, self.animated) = (if knife { 24 } else { 16 }, false);
        }
        if self.is_touched(rules, scene).is_none() || !self.is_on_floor(scene) {
            return;
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer != 0 {
            return;
        }
        if knife && self.behavior == 1 {
            return self.go(Doing::Decide);
        }
        let across = whole(scene.player.place[DEPTH]) - whole(self.place[DEPTH]);
        if knife {
            if !(-16..=16).contains(&across) {
                self.distance[1] = -self.distance[1];
                return self.go(Doing::Wander);
            }
            let far = whole(self.place[X]).wrapping_sub(whole(scene.player.place[X]));
            if !self.is_far() {
                self.go(if far.wrapping_abs() < NEAR {
                    Doing::Approach
                } else {
                    Doing::ThrowWeapon
                });
            }
            return;
        }
        if !(-31..=32).contains(&across) {
            self.distance[1] = -self.distance[1];
            // Half of the places along the street.
            if whole(self.place[X]) & 0x100 != 0 {
                return self.go(Doing::Wander);
            }
        }
        self.go(Doing::Charge);
    }

    /// Going to the player, and stabbing for as long as it reaches them.
    pub(super) fn stab(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            (self.animated, self.pace) = (true, 0x300);
        }
        match self.is_touched(rules, scene) {
            None => return,
            Some(true) => scene.orders.ask(noise::STABBED),
            Some(false) => {}
        }
        let reach =
            |this: &Self, player: &_| this.reaches(rules, STAB + u8::from(this.left()), player);
        if !self.has_done(1) {
            if !reach(self, scene.player) {
                self.goal[1] = whole(scene.player.place[DEPTH]);
                self.stop_beside(scene.player, 32);
                if self.head_for_goal(rules, scene.around) {
                    self.go(Doing::Wander);
                } else {
                    self.walk(scene);
                }
                return;
            }
            self.done |= 1 << 1;
            self.begin_to_player(rules, STABBING, scene.player);
            self.set_steps(4, 4);
        }
        if self.frame == 2 {
            if reach(self, scene.player) {
                self.frame = 0;
            } else {
                self.go(Doing::Decide);
            }
        }
    }

    pub(super) fn throw_knife(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.animated = true;
            self.begin_to_player(rules, THROWING_KNIFE, scene.player);
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        if !self.has_done(1) {
            if self.frame != 1 {
                return;
            }
            self.done |= 1 << 1;
            self.tell_weapon(scene, thing::order::THROWN);
            self.armed = false;
            scene.orders.ask(noise::THROW);
        }
        if self.frame == 2 {
            self.go(Doing::Decide);
        }
    }

    /// Going to the player with the bat up.
    pub(super) fn rush(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.animated = true;
            self.set_steps(3, 3);
            (self.timer, self.pace) = (48, 0x380);
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer & 0x80 != 0 {
            return self.go(Doing::Decide);
        }
        self.look_at(scene.player);
        self.goal[1] = whole(scene.player.place[DEPTH]);
        self.stop_beside(scene.player, 64);
        if !self.head_for_goal(rules, scene.around) {
            self.walk(scene);
        } else if !self.is_far() {
            self.go(Doing::Hit);
        }
    }

    pub(super) fn swing(&mut self, rules: &Rules, scene: &mut Scene) {
        const END: u8 = 5;
        if self.first(0) {
            let pipe = if self.behavior == 0 { 0 } else { WITH_PIPE };
            self.begin_to_player(rules, HITTING + pipe, scene.player);
            self.animated = true;
            self.set_steps(3, 3);
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        if self.frame == 1 && self.first(1) {
            scene.orders.ask(noise::SWING_LONG);
        }
        if self.frame == END {
            self.go(Doing::Decide);
        }
    }

    pub(super) fn die_armed(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        if !self.has_done(0) {
            self.tell_weapon(scene, thing::order::DROPPED);
        }
        self.die(rules, scene)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        enemy::{
            tests::enemy,
            thing::{
                kind::{BAT, KNIFE, PIPE},
                tests::{NOTHING, Street},
            },
        },
        player::{Contact, ENERGY},
    };

    /// The player is at 200, and this one at another place along the street.
    fn street(kind: u8, behavior: u8, doing: Doing, x: i32) -> Street {
        let mut street = Street::new();
        street.world.others[0] = Some(Enemy { kind, behavior, doing, ..enemy(x) });
        street.step(NOTHING);
        street
    }

    fn first(street: &Street) -> Enemy {
        street.world.others[0].unwrap()
    }

    /// The place of its weapon.
    fn hand(street: &Street) -> usize {
        first(street).weapon.unwrap().into()
    }

    #[test]
    fn each_one_comes_with_its_weapon() {
        for (kind, behavior, doing, weapon) in [
            (kind::KNIFER, 0, Doing::ComeArmed, KNIFE),
            (kind::KNIFER, 0, Doing::RunPast, KNIFE),
            (kind::BATTER, 0, Doing::Decide, BAT),
            (kind::BATTER, 1, Doing::Decide, PIPE),
        ] {
            let mut street = street(kind, behavior, doing, 300);
            street.step(NOTHING);
            assert!(first(&street).armed);
            assert_eq!(street.world.others[hand(&street)].unwrap().kind, weapon);
            assert_eq!(street.count(weapon), 1);
            assert_eq!(street.doing(hand(&street)), Some(Doing::Carried));
        }
    }

    #[test]
    fn without_a_place_for_the_weapon_it_is_another_enemy() {
        let mut full = Street::new();
        for index in thing::HANDS {
            full.put(index, thing::kind::APPLE, 250);
        }
        let come = Enemy { kind: kind::KNIFER, behavior: 1, doing: Doing::ComeArmed, ..enemy(300) };
        full.world.others[0] = Some(come);
        full.step(NOTHING);
        assert_eq!((first(&full).kind, first(&full).behavior), (kind::COMMON, 0));
    }

    #[test]
    fn the_knife_is_thrown_at_the_player() {
        let mut street = street(kind::KNIFER, 0, Doing::ComeArmed, 330);
        let knife = hand(&street);
        street.world.others[0].as_mut().unwrap().go(Doing::ThrowWeapon);
        assert!(street.until(|world| world.others[knife].unwrap().doing == Doing::Fly));
        assert!(!first(&street).armed);
        assert!(street.until(|world| world.player.contact == Contact::Hit));
        assert!(street.until(|world| world.player.energy < ENERGY));
    }

    #[test]
    fn the_bat_reaches_the_player() {
        let mut street = street(kind::BATTER, 0, Doing::Decide, 230);
        street.world.others[0].as_mut().unwrap().go(Doing::Charge);
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Hit));
        assert!(street.until(|world| world.others[0].unwrap().doing != Doing::Hit));
    }

    #[test]
    fn whoever_falls_loses_the_weapon() {
        let falls = |kind, behavior, energy| {
            let mut street = street(kind, behavior, Doing::ComeArmed, 300);
            street.step(NOTHING);
            let enemy = street.world.others[0].as_mut().unwrap();
            enemy.energy = energy;
            enemy.go(Doing::Down);
            street.step(NOTHING);
            let Enemy { kind, armed, weapon, .. } = first(&street);
            assert_eq!(armed, weapon.is_some());
            (kind, armed)
        };
        assert_eq!(falls(kind::KNIFER, 0, 5), (kind::COMMON, false));
        // This one keeps the knife while it has energy.
        assert_eq!(falls(kind::KNIFER, 1, 5), (kind::KNIFER, true));
        assert_eq!(falls(kind::KNIFER, 1, -1), (kind::KNIFER, false));
    }

    #[test]
    fn whoever_dies_gives_points_and_leaves_the_weapon() {
        let mut street = street(kind::KNIFER, 0, Doing::ComeArmed, 300);
        street.step(NOTHING);
        let knife = hand(&street);
        let enemy = street.world.others[0].as_mut().unwrap();
        enemy.points = 3;
        enemy.go(Doing::Die);
        street.step(NOTHING);
        assert_eq!(street.doing(knife), Some(Doing::Drop));
        assert!((0..20).any(|_| street.until(|world| world.others[0].is_none())));
        assert_eq!(street.world.player.score, 300);
    }
}
