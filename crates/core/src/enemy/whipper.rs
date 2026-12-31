//! The enemy of kind `$26`: it comes near, and hits from far with a whip. When it is hit, it may stay on the floor and beg.

use super::{
    DEPTH, Doing, Enemy, FALLING, HEIGHT, HITTING, Rules, STAND, Scene, Who, X, set_whole, shutter,
    whole,
};
use crate::{ground::Floor, orders::noise, player::State};

/// The box from which it tries to hit.
const TRIES: u8 = 0x22;
/// Bits of its behavior: whether it goes away after hitting, and whether it begs.
const LEAVES: u8 = 1 << 1;
const BEGS: u8 = 1 << 4;
/// In its shop: whether the shutter is open, and whether it has come out.
const OPEN: u8 = 2;
const OUT: u8 = 3;
/// It hits three times, one after the other.
const THREE_TIMES: u8 = 2;

impl Enemy {
    /// Whether it is still coming into the street. The fire of the police does nothing to those.
    pub(crate) fn is_coming(&self) -> bool {
        self.has_done(0)
            && (self.doing == Doing::Enter || self.doing == Doing::BreakIn && !self.has_done(OUT))
    }

    /// When it is hit.
    pub(super) fn suffer(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.behavior & BEGS == 0 {
            self.doing = Doing::Reel;
        } else {
            self.doing = Doing::Beg;
            self.beg(rules, scene);
        }
    }

    pub(super) fn beg(&mut self, rules: &Rules, scene: &mut Scene) {
        const FAR: u16 = 0x50;
        if self.first(0) {
            let damage = self.toucher_damage(scene);
            self.energy = self.energy.wrapping_sub(i16::from(damage));
            if self.energy < 0 {
                return self.go(Doing::Down);
            }
            scene.orders.ask(noise::WHIPPER);
            self.begin_to_player(rules, FALLING, scene.player);
            (self.frame, self.animated, self.timer) = (3, false, 0x80);
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer != 0 {
            if !self.is_on_floor(scene) {
                return;
            }
            let x = match self.toucher {
                Some(Who::Other(slot)) => scene.others[usize::from(slot)].map(|it| it.place[X]),
                Some(Who::Player(seat)) => Some(scene.see_fighter(seat).place[X]),
                None => None,
            };
            if x.map_or(0, whole).wrapping_sub(whole(self.place[X])).unsigned_abs() < FAR {
                return;
            }
        }
        self.go(Doing::Whip);
        self.done |= 1 << THREE_TIMES;
    }

    /// Stays behind the shutter of a shop. The shutter, which is another object, says when it opens.
    pub(super) fn break_in(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.begin_to_player(rules, STAND, scene.player);
            self.animation = STAND | 2;
            set_whole(&mut self.place[DEPTH], 0);
            shutter::close(self, scene);
            self.no_shadow = true;
            let [x, height] = [X, HEIGHT].map(|i| whole(self.place[i]));
            set_whole(&mut self.place[X], x + 32);
            set_whole(&mut self.place[HEIGHT], height - 18);
        }
        if !self.has_done(OPEN) {
            return;
        }
        if self.first(OUT) {
            set_whole(&mut self.speed[HEIGHT], 1);
            self.animated = true;
            set_whole(&mut self.place[DEPTH], 3);
        }
        self.place[HEIGHT] += self.speed[HEIGHT];
        let (floor, level) = self.floor(scene.around, [0; 3]);
        if floor != Floor::Air {
            set_whole(&mut self.place[HEIGHT], level as i16);
            (self.behavior, self.no_shadow) = (0, false);
            self.go(Doing::Decide);
        }
    }

    pub(super) fn come_to_whip(&mut self, rules: &Rules, scene: &mut Scene) {
        /// In the third count, besides the steps, whether they looked to different sides.
        const DIFFERENT: u8 = 1 << 1;
        if self.first(0) {
            if !self.choose_target(scene) {
                return;
            }
            self.animated = true;
            self.begin_to_player(rules, STAND, scene.player);
            (self.left_steps, self.pace) = (1, 0x180);
            (self.timer, self.second_timer, self.third_timer) = (2, 0x50, 0x50);
        }
        self.third_timer = self.third_timer.wrapping_sub(1);
        if self.third_timer == 0 {
            return self.go(Doing::Wander);
        }
        if self.is_touched(rules, scene).is_none() {
            return;
        }
        if !(0x70..0x1D0).contains(&self.screen[0]) {
            return self.go(Doing::Wander);
        }
        if self.animation != scene.player.animation & 2 {
            self.third_timer |= DIFFERENT;
        } else if self.third_timer & DIFFERENT != 0 {
            self.third_timer &= !DIFFERENT;
            self.timer = self.timer.wrapping_sub(1);
            if self.timer == 0 {
                return self.go(Doing::Whip);
            }
        }
        self.go_beside(scene.player);
        self.look_at(scene.player);
        if !self.head_for_goal(rules, scene.around) {
            self.animated = true;
            return self.walk(scene);
        }
        (self.left_steps, self.animated) = (1, false);
        self.second_timer = self.second_timer.wrapping_sub(1);
        if self.second_timer == 0 {
            self.go(Doing::Whip);
        }
    }

    pub(super) fn whip(&mut self, rules: &Rules, scene: &mut Scene) {
        const LAST: u8 = 4;
        const HITS: u8 = 1;
        if self.first(0) {
            if self.is_far() {
                return;
            }
            self.animated = true;
            self.begin_to_player(rules, STAND, scene.player);
            if self.has_done(THREE_TIMES) {
                self.set_steps(3, 3);
                (self.timer, self.second_timer) = (3, 0x50);
            }
        }
        match self.is_touched(rules, scene) {
            None => return,
            Some(true) => scene.fighter(self.toucher).message = 1,
            Some(false) => {}
        }
        self.second_timer = self.second_timer.wrapping_sub(1);
        if self.second_timer != 0 {
            let lost = matches!(
                scene.player.state,
                State::Lie | State::Die | State::Dead | State::Stunned | State::Knocked
            );
            // The program looks at the number, and leaves out the last one when it is to the left.
            if lost && !(scene.player.state == State::Knocked && scene.player.left) {
                return;
            }
            if !self.has_done(HITS) {
                if self.reaches(rules, TRIES + u8::from(self.left()), scene.player) {
                    self.done |= 1 << HITS;
                    self.begin_to_player(rules, HITTING, scene.player);
                } else {
                    self.goal[1] = whole(scene.player.place[DEPTH]);
                    self.stop_beside(scene.player, 0x38);
                    if !self.head_for_goal(rules, scene.around) {
                        return self.walk(scene);
                    }
                    return self.end_whip();
                }
            }
            if self.frame != LAST {
                return;
            }
            if self.has_done(THREE_TIMES) {
                self.begin_to_player(rules, STAND, scene.player);
                self.done &= !(1 << HITS);
                self.timer = self.timer.wrapping_sub(1);
                if self.timer != 0 {
                    return;
                }
            }
        }
        self.end_whip();
    }

    fn end_whip(&mut self) {
        self.go(if self.behavior & LEAVES != 0 { Doing::Wander } else { Doing::Decide });
    }
}
