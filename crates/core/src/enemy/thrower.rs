//! The enemy of kind `$24`: it goes around the player, slides along the floor, and throws them.

use super::{
    DEPTH, Doing, Enemy, HEIGHT, LIFT, Rules, STAND, Scene, X, negate_whole, set_whole, struck,
    whole,
};
use crate::{
    orders::noise,
    player::{Contact, ONE, State},
};

/// The animations that only this kind has.
const THROWING: u8 = 0x14;
const SLIDING: u8 = 0x18;

impl Enemy {
    /// As [`Enemy::is_touched`], but it throws the player instead of hitting. Says whether it stops what it was doing.
    pub(super) fn throws_or_stops(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const SAME_HEIGHT: u16 = 8;
        if scene.player.state == State::Knocked {
            self.go(Doing::Gloat);
            return true;
        }
        let messages = [0, 1].map(|seat| scene.see_fighter(seat).message);
        match self.is_touched(rules, scene) {
            None => return true,
            Some(false) => return false,
            Some(true) => {}
        }
        let toucher = self.toucher;
        let message = messages[usize::from(toucher == Some(crate::enemy::Who::Player(1)))];
        let player = scene.fighter(toucher);
        let far = whole(player.place[HEIGHT]).abs_diff(whole(self.place[HEIGHT]));
        if player.held.is_none() && far < SAME_HEIGHT {
            player.message = 2;
            self.go(Doing::Throw);
            return true;
        }
        // As if nothing had happened.
        (player.message, player.other, player.contact) = (message, player.held, Contact::None);
        false
    }

    /// What it does when it decides: going near the player.
    pub(super) fn go_around(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.animated = true;
            if !self.choose_target(scene) {
                return;
            }
            self.begin_to_player(rules, STAND, scene.player);
            (self.left_steps, self.pace, self.timer) = (1, 0x200, 96);
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            return self.go(Doing::Pause);
        }
        if self.throws_or_stops(rules, scene) {
            return;
        }
        self.look_at(scene.player);
        self.go_beside(scene.player);
        if self.head_for_goal(rules, scene.around) {
            self.go(Doing::Detour);
        } else {
            self.walk(scene);
        }
    }

    pub(super) fn detour(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.go_beside(scene.player);
            for (i, speed) in [(X, 0x2_8000), (DEPTH, 2 * ONE)] {
                let ahead = self.goal[i] > whole(self.place[i]);
                self.speed[i] = if ahead { speed } else { -speed };
            }
        }
        if self.throws_or_stops(rules, scene) {
            return;
        }
        if !self.has_done(1) {
            if !self.walk_along(scene) {
                let [x, goal] = [whole(self.place[X]), self.goal[0]];
                if if self.speed[X] < 0 { x >= goal } else { x < goal } {
                    return;
                }
            }
            self.done |= 1 << 1;
        }
        if self.walk_across(scene) {
            negate_whole(&mut self.speed[DEPTH]);
        }
        let [depth, goal] = [whole(self.place[DEPTH]), self.goal[1]].map(|value| value as u16);
        if if self.speed[DEPTH] < 0 { depth < goal } else { depth >= goal } {
            self.go(Doing::Pause);
        }
    }

    pub(super) fn pause(&mut self, rules: &Rules, scene: &mut Scene) {
        const FAR: u32 = 128 << 16;
        if self.first(0) {
            if self.is_far() {
                return;
            }
            (self.animated, self.timer) = (false, 24);
        }
        if self.throws_or_stops(rules, scene) || !self.is_on_floor(scene) {
            return;
        }
        if matches!(
            scene.player.state,
            State::Lie
                | State::Die
                | State::Dead
                | State::Stunned
                | State::Knocked
                | State::ArmedBackAttack
        ) {
            return self.go(Doing::Wander);
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer != 0 {
            return;
        }
        let far =
            [X, DEPTH].map(|i| scene.player.place[i].wrapping_sub(self.place[i]).unsigned_abs());
        let (short, long) = (far[0].min(far[1]), far[0].max(far[1]));
        if short * 3 / 8 + long >= FAR {
            return self.go(Doing::Decide);
        }
        let [player, depth] =
            [scene.player.place[DEPTH], self.place[DEPTH]].map(|at| whole(at) as u16);
        let level = player.wrapping_sub(8) < depth && player.wrapping_add(8) >= depth;
        self.go(if self.behavior != 0 && level { Doing::Slide } else { Doing::Reach });
    }

    pub(super) fn reach(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.animated = true;
            self.set_steps(3, 3);
            (self.timer, self.pace) = (48, 0x380);
        }
        if self.throws_or_stops(rules, scene) {
            return;
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer & 0x80 != 0
            || matches!(
                scene.player.state,
                State::Knocked | State::ArmedBackAttack | State::Caught | State::Thrown
            )
        {
            return self.go(Doing::Decide);
        }
        self.look_at(scene.player);
        self.goal[1] = whole(scene.player.place[DEPTH]);
        self.stop_beside(scene.player, 0);
        if self.head_for_goal(rules, scene.around) {
            self.go(Doing::Decide);
        } else {
            self.walk(scene);
        }
    }

    pub(super) fn throw(&mut self, rules: &Rules, scene: &mut Scene) {
        const FAR: i16 = 48;
        const LAST: u8 = 3;
        scene.turn_to_who(self.toucher);
        let player = &mut *scene.player;
        if self.first(0) {
            self.struck &= !struck::ALONE;
            self.animated = true;
            // To the side with more room.
            let [x, depth, _] = self.place.map(whole);
            let left = scene.around.ground.round != LIFT && scene.around.camera[0] + 160 <= x;
            self.begin(rules, THROWING, left);
            player.message = 2;
            player.face(left);
            set_whole(&mut player.place[X], if left { x + FAR } else { x - FAR });
            set_whole(&mut player.place[DEPTH], depth - 1);
        }
        if self.struck & struck::ALONE != 0 {
            self.struck &= !struck::ALONE;
            return self.go(Doing::Decide);
        }
        if self.left_steps == 1 {
            if self.first(2) {
                player.message = 6;
            }
            // Only the enemy of the third round asks for this, later.
            player.let_go = true;
        }
        if self.frame == LAST {
            self.go(Doing::Decide);
        }
    }

    pub(super) fn slide(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            if self.is_far() {
                return;
            }
            self.animated = true;
            self.begin_to_player(rules, SLIDING, scene.player);
            self.timer = 26;
        }
        if !self.has_done(2) {
            match self.is_touched(rules, scene) {
                None => return,
                Some(true) => scene.fighter(self.toucher).message = 1,
                Some(false) => {}
            }
            if self.animated {
                if self.frame == 0 {
                    return;
                }
                self.animated = false;
                scene.orders.ask(noise::SLIDE);
                self.speed[X] = if self.left() { -7 * ONE } else { 7 * ONE };
                self.speed[DEPTH] = 0;
            }
            self.speed[X] += if self.speed[X] < 0 { 0x2800 } else { -0x2800 };
            self.timer = self.timer.wrapping_sub(1);
            if self.timer != 0 {
                return self.walk(scene);
            }
            self.done |= 1 << 2;
            (self.timer, self.frame) = (8, 3);
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            self.go(Doing::Decide);
        }
    }

    pub(super) fn gloat(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.begin_to_player(rules, STAND, scene.player);
            self.animated = false;
        }
        if scene.player.state != State::Knocked {
            self.go(Doing::Decide);
        } else if self.is_touched(rules, scene).is_some() {
            self.look_at(scene.player);
        }
    }
}
