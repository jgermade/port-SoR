//! The enemy of kind `$25`: it comes near, follows the player up and down, and kicks them from far with a jump.

use super::{
    DEPTH, Doing, Enemy, FALLING, HEIGHT, Rules, STAND, Scene, THROWN, X, kind, negate_whole,
    random, set_whole, whole,
};
use crate::{
    ground::Floor,
    orders::noise,
    player::{Contact, ONE},
};

/// The animations that only this kind has.
const PUNCHING: u8 = 0x14;
const KICKING: u8 = 0x18;
pub(super) const LEAPING: u8 = 0x1C;
const TURNING: u8 = 0x20;
/// The box from which it tries to hit.
const TRIES: u8 = 6;

/// The bit of [`Enemy::done`] for a kick after which it follows the player.
pub(super) const THEN_FOLLOWS: u8 = 7;

/// Bits of its behavior: whether it gets up in the air, and how it comes in.
const FLIPS: u8 = 1 << 4;
const COMES_LATE: u8 = 1 << 5;
const COMES_FROM_BELOW: u8 = 1 << 6;

impl Enemy {
    /// Comes into the street from above, or out of a hole.
    pub(super) fn enter(&mut self, rules: &Rules, scene: &mut Scene) {
        const JUMPED: u8 = 1;
        const SEEN: u8 = 3;
        const LAST: u8 = 5;
        let below = self.behavior & COMES_FROM_BELOW != 0;
        if self.first(0) {
            (self.visible, self.in_front) = (true, false);
            set_whole(&mut self.place[DEPTH], 0);
            set_whole(&mut self.speed[HEIGHT], -19);
            self.begin_to_player(rules, LEAPING, scene.player);
            let height = whole(self.place[HEIGHT]);
            set_whole(&mut self.place[HEIGHT], height + 0x34);
            if below {
                set_whole(&mut self.place[HEIGHT], -16);
                set_whole(&mut self.speed[HEIGHT], 0);
                let x = (random(scene.random) & 0x7F) as i16 + 0x350;
                set_whole(&mut self.place[X], x);
                set_whole(&mut self.place[DEPTH], 4);
            }
        }
        if !below && !self.has_done(SEEN) {
            let far = if self.behavior & COMES_LATE != 0 { 0x80 } else { 0x100 };
            if ((scene.around.camera[0] + far) as u16) < whole(self.place[X]) as u16 {
                return;
            }
            self.done |= 1 << SEEN;
            self.frame = LAST;
            self.look_at(scene.player);
        }
        let begins = !below && whole(self.speed[HEIGHT]) >= 0 && self.first(JUMPED);
        if begins {
            (self.animated, self.in_front) = (true, true);
        }
        if (below || begins) && self.animated {
            self.done |= 1 << 2;
            if self.frame == LAST {
                self.animated = false;
            }
        }
        self.speed[HEIGHT] += 0x1_2000;
        self.place[HEIGHT] += self.speed[HEIGHT];
        if self.speed[HEIGHT] < 0 {
            return;
        }
        let depth = whole(self.place[DEPTH]);
        set_whole(&mut self.place[DEPTH], depth + 2);
        let (floor, level) = self.floor(scene.around, [0; 3]);
        if floor != Floor::Air {
            set_whole(&mut self.place[HEIGHT], level as i16);
            (self.behavior, self.speed[HEIGHT]) = (0, 0);
            scene.orders.ask(noise::LAND);
            self.go(Doing::Follow);
        }
    }

    /// Before going down, it may choose to land on its feet.
    pub(super) fn begin_to_fall(&mut self, rules: &Rules, scene: &mut Scene) {
        self.doing = Doing::Fall;
        if self.energy < 0 || self.has_done(0) || self.behavior & FLIPS == 0 {
            return;
        }
        if scene.around.steps & 1 != 0 {
            self.down(rules, scene);
        } else {
            self.go(Doing::Flip);
        }
    }

    /// Turns in the air, and lands on its feet.
    pub(super) fn flip(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            scene.orders.ask(noise::HIT);
            set_whole(&mut self.speed[X], 5);
            set_whole(&mut self.speed[HEIGHT], -10);
            self.animated = true;
            self.begin_to_toucher(rules, THROWN & !2, scene);
            if !self.left() {
                negate_whole(&mut self.speed[X]);
            }
            self.set_steps(4, 4);
        }
        if !self.has_done(2) {
            if !self.has_done(1) && self.frame == 2 {
                self.done |= 1 << 1;
                self.begin_to_player(rules, TURNING, scene.player);
            }
            self.fly_ahead(scene.around);
            if !self.fall(scene) {
                return;
            }
            self.done |= 1 << 2;
            self.begin_to_player(rules, FALLING, scene.player);
            (self.frame, self.animated, self.timer) = (3, false, 6);
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            if scene.around.steps & 1 != 0 {
                self.go(Doing::Follow);
                self.done |= 1 << 1;
            } else {
                self.go(Doing::Kick);
            }
        }
    }

    pub(super) fn come_near(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.animated = true;
            if !self.choose_target(scene) {
                return;
            }
            self.begin_to_player(rules, STAND, scene.player);
            (self.left_steps, self.pace) = (1, 0x200);
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        self.look_at(scene.player);
        self.go_beside(scene.player);
        if self.head_for_goal(rules, scene.around) {
            self.go(Doing::Face);
        } else {
            self.walk(scene);
        }
    }

    /// Stays at its distance until the player changes how they walk some times, or for too long.
    pub(super) fn face(&mut self, rules: &Rules, scene: &mut Scene) {
        const WAIT: u8 = 8;
        const NEAR: u16 = 0x40;
        let speed = whole(scene.player.speed[X]);
        if self.first(0) {
            self.timer = WAIT;
            self.begin_to_player(rules, STAND, scene.player);
            (self.seen_speed, self.second_timer, self.third_timer) = (speed, 5, 0x30);
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        self.look_at(scene.player);
        if self.behavior != 0 && self.distance_along(scene.player) < NEAR {
            return self.go(Doing::LeapBack);
        }
        let speed = whole(scene.player.speed[X]);
        if speed != self.seen_speed {
            self.second_timer = self.second_timer.wrapping_sub(1);
            if self.second_timer == 0 {
                return self.go(Doing::Sidestep);
            }
        }
        self.seen_speed = speed;
        self.go_beside(scene.player);
        if self.head_for_goal(rules, scene.around) {
            self.third_timer = self.third_timer.wrapping_sub(1);
            if self.third_timer == 0 {
                return self.go(Doing::Sidestep);
            }
            (self.animated, self.timer) = (false, WAIT);
            (self.frame, self.left_steps) = (1, 1);
            return;
        }
        self.animated = true;
        self.walk_across(scene);
        if self.timer != 0 {
            self.timer -= 1;
        } else {
            self.animated = true;
            self.walk_along(scene);
        }
    }

    /// Goes to the depth of the player, and attacks from there.
    pub(super) fn sidestep(&mut self, rules: &Rules, scene: &mut Scene) {
        const NEAR: u16 = 0x60;
        let depths = |enemy: &Self, scene: &Scene| {
            [scene.player.place[DEPTH], enemy.place[DEPTH]].map(|depth| whole(depth) as u16)
        };
        if self.first(0) {
            if self.is_far() {
                return;
            }
            (self.animated, self.left_steps) = (true, 1);
            let [player, depth] = depths(self, scene);
            self.speed[DEPTH] = if player >= depth { 4 * ONE } else { -4 * ONE };
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        self.look_at(scene.player);
        let [player, depth] = depths(self, scene);
        if if self.speed[DEPTH] < 0 { player < depth } else { player >= depth } {
            self.walk_across(scene);
            return;
        }
        self.go(if random(scene.random) & 7 == 0 {
            Doing::Retreat
        } else if self.distance_along(scene.player) < NEAR {
            Doing::Follow
        } else {
            Doing::Kick
        });
    }

    pub(super) fn punch(&mut self, rules: &Rules, scene: &mut Scene) {
        const LAST: u8 = 3;
        if self.first(0) {
            if self.is_far() {
                return;
            }
            self.begin_to_player(rules, PUNCHING, scene.player);
            self.animated = true;
        }
        if self.is_touched(rules, scene).is_some() && self.frame == LAST {
            self.go(Doing::LeapBack);
            self.done |= 1 << 2;
        }
    }

    /// Hits after a short jump, unless the player is near.
    pub(super) fn hop(&mut self, rules: &Rules, scene: &mut Scene) {
        const NEAR: u16 = 0x30;
        const LAST: u8 = 3;
        if self.first(0) {
            if self.is_far() {
                return;
            }
            // It jumps even if there is nobody.
            self.choose_target(scene);
            self.animated = false;
            scene.orders.ask(noise::JUMP);
            self.begin_to_player(rules, PUNCHING, scene.player);
            self.speed[X] = if self.left() { -7 * ONE } else { 7 * ONE };
            self.speed[HEIGHT] = -3 * ONE;
            self.left_steps = 1;
            if self.distance_along(scene.player) <= NEAR {
                self.done |= 1 << 1;
                (self.animated, self.frame) = (true, 1);
            }
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        if !self.has_done(1) {
            self.fly_ahead(scene.around);
            if !self.fall(scene) {
                return;
            }
            scene.orders.ask(noise::LAND);
            self.done |= 1 << 1;
            self.animated = true;
        }
        if self.frame != LAST {
            return;
        }
        match random(scene.random) & 3 {
            0 => {
                self.go(Doing::LeapBack);
                self.done |= 1 << 2;
            }
            1 if self.kind == kind::LEAPER => {
                self.go(Doing::Retreat);
                self.done |= 1 << 1;
            }
            _ => self.go(Doing::Decide),
        }
    }

    /// A long jump with a kick, which knocks down. The player cannot hold it meanwhile.
    pub(super) fn kick(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.animated = true;
            scene.orders.ask(noise::JUMP);
            self.begin_to_player(rules, KICKING, scene.player);
            self.speed[HEIGHT] = -10 * ONE;
            self.speed[X] = if self.left() { -10 * ONE } else { 10 * ONE };
        }
        match self.is_touched(rules, scene) {
            Some(true) => scene.fighter(self.toucher).message = 1,
            Some(false) => {}
            None if self.doing == Doing::Held => {
                scene.fighter(self.toucher).contact = Contact::None;
                self.go(Doing::Kick);
                self.done = 1;
            }
            None => return self.go(Doing::Down),
        }
        if self.animated && self.frame == 1 {
            self.animated = false;
        }
        self.fly_ahead(scene.around);
        if self.fall(scene) {
            scene.orders.ask(noise::LAND);
            self.go(if self.has_done(THEN_FOLLOWS) { Doing::Follow } else { Doing::Decide });
        }
    }

    /// Jumps away, or a little ahead after hitting.
    pub(super) fn leap_back(&mut self, rules: &Rules, scene: &mut Scene) {
        const LAST: u8 = 5;
        if self.first(0) {
            self.animated = true;
            scene.orders.ask(noise::JUMP);
            self.begin_to_player(rules, LEAPING, scene.player);
            let after_hit = self.has_done(2);
            let (up, along) = if after_hit { (-14 * ONE, -3 * ONE) } else { (-16 * ONE, 5 * ONE) };
            self.speed[HEIGHT] = up;
            self.speed[X] = if self.left() { -along } else { along };
        }
        if self.animated && self.frame == LAST {
            self.animated = false;
        }
        self.fly_ahead(scene.around);
        if self.fall(scene) {
            self.speed[HEIGHT] = 0;
            scene.orders.ask(noise::LAND);
            self.go(Doing::Follow);
        }
    }

    pub(super) fn follow_player(&mut self, rules: &Rules, scene: &mut Scene) {
        const NEAR: [u16; 2] = [0x48, 8];
        if self.first(0) {
            self.animated = true;
            self.begin_to_player(rules, STAND, scene.player);
            self.set_steps(3, 1);
            (self.frame, self.timer) = (1, 0x80);
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            return self.go(Doing::Decide);
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        let pace = if self.behavior & COMES_LATE != 0 {
            0x300
        } else if self.has_done(1) {
            0x580
        } else {
            0x480
        };
        self.chase(rules, scene, 0x38, pace);
        self.walk(scene);
        if self.reaches(rules, TRIES + u8::from(self.left()), scene.player) {
            return self.go(Doing::Punch);
        }
        let near = [X, DEPTH].map(|i| {
            let far = whole(self.place[i]).wrapping_sub(whole(scene.player.place[i]));
            far.unsigned_abs() < NEAR[i]
        });
        if near == [true; 2] {
            self.go(Doing::Hop);
        }
    }

    /// Runs at the player, and turns back when it is near.
    pub(super) fn retreat(&mut self, rules: &Rules, scene: &mut Scene) {
        const NEAR: u16 = 0x40;
        let begins = self.first(0);
        if begins {
            self.animated = true;
            self.begin_to_player(rules, STAND, scene.player);
            self.set_steps(4, 1);
        }
        if !begins || !self.has_done(1) {
            if self.is_touched(rules, scene).is_none() {
                return;
            }
            if self.has_done(1) {
                if self.timer == 0 {
                    return self.go(Doing::Decide);
                }
                self.timer -= 1;
                return self.walk(scene);
            }
            self.chase(rules, scene, 0, 0x500);
            self.walk(scene);
            if self.distance_along(scene.player) >= NEAR {
                return;
            }
            self.done |= 1 << 1;
        }
        self.speed[X] = -self.speed[X];
        self.timer = 12;
        self.speed[DEPTH] = -2 * ONE;
    }

    /// Sets the speed to go straight to the player, some pixels before them.
    fn chase(&mut self, rules: &Rules, scene: &Scene, before: i16, pace: u16) {
        let before = if self.left() { before } else { -before };
        let goal = [whole(scene.player.place[X]) + before, whole(scene.player.place[DEPTH])];
        self.aim(rules, scene.around, goal, pace);
    }
}
