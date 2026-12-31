//! The enemies at the end of the fifth round. Two come, and they move as Blaze does: the program draws them with her
//! cells and gives them her boxes.
//!
//! Their states are at `$0158D8`. They have most of them from [`super::boss`]: here is only what they do alone, and how
//! they hit. One of them hits and jumps back; the other one jumps to the player to throw them. When there is only one
//! left, it changes from one way to the other.

use super::{DEPTH, Doing, Enemy, HEIGHT, Rules, STAND, Scene, Touch, X, noise, struck, whole};
use crate::player::{Contact, Fighter, ONE, set_whole};

/// The enemies.
pub const KIND: u8 = 0x58;
/// Their animations.
pub(super) const ANIMATIONS: u32 = 0x2_DD70;

/// Their cells and colors.
const LOOKS: u16 = 0x2000;

/// Places in the table of animations.
const WALK: u8 = 4;
const SOMERSAULT: u8 = 0x24;
const POISE: u8 = 0x28;
const DIVE: u8 = 0x2C;
const TAKE: u8 = 0x30;
const TAKE_BEHIND: u8 = 0x34;
const FLING: u8 = 0x38;
const SUPLEX: u8 = 0x3C;
const JUMP_BACK: u8 = 0x40;
const LEAP: u8 = 0x44;

/// The bit of [`super::boss::Memory::falling`] of those who want to throw the player.
const GRABS: u8 = 1 << 1;
const FALLS: i32 = 0xC000;

/// The parts of what they do alone.
mod plan {
    pub const WAIT: u8 = 0;
    pub const GO: u8 = 1;
    /// For the one who hits, back from the player. For the other one, to them.
    pub const JUMP: u8 = 2;
    /// Back, for the one who throws.
    pub const JUMP_BACK: u8 = 3;
}

/// What they tell the player whom they have.
mod tell {
    pub const HELD: u8 = 2;
    pub const HELD_BEHIND: u8 = 3;
    pub const SUPLEXED: u8 = 4;
    pub const FLUNG: u8 = 9;
}

impl Enemy {
    /// Whether it can begin: its cells have to be there, and the first one asks for them.
    pub(super) fn waits_for_cells(&mut self, scene: &mut Scene) -> bool {
        (self.visible, self.animated, self.stays, self.in_front) = (false, false, false, false);
        if scene.stage.drawing.is_some() {
            return true;
        }
        self.behavior &= !0x80;
        if self.behavior == 0 && self.boss.wait & 1 == 0 {
            self.boss.wait |= 1;
            scene.stage.drawing = Some(0);
            return true;
        }
        false
    }

    /// What is only of these when they begin.
    pub(super) fn begin_as_twin(&mut self, scene: &mut Scene) {
        self.boss.falling = self.boss.pair;
        (self.in_front, self.attributes) = (true, LOOKS);
        *scene.left_over = 0;
    }

    /// Which player it looks for: the same one until it stops again.
    pub(super) fn choose_as_twin(&mut self, scene: &mut Scene) -> u8 {
        self.boss.coming = 0;
        if self.boss.hold != 0 {
            return self.target;
        }
        let mut left_over = *scene.left_over;
        let players = [0, 1].map(|seat| scene.see_fighter(seat));
        let chosen = if !(players[0].counted && players[1].counted) {
            players[1].counted
        } else {
            match players.map(is_barred) {
                [false, false] => true,
                [true, true] => false,
                _ if self.boss.keeps => return self.boss.chosen,
                _ => {
                    // The program fills only the low byte of one of the numbers. The other byte is what was there, which
                    // nearly always gives the first one, but not when the twin before this one has done the same.
                    let x = whole(self.place[X]);
                    let partly = i16::from_be_bytes([left_over, x as u8]);
                    let far = |x: i16, seat: usize| {
                        x.wrapping_sub(whole(players[seat].place[X])).unsigned_abs()
                    };
                    let second = far(partly, 1);
                    left_over = (second >> 8) as u8;
                    second < far(x, 0)
                }
            }
        };
        *scene.left_over = left_over;
        (self.boss.chosen, self.boss.keeps) = (chosen.into(), true);
        self.boss.chosen
    }

    /// Looking for what touches it can fill the register that [`Enemy::choose_as_twin`] needs, with a small number: the box
    /// of something that has been thrown, or how much higher the player who wants to hold it is.
    pub(super) fn fill_register(&self, rules: &Rules, scene: &mut Scene) {
        let [hits, body] = self.boxes.map(|number| number != 0);
        let thrown = scene.thrown.iter().flatten().filter(|slot| **slot != scene.index);
        let mut others = thrown.filter_map(|slot| scene.others[usize::from(*slot)].as_ref());
        let mut fills =
            others.any(|other| other.boxes[0] != 0 && body || other.boxes[1] != 0 && hits);
        for seat in [0, 1] {
            let player = scene.see_fighter(seat);
            if !player.here || player.hurt {
                continue;
            }
            if matches!(player.contact, Contact::Hit | Contact::Touching) {
                break;
            }
            let attack = player.attack.filter(|attack| attack[0] != 0);
            fills |= player.damage == 0
                && player.held.is_none()
                && attack.is_some_and(|attack| self.overlaps(rules, self.boxes[1], &attack));
        }
        if fills {
            *scene.left_over = 0;
        }
    }

    /// It goes from hitting to throwing, or back, if it is alone.
    fn change_way(&mut self, grabs: bool) -> bool {
        let alone = self.boss.pair == 0;
        if alone {
            self.boss.falling = if grabs { GRABS } else { 0 } | self.boss.falling & !GRABS;
        }
        alone
    }

    fn is_near_the_middle(&self) -> bool {
        (0x81..0x1C0).contains(&(self.screen[0] as i16))
    }

    pub(super) fn plan_as_twin(&mut self, rules: &Rules, scene: &mut Scene) {
        self.struck &= struck::DOWN;
        let seat = self.choose_as_twin(scene);
        scene.turn_to(seat);
        self.see_whether_barred(scene);
        self.see_player(scene);
        let Some(touch) = self.suffer_as_boss(rules, scene) else { return };
        if self.boss.falling & GRABS != 0 {
            return self.plan_to_throw(rules, scene, touch);
        }
        if touch == Touch::Hits {
            scene.player.contact = Contact::None;
        }
        if core::mem::take(&mut self.boss.lay) && self.change_way(true) {
            return;
        }
        let [along, across] = self.boss.far;
        if !self.boss.barred
            && self.boss.plan != plan::JUMP
            && (0x10..0x20).contains(&across)
            && along < 0x70
        {
            (self.boss.plan, self.doing) = (plan::WAIT, Doing::Hit);
            if self.animation >= WALK {
                self.boss.wait = 9;
            } else {
                self.boss.wait = 0;
                self.turn(rules, POISE);
            }
            return;
        }
        match self.boss.plan {
            plan::WAIT => {
                self.boss.keeps = false;
                if self.backs_off(rules) {
                    return;
                }
                self.boss.wait = self.boss.wait.wrapping_add(1);
                if self.boss.wait >= 10 {
                    (self.boss.wait, self.boss.plan) = (0, plan::GO);
                    self.turn(rules, WALK);
                } else if self.animation >= WALK {
                    self.turn(rules, STAND);
                }
            }
            plan::GO => {
                if self.backs_off(rules) {
                    return;
                }
                self.go_ahead(4 * ONE);
                self.speed[DEPTH] =
                    if (across < 0x20) == self.boss.side[DEPTH] { ONE } else { -ONE };
                self.slide_on();
            }
            _ => self.jump_back(rules, scene),
        }
    }

    /// To the player, or away from them.
    fn go_ahead(&mut self, speed: i32) {
        self.speed[X] = if self.boss.side[X] { -speed } else { speed };
    }

    /// Whether the player is so near that it jumps back.
    fn backs_off(&mut self, rules: &Rules) -> bool {
        let near = self.boss.far[X] < 0x60;
        if near {
            (self.boss.wait, self.boss.plan) = (0, plan::JUMP);
            self.turn(rules, JUMP_BACK);
        }
        near
    }

    fn jump_back(&mut self, rules: &Rules, scene: &mut Scene) {
        const LEAVES: u8 = 4;
        self.boss.wait = self.boss.wait.wrapping_add(1);
        match self.boss.wait {
            LEAVES => {
                self.speed[DEPTH] = if self.boss.side[DEPTH] { -ONE } else { ONE };
                self.speed[HEIGHT] = -0x7_4000;
                self.go_ahead(-4 * ONE);
                scene.orders.ask(noise::JUMP);
                self.slide_on();
            }
            ..LEAVES => {}
            _ => self.land_on_feet(rules, scene),
        }
    }

    fn land_on_feet(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.is_down() {
            return self.touch_floor(rules, scene);
        }
        self.speed[HEIGHT] += FALLS;
        self.slide_on();
    }

    fn touch_floor(&mut self, rules: &Rules, scene: &mut Scene) {
        scene.orders.ask(noise::LAND);
        self.stand_still();
        (self.boss.wait, self.boss.plan) = (0, plan::WAIT);
        self.be_alone(rules);
    }

    /// What does the one who throws.
    fn plan_to_throw(&mut self, rules: &Rules, scene: &mut Scene, touch: Touch) {
        if touch == Touch::Hits {
            if self.takes(rules, scene) {
                return;
            }
            scene.player.contact = Contact::None;
        }
        match self.boss.plan {
            plan::WAIT => {
                if core::mem::take(&mut self.boss.lay) && self.change_way(false) {
                    return;
                }
                self.boss.keeps = false;
                if self.flees(rules) || self.leaps(rules, scene) || self.boss.barred {
                    return;
                }
                self.boss.waited = !self.boss.waited;
                if self.boss.waited || !self.change_way(false) {
                    self.boss.plan = plan::GO;
                    self.turn(rules, WALK);
                }
            }
            plan::GO => {
                if self.flees(rules) || self.leaps(rules, scene) {
                    return;
                }
                self.go_ahead(2 * ONE);
                let speed = match self.boss.far[DEPTH] {
                    0x20.. => 4,
                    0x10.. => 2,
                    8.. => 1,
                    _ => 0,
                } * ONE;
                self.speed[DEPTH] = if self.boss.side[DEPTH] { -speed } else { speed };
                self.slide_on();
            }
            plan::JUMP => {
                if self.left_steps == 2 {
                    let up = match self.frame {
                        2 => -0x1C,
                        0xC => 0x1C,
                        _ => 0,
                    };
                    let height = whole(self.place[HEIGHT]).wrapping_add(up);
                    set_whole(&mut self.place[HEIGHT], height);
                }
                self.land_on_feet(rules, scene);
            }
            _ => self.jump_back(rules, scene),
        }
    }

    /// It jumps back from who cannot be hit now. Says whether it does.
    fn flees(&mut self, rules: &Rules) -> bool {
        let flees = self.boss.barred && self.boss.far[X] < 0x90 && self.is_near_the_middle();
        if flees {
            (self.boss.wait, self.boss.plan) = (0, plan::JUMP_BACK);
            self.turn(rules, JUMP_BACK);
        }
        flees
    }

    /// It jumps to who looks at it, if they are near or go away. Says whether it does.
    fn leaps(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        let left = self.boss.side[X];
        let along = self.boss.far[X];
        let goes_left = scene.player.speed[X] < 0;
        let on_floor = whole(scene.player.place[HEIGHT]) == whole(self.boss.floor);
        let reached = along < 0x40 || on_floor && along < 0x70 && goes_left == left;
        if !reached || (scene.player.animation & 2 != 0) == left {
            return false;
        }
        (self.boss.wait, self.boss.plan) = (0, plan::JUMP);
        self.speed[HEIGHT] = -10 * ONE;
        self.go_ahead(3 * ONE);
        self.slide_on();
        scene.orders.ask(noise::JUMP);
        self.turn(rules, LEAP);
        true
    }

    /// It has the player, if one of them is on the floor. Says whether it does.
    fn takes(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        if self.boss.barred || self.boss.plan == plan::JUMP_BACK {
            return false;
        }
        self.boss.wait = if self.is_down() {
            0
        } else if whole(scene.player.place[HEIGHT]) == whole(self.boss.floor) {
            self.place[HEIGHT] = self.boss.floor;
            0xF8
        } else {
            return false;
        };
        (self.boss.plan, self.doing) = (plan::WAIT, Doing::Hit);
        self.boss.chosen = scene.seat;
        let player = &mut *scene.player;
        let x = whole(self.place[X]);
        let ahead = x as u16 >= whole(player.place[X]) as u16;
        let (message, animation, far) = if ahead == (player.animation & 2 != 0) {
            (tell::HELD_BEHIND, TAKE_BEHIND, 0x18)
        } else {
            (tell::HELD, TAKE, 0x2C)
        };
        (player.message, self.boss.coming) = (message, message);
        (player.place[DEPTH], player.place[HEIGHT]) = (self.place[DEPTH], self.boss.floor);
        set_whole(&mut player.place[X], x.wrapping_add(if ahead { -far } else { far }));
        self.begin(rules, animation, ahead);
        true
    }

    pub(super) fn strike_as_twin(&mut self, rules: &Rules, scene: &mut Scene) {
        self.struck &= struck::DOWN;
        self.strength = self.boss.strength;
        scene.turn_to(self.boss.chosen);
        self.see_whether_barred(scene);
        for i in [X, DEPTH] {
            self.see(i, whole(scene.player.place[i]));
        }
        let Some(touch) = self.suffer_as_boss(rules, scene) else { return };
        if self.boss.falling & GRABS != 0 {
            return self.throw_player(rules, scene, touch);
        }
        if touch == Touch::Hits {
            // This knocks down.
            scene.player.message = 1;
        }
        self.boss.wait = self.boss.wait.wrapping_add(1);
        match self.boss.wait {
            ..10 => return,
            10 => {
                scene.orders.ask(noise::JUMP);
                let far = scene.player.place[DEPTH].wrapping_sub(self.place[DEPTH]);
                self.speed[DEPTH] = far >> 4;
                set_whole(&mut self.speed[HEIGHT], -10);
                self.go_ahead(0x2_AAAA);
                self.turn(rules, SOMERSAULT);
                return self.slide_on();
            }
            0x14 => self.turn(rules, DIVE),
            0x18 => scene.orders.ask(noise::TWIN_SHOUT),
            0x2A => return self.turn(rules, STAND),
            0x2C => {
                self.change_way(true);
                (self.boss.wait, self.doing) = (0, Doing::Decide);
                return self.turn(rules, STAND);
            }
            _ => {}
        }
        if !self.is_down() {
            self.speed[HEIGHT] += FALLS;
            self.slide_on();
        } else if self.speed[HEIGHT] != 0 {
            scene.orders.ask(noise::LAND);
            self.stand_still();
            self.turn(rules, POISE);
        }
    }

    fn throw_player(&mut self, rules: &Rules, scene: &mut Scene, touch: Touch) {
        let message = self.boss.coming;
        // The program tells it to what it has just been hit with, if there is something.
        let hit = matches!(touch, Touch::Thrown(true));
        if !hit {
            scene.player.message = message;
        }
        self.boss.wait = self.boss.wait.wrapping_add(1);
        match (self.boss.wait, message) {
            (0x16, tell::FLUNG) | (0x2E, tell::SUPLEXED) => {
                self.change_way(false);
                self.touch_floor(rules, scene);
            }
            (2, _) => {
                let (message, animation) = if message == tell::HELD {
                    (tell::FLUNG, FLING)
                } else {
                    (tell::SUPLEXED, SUPLEX)
                };
                self.boss.coming = message;
                if !hit {
                    scene.player.message = message;
                }
                self.turn(rules, animation);
                scene.orders.ask(noise::TWIN_SHOUT);
            }
            _ => {}
        }
    }
}

/// Whether nobody can hit a player now.
fn is_barred(player: &Fighter) -> bool {
    player.hurt || player.safe.is_some() || matches!(player.state as u8, 0x5A..=0x5F)
}

#[cfg(test)]
mod tests {
    use super::{
        super::{
            tests::ATTACK,
            thing::tests::{NOTHING, Street},
        },
        *,
    };
    use crate::stage::flag;

    /// The player is at 200, and one of them is here, on the floor. The way is not that of the program to begin, but its
    /// cells are here already.
    fn street(x: i32, grabs: bool) -> Street {
        let mut street = Street::new();
        (street.world.stage.flags, street.world.stage.level) = (flag::LAST, 1);
        let place = [x * ONE, 60 * ONE, 160 * ONE];
        let mut twin = Enemy { place, ..Enemy::new(KIND, Doing::Arrive) };
        twin.boss.wait = 1;
        street.world.others[0] = Some(twin);
        street.step(NOTHING);
        assert_eq!(street.doing(0), Some(Doing::Decide));
        let twin = street.world.others[0].as_mut().unwrap();
        assert!(twin.in_front);
        // As if there were another one, so that it does not change its way.
        twin.boss.pair = 1 + u8::from(grabs);
        twin.boss.falling = if grabs { GRABS } else { 0 };
        street
    }

    #[test]
    fn the_first_one_waits_for_the_cells_that_it_asks_for() {
        let mut street = Street::new();
        street.world.stage.flags = flag::LAST;
        street.world.others[0] = Some(Enemy::new(KIND, Doing::Arrive));
        for _ in 0..3 {
            street.step(NOTHING);
            assert_eq!(street.doing(0), Some(Doing::Arrive));
            assert_eq!(street.world.stage.drawing, Some(0));
        }
        street.world.stage.drawing = None;
        street.step(NOTHING);
        assert_eq!((street.doing(0), street.world.stage.drawing), (Some(Doing::Decide), None));
    }

    #[test]
    fn who_hits_comes_near_and_jumps_back() {
        let mut street = street(380, false);
        let there = |world: &crate::world::World| world.others[0].unwrap();
        assert!(street.until(|world| there(world).boss.plan == plan::GO));
        assert!(street.until(|world| there(world).boss.plan == plan::JUMP));
        let near = there(&street.world).place[X];
        assert!(near < 380 * ONE);
        assert!(street.until(|world| there(world).place[HEIGHT] < 160 * ONE));
        assert!(street.until(|world| there(world).boss.plan == plan::WAIT));
        assert!(there(&street.world).place[X] > near);
    }

    #[test]
    fn who_throws_takes_the_player_and_throws_them() {
        let mut street = street(230, true);
        let of_twins = street.rules.of_things.iter_mut().find(|(kind, _)| *kind == KIND).unwrap();
        for boxes in of_twins.1[usize::from(LEAP / 2)..][..2].iter_mut().flatten() {
            boxes.1.iter_mut().flatten().for_each(|boxes| boxes[0] = ATTACK);
        }
        // The player looks to the right, to it.
        assert!(street.until(|world| world.others[0].unwrap().boss.plan == plan::JUMP));
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Hit));
        let twin = street.world.others[0].unwrap();
        assert!([tell::HELD, tell::HELD_BEHIND].contains(&twin.boss.coming));
        let player = street.world.player.place[X];
        assert_eq!((twin.place[X] - player).abs() / ONE, 0x2C);
        assert!(street.until(|world| world.others[0].unwrap().boss.coming == tell::FLUNG));
        assert!(street.world.orders.iter().any(|sound| sound == noise::TWIN_SHOUT));
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Decide));
    }

    #[test]
    fn nobody_looks_for_who_cannot_be_hit() {
        let safe = Fighter { safe: Some(1), ..crate::player::tests::fighter() };
        assert!(is_barred(&safe));
        assert!(!is_barred(&Fighter { safe: None, ..safe }));
        assert!(is_barred(&Fighter { safe: None, hurt: true, ..safe }));
    }
}
