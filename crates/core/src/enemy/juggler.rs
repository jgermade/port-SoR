//! The enemy of kind `$27`, which juggles with axes and throws them, and its axes, which are objects of kind `$28`.
//!
//! In the program the states of the enemy are at `$01037C`, and those of the axes at `$0103A2`.

use super::{
    DEPTH, Doing, Enemy, HEIGHT, Rules, STAND, Scene, Touch, Who, X, random, set_whole, thing,
    whole,
};
use crate::{
    DataError,
    ground::Floor,
    player::{Contact, Fighter, ONE, State},
    rom::Rom,
};

/// The enemy.
pub(super) const KIND: u8 = super::kind::JUGGLER;
/// What it has in the air.
pub(super) const AXE: u8 = super::kind::AXE;

/// Places in the table of animations.
const THROWING: u8 = 0x14;
const JUMPING: u8 = 0x20;
const AXES: [u8; 2] = [0x18, 0x1C];
/// In the behavior: it has the other axes.
const OTHER_AXES: u8 = 1 << 4;
/// Bits of what it has done while it throws all of them.
const THROWS: u8 = 1;
const GIVEN: u8 = 2;
const FIRST_GIVEN: u8 = 3;
const LAST_GIVEN: u8 = 4;

/// Lists that the program chooses from by chance.
const JUMPS: u32 = 0xF3A2;
const JUMP_PACES: u32 = 0xF3AA;
const JUMP_SPEEDS: u32 = 0xF3B2;
const DEPTHS: u32 = 0xF53C;
/// Where across the street an axe goes when a weapon hits it.
const RETURNS: u32 = 0x1_009C;

/// What the ROM says about it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Tables {
    after_jump: [u8; 4],
    jump_paces: [u16; 4],
    jump_speeds: [i8; 4],
    depths: [u8; 8],
    returns: [i16; 4],
}

impl Tables {
    pub fn read(rom: &Rom) -> Result<Self, DataError> {
        let words = |address: u32| {
            let all: [u8; 8] = rom.array(address).ok_or(DataError { address })?;
            Ok(core::array::from_fn(|i| u16::from_be_bytes([all[2 * i], all[2 * i + 1]])))
        };
        let speeds: [u8; 4] = rom.array(JUMP_SPEEDS).ok_or(DataError { address: JUMP_SPEEDS })?;
        Ok(Self {
            after_jump: words(JUMPS)?.map(|word: u16| (word >> 8) as u8),
            jump_paces: words(JUMP_PACES)?,
            jump_speeds: speeds.map(|speed| speed as i8),
            depths: rom.array(DEPTHS).ok_or(DataError { address: DEPTHS })?,
            returns: words(RETURNS)?.map(|word: u16| word as i16),
        })
    }
}

/// What the values of the program are for the enemy.
pub(super) const DOINGS: &[(u8, Doing)] = &[
    (8, Doing::Circle),
    (9, Doing::Detour),
    (0xA, Doing::KeepAway),
    (0xB, Doing::Flurry),
    (0xC, Doing::Approach),
    (0xD, Doing::Retreat),
    (0xE, Doing::Throw),
    (0xF, Doing::Hop),
    (0x10, Doing::Watch),
    (0x11, Doing::Fall),
    (0x12, Doing::Surround),
];
/// And for the axes. Nothing is shared.
pub(super) const DOINGS_OF_AXES: &[(u8, Doing)] = &[
    (0, Doing::Arrive),
    (1, Doing::Carried),
    (2, Doing::Fly),
    (3, Doing::Drop),
    (4, Doing::ThrowWeapon),
    (5, Doing::Appear),
];

fn free(others: &[Option<Enemy>], acting: usize) -> Option<usize> {
    others.iter().take(32).enumerate().position(|(i, other)| other.is_none() && i != acting)
}

/// An axe of somebody.
fn axe(whose: Option<Who>, doing: Doing) -> Enemy {
    Enemy { holder: whose, ..Enemy::new(AXE, doing) }
}

/// The enemy.
impl Enemy {
    /// Says whether it did something: it does the rest as the others.
    pub(super) fn juggle(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        match self.doing {
            Doing::Down => {
                (self.third_timer, self.doing) = (0, Doing::Fall);
                return false;
            }
            Doing::Wander => {
                self.wander(rules, scene);
                self.lose_axes_if_hurt();
            }
            Doing::Surround => {
                if !self.has_done(0) {
                    self.take_axes(scene);
                }
                self.circle(rules, scene);
                self.lose_axes_if_hurt();
            }
            Doing::Circle => self.go_around_juggling(rules, scene),
            Doing::Detour => self.go_beside_juggling(rules, scene),
            Doing::KeepAway => self.leave_juggling(scene, rules),
            Doing::Flurry => self.throw_all(rules, scene),
            Doing::Approach => self.come_juggling(rules, scene),
            Doing::Retreat => self.go_to_side(rules, scene),
            Doing::Throw => self.throw_some(rules, scene),
            Doing::Hop => self.jump(rules, scene),
            Doing::Watch => self.look_around(scene),
            _ => return false,
        }
        true
    }

    fn lose_axes_if_hurt(&mut self) {
        if self.doing == Doing::Hurt {
            self.third_timer = 0;
        }
    }

    /// Makes the object that makes the axes, unless it has them.
    fn take_axes(&mut self, scene: &mut Scene) {
        if core::mem::replace(&mut self.third_timer, 1) & 1 == 0
            && let Some(place) = free(scene.others, scene.index.into())
        {
            scene.others[place] = Some(axe(Some(Who::Other(scene.index)), Doing::Appear));
        }
    }

    /// Whether nothing stops it. If something does, it loses the axes.
    fn goes_on(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        let goes = self.is_touched(rules, scene).is_some();
        if !goes {
            self.third_timer = 0;
        }
        goes
    }

    pub(super) fn is_seen(&self) -> bool {
        (128..448).contains(&self.screen[0])
    }

    /// Goes away if the player is near.
    fn avoids(&mut self, player: &Fighter) -> bool {
        let near = self.distance_along(player) < 64;
        if near {
            self.go(Doing::Wander);
        }
        near
    }

    fn come_juggling(&mut self, rules: &Rules, scene: &mut Scene) {
        const FAR: i16 = 0x6C;
        if self.first(0) {
            if !self.choose_target(scene) {
                return;
            }
            self.take_axes(scene);
            if !self.is_seen() {
                return self.go(Doing::Wander);
            }
            self.begin_to_player(rules, STAND, scene.player);
            (self.animated, self.left_steps) = (true, 1);
            let [x, depth, _] = scene.player.place.map(whole);
            let far = if whole(self.place[X]) > x { FAR } else { -FAR };
            (self.goal, self.pace, self.timer) = ([x + far, depth], 0x200, 160);
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            return self.go(Doing::Decide);
        }
        if !self.goes_on(rules, scene) {
            return;
        }
        if self.head_for_goal(rules, scene.around) {
            self.go(Doing::Circle);
        } else {
            self.walk(scene);
        }
    }

    /// To the other half of the street, and then to the side of the player.
    fn go_around_juggling(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.goal[1] = if whole(scene.player.place[DEPTH]) > 32 { 8 } else { 56 };
        }
        if !self.goes_on(rules, scene) {
            return;
        }
        if !self.head_for_goal(rules, scene.around) {
            return self.walk(scene);
        }
        // The program has here a byte that also is a count of steps.
        if self.seen_speed & 0x100 == 0 {
            self.seen_speed |= 0x100;
            let right = whole(scene.player.place[X]) > whole(self.place[X]);
            self.goal[0] += if right { 40 } else { -40 };
        } else {
            self.seen_speed = 0;
            self.go(Doing::Detour);
        }
    }

    fn go_beside_juggling(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            if !self.is_seen() {
                return self.go(Doing::Wander);
            }
            let far = whole(self.place[X]).wrapping_sub(whole(scene.player.place[X]));
            match far.unsigned_abs() {
                0..=40 => {}
                41..=64 => return self.go(Doing::Decide),
                _ => return self.go(Doing::KeepAway),
            }
            self.pace = 0x380;
            self.goal[0] += if far > 0 { 40 } else { -40 };
        }
        if !self.goes_on(rules, scene) {
            return;
        }
        if self.head_for_goal(rules, scene.around) {
            self.go(Doing::Detour);
        } else {
            self.walk(scene);
        }
    }

    /// Away from the player along the street, and to its depth.
    fn leave_juggling(&mut self, scene: &mut Scene, rules: &Rules) {
        if self.first(0) {
            let [x, depth, _] = scene.player.place.map(whole);
            self.speed[X] = if x < whole(self.place[X]) { 0x2_C000 } else { -0x2_C000 };
            self.speed[DEPTH] = if depth > whole(self.place[DEPTH]) { 0x2_2000 } else { -0x2_2000 };
        }
        if !self.goes_on(rules, scene) {
            return;
        }
        let far = whole(scene.player.place[DEPTH]).wrapping_sub(whole(self.place[DEPTH]));
        if far.unsigned_abs() > 8 {
            return self.walk(scene);
        }
        self.go(if self.is_seen() { Doing::Flurry } else { Doing::Wander });
    }

    /// Waits for the axes to fall to its hands, and throws them.
    fn throw_all(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.animated = true;
            self.set_steps(2, 2);
            (self.second_timer, self.timer, self.seen_speed) = (2, 0x30, 0x50 << 8);
        }
        if !self.goes_on(rules, scene) {
            return;
        }
        if !self.has_done(THROWS) {
            self.seen_speed -= 0x100;
            if self.seen_speed & !0xFF == 0 {
                return self.end_throws();
            }
            if !self.has_done(FIRST_GIVEN) {
                return;
            }
            self.done |= 1 << THROWS;
            self.begin_to_player(rules, THROWING, scene.player);
            self.animated = false;
        }
        if !self.has_done(LAST_GIVEN) {
            self.timer = self.timer.wrapping_sub(1);
            if self.timer == 0 {
                self.end_throws();
            }
            return;
        }
        self.animated = true;
        if self.frame != 3 {
            return;
        }
        self.second_timer = self.second_timer.wrapping_sub(1);
        if self.second_timer == 0 {
            return self.end_throws();
        }
        self.done &= !(1 << LAST_GIVEN);
        (self.frame, self.animated) = (0, false);
    }

    fn end_throws(&mut self) {
        self.go(Doing::Decide);
        self.third_timer = 0;
    }

    /// To a side of the picture, from which it throws.
    fn go_to_side(&mut self, rules: &Rules, scene: &mut Scene) {
        const CHOSEN: u8 = 3;
        if self.first(0) {
            self.begin_to_player(rules, STAND, scene.player);
            (self.animated, self.timer) = (true, 8);
        }
        if self.is_touched(rules, scene).is_none() || self.avoids(scene.player) {
            return;
        }
        if self.first(CHOSEN) {
            let x = scene.around.camera[0] + if self.left() { 0x120 } else { 0x20 };
            let depth = rules.juggler.depths[usize::from(random(scene.random) & 7)];
            self.goal = [x, depth.into()];
            let (pace, [steps, left]) = rules.wander[usize::from(random(scene.random) & 3)];
            self.pace = pace;
            self.set_steps(steps, left);
        }
        if self.head_for_goal(rules, scene.around) {
            self.timer = self.timer.wrapping_sub(1);
            if self.timer == 0 {
                return self.go(Doing::Throw);
            }
            self.done &= !(1 << CHOSEN);
        }
        self.walk(scene);
    }

    /// Throws four axes, one after the other.
    fn throw_some(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.first(0) {
            self.begin_to_player(rules, THROWING, scene.player);
            self.set_steps(3, 3);
            (self.animated, self.timer, self.third_timer) = (true, 4, 0);
        }
        if self.is_touched(rules, scene).is_none() || self.avoids(scene.player) {
            return;
        }
        let frame = self.frame;
        match frame {
            2 => self.done &= !(1 << THROWS),
            0 if self.first(THROWS) => {
                self.timer = self.timer.wrapping_sub(1);
                if self.timer == 0 {
                    return self.go(Doing::Decide);
                }
                if let Some(place) = free(scene.others, scene.index.into()) {
                    let thrown = axe(Some(Who::Other(scene.index)), Doing::Arrive);
                    scene.others[place] = Some(Self { behavior: 1, ..thrown });
                }
            }
            _ => {}
        }
    }

    fn jump(&mut self, rules: &Rules, scene: &mut Scene) {
        const LANDED: u8 = 2;
        if self.first(0) {
            self.begin_to_player(rules, JUMPING, scene.player);
            self.animated = false;
            let chosen = usize::from(random(scene.random) & 15);
            self.go_beside(scene.player);
            for (goal, more) in self.goal.iter_mut().zip(rules.circle_goals[chosen]) {
                *goal = goal.wrapping_add(more.into());
            }
            let depth = usize::from(whole(self.place[DEPTH]) as u16 & 3);
            self.pace = rules.juggler.jump_paces[depth];
            let speed = rules.juggler.jump_speeds[usize::from(scene.around.steps & 3)].into();
            set_whole(&mut self.speed[HEIGHT], speed);
            let height = whole(self.place[HEIGHT]) + speed;
            set_whole(&mut self.place[HEIGHT], height);
            self.head_for_goal(rules, scene.around);
        }
        if self.is_touched(rules, scene).is_none() {
            if self.doing == Doing::Hurt {
                let damage = self.toucher_damage(scene);
                self.energy = self.energy.wrapping_sub(damage.into());
                self.go(Doing::Down);
            }
            return;
        }
        if !self.has_done(LANDED) {
            if self.floor(scene.around, [0; 3]).0 != Floor::Air {
                self.walk(scene);
            } else {
                self.move_along(scene.around);
                self.move_across(scene.around);
                if !self.fall(scene) {
                    return;
                }
            }
            self.done |= 1 << LANDED;
            (self.timer, self.frame) = (4, 1);
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            let next = rules.juggler.after_jump[usize::from(whole(self.place[X]) as u16 & 3)];
            self.go(Doing::from_code(KIND, next));
        }
    }

    /// On its place, looking to both sides some times.
    fn look_around(&mut self, scene: &mut Scene) {
        const TURNS: u8 = 1;
        if self.first(0) {
            self.timer = (random(scene.random) & 7) as u8 + 10;
            if self.timer & 1 != 0 {
                self.done |= 1 << TURNS;
                self.second_timer = 3;
            }
        }
        if !self.is_on_floor(scene) {
            return;
        }
        if self.has_done(TURNS) {
            self.second_timer = self.second_timer.wrapping_sub(1);
            if self.second_timer == 0 {
                self.second_timer = 3;
                self.animation ^= 2;
            }
        }
        self.timer = self.timer.wrapping_sub(1);
        if self.timer == 0 {
            self.go(Doing::Hop);
        }
    }
}

/// The axes.
impl Enemy {
    /// Says whether it is still there.
    pub(super) fn act_as_axe(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const TIMES: u8 = 2;
        let holder = match self.holder {
            Some(Who::Other(slot)) => scene.others[usize::from(slot)],
            _ => None,
        };
        match self.doing {
            Doing::Appear => {
                if self.first(0) {
                    (self.visible, self.stays) = (false, true);
                    (self.timer, self.second_timer) = (TIMES, 1);
                }
                self.second_timer = self.second_timer.wrapping_sub(1);
                if self.second_timer != 0 {
                    return true;
                }
                let Some(place) = free(scene.others, scene.index.into()) else { return true };
                let one = axe(self.holder, Doing::Arrive);
                scene.others[place] = Some(Self { strength: self.strength, ..one });
                self.timer = self.timer.wrapping_sub(1);
                self.second_timer = 8;
                self.timer != 0
            }
            Doing::Arrive => {
                self.have_values_of_kind(rules, scene);
                self.begin(rules, STAND, false);
                self.attributes &= 0xFFF;
                (self.stays, self.doing) = (true, Doing::Carried);
                self.set_steps(2, 2);
                let other = holder.is_some_and(|holder| holder.behavior & OTHER_AXES != 0);
                self.animation = AXES[usize::from(other)];
                self.in_front |= scene.around.ground.round == 4;
                if self.behavior != 0 {
                    self.go(Doing::ThrowWeapon);
                    return true;
                }
                self.go_round(rules, scene)
            }
            Doing::Carried => self.go_round(rules, scene),
            Doing::Fly => {
                self.fall_to_be_thrown(holder.as_ref(), scene);
                true
            }
            Doing::Drop => {
                self.drift();
                !self.fall(scene)
            }
            Doing::ThrowWeapon => self.go_to_player(rules, scene, holder.as_ref()),
            _ => true,
        }
    }

    /// From a hand to the other one.
    fn go_round(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const HANDS: i16 = 128;
        const STRUCK: u8 = 2;
        const COMES_BACK: u8 = 1;
        let holder = match self.holder {
            Some(Who::Other(slot)) => usize::from(slot),
            _ => return false,
        };
        let left = scene.others[holder].is_some_and(|holder| holder.left());
        if self.first(0) {
            self.animated = true;
            set_whole(&mut self.place[HEIGHT], HANDS);
            self.speed[HEIGHT] = -9 * ONE;
            self.speed[X] = -ONE;
            self.seen_speed = if left { -8 } else { 24 };
        }
        match self.touch(rules, scene) {
            Touch::Struck => {
                if self.first(STRUCK) {
                    self.make_fall(scene, left);
                    return true;
                }
            }
            touch => {
                if touch != Touch::None {
                    self.tell_that_it_hits(scene);
                }
                if ![0, 1].iter().any(|seat| scene.see_fighter(*seat).counted) {
                    self.go(Doing::Drop);
                    return true;
                }
                self.done &= !(1 << STRUCK);
            }
        }
        let Some(owner) = scene.others[holder].filter(|other| other.kind == KIND) else {
            return false;
        };
        let [x, depth, _] = owner.place.map(whole);
        set_whole(&mut self.place[DEPTH], depth + 8);
        set_whole(&mut self.place[X], x);
        let far = i32::from(self.seen_speed) << 16;
        self.place[X] = self.place[X].wrapping_add(far);
        self.seen_speed = whole(far.wrapping_add(self.speed[X]));
        if !self.has_done(COMES_BACK) {
            self.fall(scene);
            if (whole(self.place[HEIGHT]) as u16) < HANDS as u16 {
                return true;
            }
            if owner.animation & !2 != STAND {
                self.go(Doing::Drop);
                return true;
            }
            self.done |= 1 << COMES_BACK;
            self.speed[X] = 4 * ONE;
        }
        if x + if owner.left() { -8 } else { 24 } > whole(self.place[X]) {
            return true;
        }
        if owner.doing != Doing::Flurry {
            self.go(Doing::Carried);
            return true;
        }
        let Some(owner) = &mut scene.others[holder] else { return false };
        if owner.first(GIVEN) {
            self.go(Doing::Fly);
            return true;
        }
        owner.done |= 1 << FIRST_GIVEN;
        set_whole(&mut self.place[X], x + if owner.left() { 15 } else { -15 });
        self.go(Doing::ThrowWeapon);
        true
    }

    /// The player hits it: another one falls, and this one goes on.
    fn make_fall(&self, scene: &mut Scene, left: bool) {
        let Some(place) = free(scene.others, scene.index.into()) else { return };
        let mut other = axe(self.holder, Doing::Drop);
        for (its, mine) in other.place.iter_mut().zip(self.place) {
            set_whole(its, whole(mine));
        }
        other.in_front = scene.around.ground.round == 4;
        (other.animation, other.attributes) = (self.animation, self.attributes);
        other.speed = [if left { 4 * ONE } else { -4 * ONE }, 0, -6 * ONE];
        scene.others[place] = Some(other);
    }

    fn tell_that_it_hits(&self, scene: &mut Scene) {
        match self.toucher {
            Some(Who::Other(slot)) => {
                let other = scene.others[usize::from(slot)].as_mut();
                if let Some(other) = other.filter(|other| thing::is_thing(other.kind)) {
                    other.contact = Touch::Hits.code();
                }
            }
            who => {
                let player = scene.fighter(who);
                (player.contact, player.message) = (Contact::Hit, 1);
            }
        }
    }

    /// Up, out of the picture, and down to the hand that throws.
    fn fall_to_be_thrown(&mut self, holder: Option<&Self>, scene: &mut Scene) {
        const FALLS: u8 = 1;
        let owner = holder.copied().unwrap_or(Self::new(0, Doing::Foreign));
        if self.first(0) {
            self.speed[HEIGHT] = -22 * ONE;
            self.timer = 0;
        }
        if self.timer != 0 {
            self.timer -= 1;
            return;
        }
        self.fall(scene);
        if !self.has_done(FALLS) {
            if whole(self.place[HEIGHT]) > -20 {
                return;
            }
            self.done |= 1 << FALLS;
            self.speed[HEIGHT] = self.speed[HEIGHT].wrapping_neg();
            let far = if owner.left() { 16 } else { -16 };
            set_whole(&mut self.place[X], whole(owner.place[X]) + far);
            self.timer = 31;
        } else if whole(owner.place[HEIGHT]) - 64 <= whole(self.place[HEIGHT]) {
            let ready = owner.animation & !2 == THROWING;
            self.go(if ready { Doing::ThrowWeapon } else { Doing::Drop });
        }
    }

    fn drift(&mut self) {
        for i in [X, DEPTH] {
            self.place[i] = self.place[i].wrapping_add(self.speed[i]);
        }
    }

    /// Out of the hand, to the player.
    fn go_to_player(&mut self, rules: &Rules, scene: &mut Scene, holder: Option<&Self>) -> bool {
        const THROWN: u8 = 1;
        const TOUCHED: u8 = 4;
        let owner = holder.copied().unwrap_or(Self::new(0, Doing::Foreign));
        let [x, depth, height] = owner.place.map(whole);
        let side = if owner.left() { -1 } else { 1 };
        if self.first(0) {
            (self.frame, self.animated) = (0, false);
            if let Some(Who::Other(slot)) = self.holder
                && let Some(owner) = &mut scene.others[usize::from(slot)]
            {
                owner.done |= 1 << LAST_GIVEN;
            }
            set_whole(&mut self.place[DEPTH], depth - 1);
            set_whole(&mut self.place[HEIGHT], height - 64);
            self.animation = self.animation & !2 | owner.animation & 2;
            set_whole(&mut self.place[X], x - 16 * side);
        }
        if !self.has_done(THROWN) {
            if owner.frame != 1 {
                if owner.animation & !2 != THROWING {
                    self.be_sent_back(rules, scene);
                }
                return true;
            }
            self.done |= 1 << THROWN;
            self.animated = true;
            let [x, height] = [X, HEIGHT].map(|i| whole(self.place[i]));
            set_whole(&mut self.place[HEIGHT], height + 16);
            self.speed[X] = i32::from(10 * side) * ONE;
            set_whole(&mut self.place[X], x + 48 * side);
        }
        match self.touch(rules, scene) {
            Touch::None => self.done &= !(1 << TOUCHED),
            Touch::Hits => return self.hit_player(scene),
            touch => {
                if self.first(TOUCHED) {
                    match touch {
                        Touch::Struck => self.be_struck(rules, scene),
                        Touch::Thrown(true) => self.be_sent_back(rules, scene),
                        _ => return self.hit_player(scene),
                    }
                    return true;
                }
            }
        }
        if self.floor(scene.around, [0; 3]).0 != Floor::Air || !(112..464).contains(&self.screen[0])
        {
            return false;
        }
        self.drift();
        true
    }

    fn hit_player(&self, scene: &mut Scene) -> bool {
        self.tell_that_it_hits(scene);
        if matches!(self.toucher, Some(Who::Player(_))) {
            // It will not be there when the player looks for it.
            scene.fighter(self.toucher).owed = Some(self.strength);
        }
        false
    }

    /// A weapon of the player that is swung in time sends it back.
    fn be_sent_back(&mut self, rules: &Rules, scene: &mut Scene) {
        const PACE: u16 = 0x800;
        const BACK: u8 = 3;
        let weapon = match self.toucher {
            Some(Who::Other(slot)) => scene.others[usize::from(slot)],
            _ => None,
        };
        let seat = weapon.and_then(|weapon| match weapon.holder {
            Some(Who::Player(seat)) => Some(seat),
            _ => None,
        });
        let Some(seat) = seat.filter(|seat| scene.see_fighter(*seat).state == State::Strike) else {
            return self.be_struck(rules, scene);
        };
        if !self.first(BACK) {
            return self.go_to_other(rules, scene, seat);
        }
        let depth = rules.juggler.returns[usize::from(random(scene.random) & 3)];
        let x = scene.around.camera[0] + if self.speed[X] < 0 { 320 } else { 0 };
        self.aim(rules, scene.around, [x, depth], PACE);
    }

    fn be_struck(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.has_done(3) {
            let seat = u8::from(self.toucher == Some(Who::Player(1)));
            return self.go_to_other(rules, scene, seat);
        }
        self.animated = true;
        self.speed[HEIGHT] = -5 * ONE;
        self.speed[X] = self.speed[X].wrapping_neg();
        self.go(Doing::Drop);
    }

    /// To the player who has not sent it back.
    fn go_to_other(&mut self, rules: &Rules, scene: &mut Scene, seat: u8) {
        self.strength = 0x30;
        let goal = [X, DEPTH].map(|i| whole(scene.see_fighter(1 - seat).place[i]));
        self.aim(rules, scene.around, goal, 0x400);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::{super::thing::tests::Street, *};
    use crate::player::Pad;

    const NOTHING: Pad = Pad { held: 0, pressed: 0 };

    pub fn tables() -> Tables {
        Tables {
            after_jump: [8; 4],
            jump_paces: [0x200; 4],
            jump_speeds: [-8; 4],
            depths: [40; 8],
            returns: [0; 4],
        }
    }

    /// The player is at 200, and the enemy does this from the first step on.
    fn street(x: i32, doing: Doing) -> Street {
        let mut street = Street::new();
        street.world.others[0] = Some(Enemy { kind: KIND, doing, ..super::super::tests::enemy(x) });
        street.step(NOTHING);
        street
    }

    #[test]
    fn it_has_two_axes_that_go_round() {
        let mut street = street(400, Doing::Approach);
        assert!(street.until(|world| {
            let axes = world.others.iter().flatten().filter(|other| other.kind == AXE);
            axes.filter(|axe| axe.doing == Doing::Carried).count() == 2
        }));
        // They do not stay without who has them.
        street.world.others[0] = None;
        assert!(street.until(|world| world.others.iter().flatten().all(|other| other.kind != AXE)));
    }

    #[test]
    fn it_throws_axes_from_a_side() {
        let mut street = street(400, Doing::Throw);
        assert!(street.until(|world| world.others.iter().flatten().any(|other| other.kind == AXE)));
        assert!(street.until(|world| world.others[0].unwrap().doing != Doing::Throw));
    }

    #[test]
    fn what_it_throws_hits_the_player() {
        let full = Street::new().world.player.energy;
        let mut street = street(400, Doing::Throw);
        let actions = street.rules.actions.last_mut().unwrap();
        for boxes in actions.iter_mut().flatten() {
            boxes.1.iter_mut().flatten().for_each(|boxes| boxes[0] = super::super::tests::ATTACK);
        }
        assert!(street.until(|world| { world.player.energy < full }));
    }

    #[test]
    fn it_jumps_and_comes_down() {
        let mut street = street(400, Doing::Hop);
        let floor = 160 * ONE;
        assert!(street.world.others[0].unwrap().place[HEIGHT] < floor);
        assert!(street.until(|world| world.others[0].unwrap().doing != Doing::Hop));
        assert!(street.world.others[0].unwrap().place[HEIGHT] >= floor);
    }

    #[test]
    fn it_goes_around_the_player_as_its_own_lists_say() {
        let mut street = Street::new();
        street.rules.circles[1].next = [8; 8];
        let enemy = Enemy { kind: KIND, doing: Doing::Surround, ..super::super::tests::enemy(230) };
        street.world.others[0] = Some(enemy);
        // The others would hit who is so near.
        assert!(street.until(|world| world.others[0].unwrap().doing != Doing::Surround));
        assert_eq!(street.doing(0), Some(Doing::Circle));
        assert!(street.count(AXE) > 0);
    }
}
