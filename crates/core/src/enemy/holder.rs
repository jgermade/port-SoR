//! The enemy of kind `$21`: it goes to the back of the player, and holds them so that others hit.

use super::{Doing, Enemy, Rules, STAND, Scene, X, set_whole, whole};
use crate::player::{Fighter, State};

/// Where the player is while held, by player.
const FAR: [i16; 3] = [0x10, 0x14, 0x16];
/// The animation while it holds the player.
const HOLDING: u8 = 0x18;
/// The box with which it catches the player.
const HANDS: u8 = 0x1E;

/// Whether an enemy already has the player.
fn is_held(player: &Fighter) -> bool {
    matches!(player.state, State::CaughtBehind | State::Kick | State::ThrowBack)
}

impl Enemy {
    /// Whether the player looks to the other side.
    fn is_behind(&self, player: &Fighter) -> bool {
        let looks_left = player.animation & 2 != 0;
        looks_left == (whole(self.place[X]) > whole(player.place[X]))
    }

    /// What it does when it decides: going near the player.
    pub(super) fn go_behind(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            if !self.choose_target(scene) {
                return;
            }
            self.animated = true;
            self.begin_to_player(rules, STAND, scene.player);
            (self.pace, self.left_steps, self.timer) = (0x200, 1, 80);
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            return self.go(Doing::Lurk);
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        self.go_beside(scene.player);
        self.look_at(scene.player);
        if self.head_for_goal(rules, scene.around) {
            self.go(Doing::Lurk);
        } else {
            self.walk(scene);
        }
    }

    pub(super) fn lurk(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            (self.animated, self.timer) = (false, 40);
        }
        if self.is_touched(rules, scene).is_none() || !self.is_on_floor(scene) {
            return;
        }
        self.go_beside(scene.player);
        let near = self.head_for_goal(rules, scene.around);
        if near {
            self.timer = self.timer.wrapping_sub(1);
        }
        if !near || self.timer == 0 {
            self.go(if self.behavior == 1 { Doing::Approach } else { Doing::Wander });
        } else if self.is_behind(scene.player) {
            self.animated = true;
            self.go(Doing::Sneak);
        }
    }

    pub(super) fn sneak(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            if !self.choose_target(scene) {
                return;
            }
            (self.steps, self.pace) = (3, 0x480);
        }
        if !self.is_behind(scene.player) {
            return self.go(Doing::Decide);
        }
        self.boxes[0] = HANDS;
        match self.is_touched(rules, scene) {
            None => {}
            Some(true) => {
                let player = scene.fighter(self.toucher);
                let busy = player.held.is_some() || is_held(player);
                player.message = if busy { 1 } else { 3 };
                self.go(if busy { Doing::Lurk } else { Doing::Grip });
            }
            Some(false) => {
                self.goal[1] = whole(scene.player.place[1]);
                self.stop_beside(scene.player, 0);
                if self.head_for_goal(rules, scene.around) {
                    self.go(Doing::Decide);
                } else {
                    self.walk(scene);
                }
            }
        }
    }

    pub(super) fn grip(&mut self, rules: &Rules, scene: &mut Scene) {
        const THROWS: u8 = 8;
        if self.first(0) {
            self.animated = false;
            (self.speed[0], self.speed[1]) = (0, 0);
        }
        scene.turn_to_who(self.toucher);
        let player = &mut *scene.player;
        let left = player.animation & 2 != 0;
        let far = FAR[usize::from(player.number)];
        self.animation = HOLDING | u8::from(left) << 1;
        self.frame = 0;
        let [x, depth, height] = self.place.map(whole);
        for (place, to) in
            player.place.iter_mut().zip([if left { x - far } else { x + far }, depth - 1, height])
        {
            set_whole(place, to);
        }
        if !is_held(player) {
            return self.go(Doing::Decide);
        }
        if self.is_touched(rules, scene).is_none() {
            // Somebody else has touched it.
            scene.player.message = 5;
            return;
        }
        self.walk(scene);
        if scene.player.message == THROWS {
            self.go(Doing::Held);
            self.held(rules, scene);
        }
    }
}
