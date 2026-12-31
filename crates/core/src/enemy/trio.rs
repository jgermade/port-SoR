//! Three enemies of kind `$2A` that attack together. They look and fight as those of kind `$25`, and when one of the
//! three is missing the others become that.
//!
//! The first one brings the other two. They run at the player, then wait at one side until the three are in place, and
//! run again.

use super::{
    DEPTH, Doing, Enemy, FALLING, HEIGHT, Rules, STAND, Scene, X, kind,
    leaper::{LEAPING, THEN_FOLLOWS},
    set_whole, whole,
};
use crate::{DataError, player::Slot, rom::Rom};

/// What each one of the three does, in [`Enemy::behavior`]. The other two are 0 and 1.
const LEADER: u8 = 2;
/// The round where they are in front of the street, from 0 on.
const FIFTH: u16 = 4;
const ALL_READY: u8 = 7;
/// From the left side of the picture to its middle.
const MIDDLE: i16 = 0xA0;
/// How fast they cross the picture, by how far they are.
const LEAPS: u32 = 0xFA8E;

/// Bits of [`Enemy::done`]: it stops before running, and it jumps from its place.
const STOPS: u8 = 3;
const FROM_PLACE: u8 = 6;

/// What they know of each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Memory {
    /// The one that brought the others. It is also this one's.
    pub leader: Option<Slot>,
    /// The others, if it is the leader.
    pub mates: [Option<Slot>; 2],
    /// Bits: who is in place, if it is the leader.
    pub ready: u8,
    /// They wait at the left side, if it is the leader.
    pub to_left: bool,
}

pub(super) fn leaps(rom: &Rom) -> Result<[i8; 4], DataError> {
    let all: [u8; 4] = rom.array(LEAPS).ok_or(DataError { address: LEAPS })?;
    Ok(all.map(|leap| leap as i8))
}

pub(super) const DOINGS: &[(u8, Doing)] = &[
    (8, Doing::Charge),
    (9, Doing::Pause),
    (0xA, Doing::Punch),
    (0xB, Doing::Kick),
    (0xC, Doing::LeapBack),
    (0xD, Doing::Hop),
    (0xE, Doing::Follow),
    (0xF, Doing::Watch),
    (0x10, Doing::Detour),
];

impl Enemy {
    /// Does what only these do. Says whether that is all in this step.
    pub(super) fn act_as_trio(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        match self.doing {
            Doing::Arrive => self.bring_mates(rules, scene),
            Doing::Decide => self.take_place(rules, scene),
            Doing::Charge => self.run_together(rules, scene),
            Doing::Pause => self.wait_to_follow(rules, scene),
            Doing::Watch => self.wait_for_mates(rules, scene),
            Doing::Detour => self.leap_across(rules, scene),
            _ => return false,
        }
        true
    }

    fn bring_mates(&mut self, rules: &Rules, scene: &mut Scene) {
        /// Where the program goes on when there is no place: it does not look.
        const NEXT: usize = 32;
        self.arrive(rules, scene);
        if self.doing != Doing::Decide {
            return;
        }
        (self.trio.leader, self.behavior) = (Some(scene.index), LEADER);
        self.go(Doing::Charge);
        for (mate, x) in [(1, 0x20), (0, 0x40)] {
            let places = &mut (0..NEXT);
            let place = super::thing::free(scene.others, Some(scene.index), places).unwrap_or(NEXT);
            // Only the points, the energy and the look are the same, but not how much they hurt.
            self.distances += mate;
            let mut other = Self {
                stays: true,
                place: self.place.map(|at| i32::from(whole(at)) << 16),
                attributes: self.attributes,
                energy: self.energy,
                trio: Memory { leader: Some(scene.index), ..Memory::default() },
                distances: self.distances,
                color: self.color,
                points: self.points,
                distance: self.distance,
                behavior: mate,
                in_front: scene.around.ground.round == FIFTH,
                target: self.target,
                ..Self::new(kind::TRIO, Doing::Charge)
            };
            self.distances -= mate;
            set_whole(&mut other.place[X], whole(self.place[X]) + x);
            scene.others[place] = Some(other);
            scene.stage.alive += 1;
            self.trio.mates[usize::from(1 - mate)] = Some(place as Slot);
        }
    }

    /// What the leader knows. The one that acts is not among the others.
    fn leader_says(&mut self, scene: &mut Scene, tells: impl FnOnce(&mut Memory)) -> Memory {
        let mut nothing = Memory::default();
        let memory = match self.trio.leader {
            Some(slot) if slot == scene.index => &mut self.trio,
            Some(slot) => {
                scene.others[usize::from(slot)].as_mut().map_or(&mut nothing, |it| &mut it.trio)
            }
            None => &mut nothing,
        };
        tells(memory);
        *memory
    }

    /// Runs at the player. The three attack in their own way.
    fn run_together(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            if self.has_done(STOPS) {
                self.animated = false;
                self.begin_to_player(rules, FALLING, scene.player);
                (self.frame, self.timer) = (3, 10);
            } else {
                self.leader_says(scene, |leader| leader.ready = 0);
                self.animated = true;
                self.begin_to_player(rules, STAND, scene.player);
                self.speed[X] = if self.left() { -4 << 16 } else { 4 << 16 };
                self.set_steps(3, 1);
            }
        }
        if self.has_done(STOPS) {
            self.timer = self.timer.wrapping_sub(1);
            if self.timer == 0 {
                self.go(Doing::Charge);
            }
            return;
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        self.walk(scene);
        set_whole(&mut self.place[DEPTH], whole(scene.player.place[DEPTH]));
        let far = self.distance_along(scene.player);
        match self.behavior {
            0 if far < 0x50 => self.go(Doing::Pause),
            1 if far < 0x54 => {
                self.go(Doing::Kick);
                self.done |= 1 << THEN_FOLLOWS;
            }
            2 if far < 0x50 => self.go(Doing::LeapBack),
            _ => {}
        }
    }

    fn wait_to_follow(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.stand_ready(rules, scene);
            self.timer = 16;
        }
        if self.is_touched(rules, scene).is_none() || !self.is_on_floor(scene) {
            return;
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            self.go(Doing::Follow);
        }
    }

    fn stand_ready(&mut self, rules: &Rules, scene: &Scene) {
        self.animated = false;
        self.begin_to_player(rules, STAND, scene.player);
        self.frame = 1;
    }

    /// Goes to its place, with the others.
    fn take_place(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            if !self.choose_target(scene) {
                return;
            }
            self.animated = true;
            self.begin_to_player(rules, STAND, scene.player);
            self.frame = 1;
            self.set_steps(3, 1);
            self.pace = 0x400;
            if self.is_at_other_side(scene) {
                return;
            }
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        if self.leader_says(scene, |_| {}).ready == ALL_READY {
            return self.run_again();
        }
        self.choose_place(scene);
        self.look_at(scene.player);
        let bit = 1 << self.behavior;
        if !self.head_for_goal(rules, scene.around) {
            self.animated = true;
            self.leader_says(scene, |leader| leader.ready &= !bit);
            return self.walk(scene);
        }
        set_whole(&mut self.place[X], self.goal[0]);
        (self.animated, self.left_steps) = (false, 1);
        self.leader_says(scene, |leader| leader.ready |= bit);
        self.go(Doing::Watch);
    }

    fn run_again(&mut self) {
        (self.doing, self.done) = (Doing::Charge, 1 << STOPS);
    }

    /// The place of each one, at the side of the picture where the leader is.
    fn choose_place(&mut self, scene: &mut Scene) {
        const FROM_MIDDLE: [i16; 3] = [0xA0, 0x80, 0x60];
        let middle = scene.around.camera[0] + MIDDLE;
        self.goal[1] = whole(scene.player.place[DEPTH]);
        if self.behavior == LEADER {
            self.trio.to_left = middle >= whole(self.place[X]);
        }
        let to_left = if self.behavior == LEADER {
            self.trio.to_left
        } else {
            self.leader_says(scene, |_| {}).to_left
        };
        let far = FROM_MIDDLE[usize::from(self.behavior).min(2)];
        self.goal[0] = middle + if to_left { -far } else { far };
    }

    /// Looks at whether it is at the side that it remembers, and jumps if it is not. Only the leader remembers it, and
    /// for the others it is always the right one.
    fn is_at_other_side(&mut self, scene: &Scene) -> bool {
        let to_left = scene.around.camera[0] + MIDDLE >= whole(self.place[X]);
        let other = to_left != self.trio.to_left;
        if other {
            self.go(Doing::Detour);
        }
        other
    }

    /// In its place, until the three are ready.
    fn wait_for_mates(&mut self, rules: &Rules, scene: &mut Scene) {
        const NEAR: u16 = 0x30;
        if self.first(0) {
            (self.animated, self.frame) = (false, 1);
        }
        if self.leader_says(scene, |_| {}).ready == ALL_READY {
            return self.run_again();
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        let is_there = |slot: Option<Slot>| {
            slot.is_some_and(|slot| {
                slot == scene.index
                    || scene.others[usize::from(slot)].is_some_and(|it| it.kind == kind::TRIO)
            })
        };
        let all = if self.behavior == LEADER {
            self.trio.mates.into_iter().all(is_there)
        } else {
            is_there(self.trio.leader)
        };
        if !all {
            let attributes = self.attributes;
            self.have_values_of_kind(rules, scene);
            (self.kind, self.behavior, self.attributes) = (kind::LEAPER, 0, attributes);
            return self.go(Doing::Decide);
        }
        self.choose_place(scene);
        if !self.head_for_goal(rules, scene.around) {
            return self.go(Doing::Decide);
        }
        if !self.is_at_other_side(scene) && self.distance_along(scene.player) < NEAR {
            self.go(Doing::Detour);
            self.done = 1 << FROM_PLACE;
        }
    }

    /// Jumps to the other side.
    fn leap_across(&mut self, rules: &Rules, scene: &mut Scene) {
        const LAST: u8 = 5;
        const NEAR: u16 = 0x30;
        if self.first(0) {
            self.animated = true;
            self.begin_to_player(rules, LEAPING, scene.player);
            self.speed[HEIGHT] = -16 << 16;
            let far = scene.around.camera[0] + MIDDLE - whole(self.place[X]);
            let leap = i16::from(rules.leaps[usize::from(far.unsigned_abs() as u8 >> 6)]);
            let to_left = if self.has_done(FROM_PLACE) {
                self.done &= !(1 << FROM_PLACE);
                self.left()
            } else {
                self.leader_says(scene, |_| {}).to_left
            };
            set_whole(&mut self.speed[X], if to_left { -leap } else { leap });
        }
        if self.animated && self.frame == LAST {
            self.animated = false;
        }
        self.fly_ahead(scene.around);
        if self.fall(scene) {
            let near = self.distance_along(scene.player) < NEAR;
            self.go(if near { Doing::Follow } else { Doing::Decide });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::thing::tests::Street, *};
    use crate::player::{ONE, Pad};

    const NOTHING: Pad = Pad { held: 0, pressed: 0 };

    /// The player is at 200, and the three have just come.
    fn street() -> Street {
        let mut street = Street::new();
        for actions in street.rules.actions.iter_mut().flatten().flatten() {
            actions.1.iter_mut().flatten().for_each(|boxes| boxes[0] = 0);
        }
        let place = [300 * ONE, 60 * ONE, 160 * ONE];
        street.world.others[0] = Some(Enemy { place, ..Enemy::new(kind::TRIO, Doing::Arrive) });
        assert!(street.until(|world| world.others[2].is_some()));
        street
    }

    fn all(street: &Street) -> [Enemy; 3] {
        [0, 1, 2].map(|i| street.world.others[i].unwrap())
    }

    #[test]
    fn the_first_one_brings_the_others() {
        let street = street();
        let three = all(&street);
        assert_eq!(three.map(|enemy| enemy.behavior), [LEADER, 1, 0]);
        assert_eq!(three.map(|enemy| enemy.trio.leader), [Some(0); 3]);
        assert_eq!((three[0].trio.mates, street.world.stage.alive), ([Some(1), Some(2)], 2));
        assert!(three.iter().all(|enemy| enemy.energy == three[0].energy));
    }

    #[test]
    fn they_run_again_when_the_three_are_in_place() {
        let mut street = street();
        for i in 0..3 {
            let enemy = street.world.others[i].as_mut().unwrap();
            (enemy.doing, enemy.done) = (Doing::Decide, 0);
        }
        assert!(street.until(|world| world.others[0].unwrap().trio.ready == ALL_READY));
        assert!(street.until(|world| {
            [0, 1, 2].iter().all(|i| world.others[*i].unwrap().doing == Doing::Charge)
        }));
    }

    #[test]
    fn without_one_of_them_the_others_are_common_leapers() {
        let mut street = street();
        street.world.others[1] = None;
        for i in [0, 2] {
            let enemy = street.world.others[i].as_mut().unwrap();
            (enemy.doing, enemy.done) = (Doing::Watch, 0);
        }
        assert!(street.until(|world| world.others[0].unwrap().kind == kind::LEAPER));
        assert_eq!(street.world.others[0].unwrap().behavior, 0);
        // The last one looks only at the leader.
        assert!(street.until(|world| world.others[2].unwrap().kind == kind::LEAPER));
    }

    #[test]
    fn a_jump_takes_them_to_the_other_side() {
        let mut street = street();
        let enemy = street.world.others[0].as_mut().unwrap();
        (enemy.doing, enemy.done, enemy.trio.to_left) = (Doing::Detour, 0, true);
        let from = enemy.place[X];
        street.step(NOTHING);
        assert!(street.until(|world| world.others[0].unwrap().doing != Doing::Detour));
        let enemy = street.world.others[0].unwrap();
        assert!(enemy.place[X] < from && whole(enemy.place[HEIGHT]) == 160);
    }
}
