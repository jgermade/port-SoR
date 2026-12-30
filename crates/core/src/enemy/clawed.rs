//! The enemy at the end of the second round, which has claws, and avoids those who jump to it.
//!
//! Its states are at `$015E84`. It has most of them from [`super::boss`]: here is only what it does alone, and how it hits.
//! Its claws are another object, and what it leaves behind while it slides are others.

use super::{
    DEPTH, Doing, Enemy, HEIGHT, Rules, Scene, Touch, X,
    boss::{LOOKS, PLACES},
    noise, whole,
};
use crate::player::{ONE, Slot, set_whole};

/// The enemy.
pub const KIND: u8 = 0x55;
/// Its claws, which are only seen while they hit.
pub const CLAWS: u8 = 0x98;
/// What it leaves behind while it slides.
pub const ECHO: u8 = 0x99;
/// The animations of all.
pub(super) const ANIMATIONS: u32 = 0x2_E44A;

const STRIKE: u8 = 4;
const CLAWS_AHEAD: u8 = 0x24;
const CLAWS_BACK: u8 = 0x28;

/// The parts of what it does alone.
mod plan {
    /// Goes near the player, or away.
    pub const WANDER: u8 = 0;
    /// Goes to them.
    pub const GO: u8 = 1;
    /// Comes back into the picture.
    pub const COME_IN: u8 = 2;
}

/// The parts of a hit.
mod part {
    /// From its place.
    pub const STAND: u8 = 0;
    /// Out of the way of who jumps.
    pub const DODGE: u8 = 1;
    /// And then to them.
    pub const SLIDE: u8 = 2;
}

impl Enemy {
    /// Nothing of this goes on once something has happened to it.
    pub(super) fn stop_dodging(&mut self) {
        match self.doing {
            Doing::Arrive | Doing::Decide | Doing::Hit => return,
            Doing::Choke => {}
            _ => (self.boss.plan, self.animated) = (plan::WANDER, true),
        }
        self.boss.dodges = false;
    }

    pub(super) fn plan_with_claws(&mut self, rules: &Rules, scene: &mut Scene) {
        const PATIENCE: u8 = 0x78;
        let player = &scene.player;
        let speed = [X, DEPTH].map(|i| player.speed[i]);
        let depth = whole(player.place[DEPTH]);
        let looks_left = player.animation & 2 != 0;
        self.struck &= super::struck::DOWN;
        self.see_whether_barred(scene);
        self.see_player(scene);
        if self.suffer_as_boss(rules, scene).is_none() {
            return;
        }
        self.boss.wait = self.boss.wait.wrapping_add(1);
        // Here it is how long it has not hit.
        self.boss.falling = self.boss.falling.wrapping_add(1);
        if !self.boss.barred && self.reaches_with_claws(whole(speed[X])) {
            (self.boss.plan, self.boss.falling, self.doing) = (part::STAND, 0, Doing::Hit);
            self.begin(rules, self.animation + STRIKE, self.left());
            return self.show_claws(rules, scene);
        }
        if self.dodge(rules, scene) {
            return;
        }
        if self.boss.wait >= 10 {
            self.boss.wait = 0;
        }
        let left = self.boss.side[X];
        let [along, across] = self.boss.far;
        match self.boss.plan {
            plan::WANDER => {
                let tired = self.boss.falling >= PATIENCE;
                if tired {
                    self.boss.falling = 0;
                }
                if tired && self.boss.barred {
                    return self.keep_distance(speed);
                }
                if tired && depth as u16 >= 16 {
                    self.boss.plan = plan::GO;
                    return;
                }
                let seen = self.screen[0] as i16;
                if !(0x80..0x1C0).contains(&seen) {
                    self.speed[X] = if seen < 0x120 { 4 * ONE } else { -4 * ONE };
                    self.speed[DEPTH] = if (depth as u16) < 0x38 { 4 * ONE } else { -4 * ONE };
                    (self.boss.coming, self.boss.plan) = (0x28, plan::COME_IN);
                    return self.slide_on();
                }
                // It only goes to those who do not look at it.
                if along < 0x19 || left != looks_left {
                    return self.keep_distance(speed);
                }
                let near = along < 0x48 && across < 0x20;
                self.go_beside_player(if near { 0 } else { 4 * ONE });
            }
            plan::GO => {
                if self.dodge(rules, scene) {
                    return;
                }
                if (depth as u16) < 0x14 || along < 0x19 {
                    self.boss.plan = plan::WANDER;
                }
                self.go_beside_player(4 * ONE);
            }
            _ => {
                self.boss.coming = self.boss.coming.wrapping_sub(1);
                if self.boss.coming == 0 {
                    (self.boss.plan, self.speed[X]) = (plan::WANDER, 0);
                }
                self.slide_on();
            }
        }
    }

    fn go_beside_player(&mut self, speed: i32) {
        self.speed[X] = if self.boss.side[X] { -speed } else { speed };
        self.avoid();
        self.slide_on();
    }

    /// Neither near nor far, and across the street as the player does not go.
    fn keep_distance(&mut self, player: [i32; 2]) {
        let along = self.boss.far[X];
        let left = self.boss.side[X];
        if along <= 0x78 {
            self.speed[X] = if left { ONE } else { -ONE };
        } else if along >= 0x90 {
            self.speed[X] = if left { -ONE } else { ONE };
        }
        let goes = whole(player[X]) != 0;
        self.speed[DEPTH] = match player[DEPTH] {
            0 if goes => -ONE,
            speed => -speed,
        };
        self.slide_on();
    }

    fn reaches_with_claws(&self, speed: i16) -> bool {
        let comes = if self.boss.side[X] { speed.wrapping_neg() } else { speed };
        let reach = match comes {
            0 => 0x58,
            1.. => 0x50,
            _ => 0x68,
        };
        let [along, across] = self.boss.far;
        let wide = if self.boss.side[DEPTH] { 10 } else { 0x1C };
        (0x18..reach).contains(&along) && across < wide && self.boss.hold == 0
    }

    /// If somebody jumps to it, it goes out of their way. Says whether it does.
    fn dodge(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        let [along, across] = self.boss.far;
        if !jumps(scene) || across >= 0x12 || along >= 0x78 {
            return false;
        }
        self.speed[DEPTH] = if self.boss.side[DEPTH] { -4 * ONE } else { 4 * ONE };
        (self.boss.plan, self.boss.dodges, self.animated) = (part::DODGE, true, false);
        self.leave_echo(rules, scene);
        self.doing = Doing::Hit;
        self.show_claws(rules, scene);
        self.slide_on();
        (self.boss.wait, self.boss.falling) = (0, 0);
        self.turn(rules, STRIKE);
        true
    }

    pub(super) fn strike_with_claws(&mut self, rules: &Rules, scene: &mut Scene) {
        const LAST_FRAME: u8 = 0x13;
        self.struck &= super::struck::DOWN;
        self.see_whether_barred(scene);
        for i in [X, DEPTH] {
            self.see(i, whole(scene.player.place[i]));
        }
        let Some(touch) = self.suffer_as_boss(rules, scene) else { return };
        if touch == Touch::Hits {
            // This knocks down.
            scene.player.message = 1;
        }
        let [along, across] = self.boss.far;
        match self.boss.plan {
            part::STAND => {
                if !self.dodge(rules, scene) && self.frame == LAST_FRAME {
                    let x = whole(self.place[X]) + if self.left() { -8 } else { 8 };
                    set_whole(&mut self.place[X], x);
                    self.be_alone(rules);
                }
            }
            part::DODGE => {
                self.boss.dodges = true;
                if !jumps(scene) || across >= 0x1A {
                    self.boss.plan = part::SLIDE;
                }
                self.leave_echo(rules, scene);
                self.slide_on();
            }
            _ => {
                self.boss.dodges = true;
                let wide = if self.boss.side[DEPTH] { 6 } else { 0x18 };
                if (0x18..0x40).contains(&along) && across < wide {
                    (self.boss.plan, self.boss.dodges) = (part::STAND, false);
                    self.animated = true;
                    return self.stand_still();
                }
                let beside = whole(scene.player.place[X]) + 0x18;
                let left = beside < whole(self.place[X]);
                self.speed[X] = if left { -8 * ONE } else { 8 * ONE };
                self.avoid();
                self.leave_echo(rules, scene);
                self.slide_on();
            }
        }
    }

    fn show_claws(&mut self, rules: &Rules, scene: &mut Scene) {
        let Some(slot) = free(scene) else { return };
        self.boss.partner = Some(slot as Slot);
        let mut claws = Self::new(CLAWS, Doing::Carried);
        (claws.attributes, claws.animated, claws.stays) = (LOOKS, true, true);
        claws.boss.partner = Some(scene.index);
        claws.begin(rules, CLAWS_AHEAD, false);
        claws.follow_owner(self, scene);
        scene.others[slot] = Some(claws);
    }

    fn follow_owner(&mut self, owner: &Self, scene: &mut Scene) {
        let look = match owner.frame {
            3..5 => Some(CLAWS_AHEAD),
            0xC..0xE => Some(CLAWS_BACK),
            _ => None,
        };
        self.visible = look.is_some();
        if let Some(look) = look {
            self.animation = look | u8::from(!owner.left()) << 1;
        }
        for (i, far) in [(X, 0), (DEPTH, 4), (HEIGHT, 0)] {
            set_whole(&mut self.place[i], whole(owner.place[i]) + far);
        }
        if matches!(owner.frame, 3 | 0xC) && owner.left_steps == 1 {
            scene.orders.ask(noise::CLAWS);
        }
    }

    /// Says whether they are still there.
    pub(super) fn act_as_claws(&mut self, scene: &mut Scene) -> bool {
        let owner = self.boss.partner.and_then(|slot| scene.others[usize::from(slot)]);
        let Some(owner) = owner.filter(|owner| owner.doing == Doing::Hit) else { return false };
        self.follow_owner(&owner, scene);
        true
    }

    fn leave_echo(&self, rules: &Rules, scene: &mut Scene) {
        const STEPS: u8 = 5;
        let Some(slot) = free(scene) else { return };
        let mut echo = Self::new(ECHO, Doing::Carried);
        echo.begin(rules, self.animation, self.left());
        (echo.attributes, echo.frame, echo.boss.wait) = (LOOKS, self.frame, STEPS);
        for (its, mine) in echo.place.iter_mut().zip(self.place) {
            set_whole(its, whole(mine));
        }
        scene.others[slot] = Some(echo);
    }

    /// Says whether it is still there.
    pub(super) fn act_as_echo(&mut self) -> bool {
        self.boss.wait = self.boss.wait.wrapping_sub(1);
        self.boss.wait != 0
    }
}

/// The first free place after the enemy.
fn free(scene: &Scene) -> Option<usize> {
    (usize::from(scene.index) + 1..PLACES).find(|slot| scene.others[*slot].is_none())
}

/// Whether the player hits from the air.
fn jumps(scene: &Scene) -> bool {
    matches!(scene.player.state as u8, 0x16 | 0x17 | 0x42 | 0x43)
}

#[cfg(test)]
mod tests {
    use super::{super::thing::tests::Street, *};
    use crate::player::{Pad, State, button};
    use crate::stage::flag;

    const NOTHING: Pad = Pad { held: 0, pressed: 0 };

    /// The player is at 200 and looks to the right, and the end of the round has come.
    fn street(x: i32) -> Street {
        let mut street = Street::new();
        street.world.stage.flags = flag::LAST;
        street.world.stage.level = 1;
        let place = [x * ONE, 60 * ONE, 160 * ONE];
        street.world.others[0] = Some(Enemy { place, ..Enemy::new(KIND, Doing::Arrive) });
        street.step(NOTHING);
        assert_eq!(street.doing(0), Some(Doing::Decide));
        street
    }

    /// Whether nothing hurts it now.
    fn dodges(street: &Street) -> bool {
        street.world.others[0].unwrap().boss.dodges
    }

    #[test]
    fn its_claws_are_there_while_it_hits() {
        let mut street = street(270);
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Hit));
        street.step(NOTHING);
        assert_eq!(street.count(CLAWS), 1);
        street.world.others[0].as_mut().unwrap().doing = Doing::Decide;
        street.world.others[0].as_mut().unwrap().boss.barred = true;
        street.world.player.hurt = true;
        street.step(NOTHING);
        assert_eq!(street.count(CLAWS), 0);
    }

    #[test]
    fn it_avoids_who_jumps_to_it_and_nothing_hurts_it() {
        let mut street = street(300);
        let [jump, hit] =
            [button::C, button::B].map(|button| Pad { held: button, pressed: button });
        street.step(jump);
        assert!(street.until(|world| world.player.speed[HEIGHT] < 0));
        assert!(!dodges(&street), "a jump without a hit is nothing to avoid");
        street.step(hit);
        assert_eq!(street.world.player.state, State::JumpAttack);
        assert!(dodges(&street));
        assert_eq!(street.doing(0), Some(Doing::Hit));
        assert!(street.count(ECHO) > 0);
        let enemy = street.world.others[0].as_mut().unwrap();
        (enemy.boss.damage, enemy.energy) = (5, 10);
        street.step(NOTHING);
        assert_eq!(street.world.others[0].unwrap().energy, 10);
        // What it leaves behind does not stay for long.
        assert!(street.until(|world| {
            let mut all = world.others.iter().flatten();
            !world.others[0].unwrap().boss.dodges && all.all(|other| other.kind != ECHO)
        }));
    }

    #[test]
    fn a_hit_hurts_it_and_without_energy_the_round_ends() {
        let mut street = street(380);
        let energy = street.world.others[0].unwrap().energy;
        let struck = |street: &mut Street, damage| {
            let boss = &mut street.world.others[0].as_mut().unwrap().boss;
            (boss.damage, boss.attacker) = (damage, Some(super::super::Who::Player));
            street.step(NOTHING);
            assert_eq!(street.doing(0), Some(Doing::Hurt));
        };
        struck(&mut street, 3);
        assert_eq!(street.world.others[0].unwrap().energy, energy - 3);
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Decide));
        struck(&mut street, 200);
        assert!(street.until(|world| world.stage.ends));
        assert!(street.world.stage.beaten);
    }
}
