//! What the sixth round, which is a factory, has besides those who fight: boxes that can be broken, and presses that fall
//! on whoever goes below them.

use super::{
    DEPTH, Doing, Enemy, HEIGHT, Rules, Scene, Touch, Who, X, set_whole,
    thing::{ANY, SIGNS, free, shift},
    whole,
};
use crate::{DataError, orders::noise, rom::Rom};

/// A box. Its pieces are of this kind too.
pub const BOX: u8 = 0x41;
/// A press. [`Enemy::behavior`] is its number, which says which lamp it has.
pub const PRESS: u8 = 0x42;
/// A piece of what holds a press, which is seen when it goes down.
pub const ROD: u8 = 0x43;

/// The table of animations of each kind.
pub(super) const ANIMATIONS: [(u8, u32); 3] = [(BOX, 0x6_E46C), (PRESS, 0x6_E4A0), (ROD, 0x6_E4A0)];
/// The pieces of a box: where they are along, and then the speed along and up, one byte, and which of those places.
const PART_PLACES: u32 = 0x79FA;
const PARTS: u32 = PART_PLACES + 4;
const PART: u32 = 10;
/// How far a press falls for each of its rods to appear.
const ROD_HEIGHTS: u32 = 0x7BC4;
/// Where the boxes are on the floor, where the presses wait, and where they stop.
const FLOOR: i16 = 160;
const UP: i16 = 0x40;
/// Steps that a lamp blinks before the press falls, and one more.
const BLINKS: u8 = 11;

/// What the ROM says about them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Tables {
    /// Speed along and up, what the piece has of it, and place along.
    pub parts: [([i32; 2], u8, i16); 8],
    pub rods: [i16; 5],
}

impl Tables {
    pub fn read(rom: &Rom) -> Result<Self, DataError> {
        let byte = |address| rom.u8(address).ok_or(DataError { address });
        let long = |address| rom.u32(address).ok_or(DataError { address });
        let mut all = Self::default();
        for (i, part) in (0..).zip(&mut all.parts) {
            let at = PARTS + PART * i;
            let place = byte(PART_PLACES + u32::from(byte(at + 9)?))?;
            *part = ([long(at)? as i32, long(at + 4)? as i32], byte(at + 8)?, place.into());
        }
        for (at, height) in (ROD_HEIGHTS..).step_by(2).zip(&mut all.rods) {
            *height = rom.u16(at).ok_or(DataError { address: at })? as i16;
        }
        Ok(all)
    }
}

/// Whether a kind is one of these.
pub fn is_here(kind: u8) -> bool {
    matches!(kind, BOX | PRESS | ROD)
}

/// What the values of the program are for each kind.
pub(super) fn own(kind: u8) -> &'static [(u8, Doing)] {
    use Doing::*;
    match kind {
        BOX => &[(0, Appear), (1, Lie), (2, Break), (3, Drop)],
        PRESS => &[
            (0, Appear),
            (1, Lie),
            // Its lamp blinks.
            (2, Blink),
            (3, Drop),
            (4, Bounce),
            // Below, going up, and above.
            (5, Rest),
            (6, RollUp),
            (7, Pause),
            (8, Open),
        ],
        ROD => &[(0, Appear), (1, Lie)],
        _ => &[],
    }
}

impl Enemy {
    /// What it does in a step. Says whether it is still there.
    pub(super) fn act_in_factory(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        match self.kind {
            BOX => self.box_part(rules, scene) && !self.is_left_behind(scene),
            PRESS => {
                if scene.police.is_none() {
                    self.press(rules, scene);
                }
                true
            }
            _ => self.rod(rules, scene),
        }
    }

    fn box_part(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const PIECE: u8 = 2;
        match self.doing {
            Doing::Appear => {
                self.no_shadow = true;
                self.show(rules, 0);
                self.doing = Doing::Lie;
                if self.part != 0 {
                    (self.animation, self.doing) = (PIECE, Doing::Drop);
                } else {
                    self.solid = true;
                    set_whole(&mut self.place[HEIGHT], FLOOR);
                }
            }
            Doing::Lie => match self.touch(rules, scene) {
                Touch::Struck | Touch::Thrown(true) => self.be_opened(rules, scene),
                Touch::Near => self.forget_toucher(scene),
                _ => {}
            },
            Doing::Drop => return self.fall_as_piece(scene),
            _ => {
                self.blinks.1 = self.blinks.1.wrapping_sub(1);
                return self.blinks.1 != 0;
            }
        }
        true
    }

    fn be_opened(&mut self, rules: &Rules, scene: &mut Scene) {
        self.solid = false;
        scene.orders.ask(noise::BOX);
        self.leave(scene);
        (self.blinks.1, self.animated, self.doing) = (20, true, Doing::Break);
        let mut place = self.place.map(|at| i32::from(whole(at)) << 16);
        shift(&mut place[X], -16);
        shift(&mut place[DEPTH], 8);
        for ([along, up], part, x) in rules.factory.parts {
            let Some(free) = free(scene.others, Some(scene.index), SIGNS) else {
                return self.forget_toucher(scene);
            };
            shift(&mut place[HEIGHT], -8);
            let mut piece = Self {
                part,
                animated: true,
                speed: [along, 0, up],
                place,
                ..Self::new(BOX, Doing::Appear)
            };
            shift(&mut piece.place[X], x);
            scene.others[free] = Some(piece);
        }
    }

    fn press(&mut self, rules: &Rules, scene: &mut Scene) {
        const STRENGTH: u8 = 20;
        const WAIT: u8 = 50;
        const TIMES: u8 = 4;
        let below = |press: &Self| whole(press.place[HEIGHT]) as u16 >= FLOOR as u16;
        match self.doing {
            Doing::Appear => {
                set_whole(&mut self.place[HEIGHT], UP);
                (self.strength, self.no_shadow) = (STRENGTH, true);
                self.show(rules, 0);
                self.doing = Doing::Lie;
            }
            Doing::Lie => {
                const BEFORE: i16 = 0x30;
                const WIDTH: u16 = 0x90;
                let first = (whole(self.place[X]) - BEFORE) as u16;
                let is_below = |seat| {
                    let x = whole(scene.see_fighter(seat).place[X]) as u16;
                    first < x && x <= first.wrapping_add(WIDTH)
                };
                if is_below(0) || is_below(1) {
                    (self.doing, self.second_timer) = (Doing::Blink, BLINKS);
                }
            }
            Doing::Blink => {
                self.second_timer = self.second_timer.wrapping_sub(1);
                if self.second_timer != 0 {
                    self.part ^= 1;
                    return;
                }
                (self.doing, self.puffs) = (Doing::Drop, 0);
                set_whole(&mut self.speed[HEIGHT], 2);
                self.be_thrown(scene);
            }
            Doing::Drop => {
                // It has two boxes to hit, one after the other.
                for boxes in [0xF4, 0xEA] {
                    self.boxes[0] = boxes;
                    match self.touch(rules, scene) {
                        Touch::Near => self.forget_toucher(scene),
                        Touch::Hits => scene.fighter(self.toucher).message = 1,
                        _ => {}
                    }
                }
                self.boxes[0] = 0xE9;
                self.speed[HEIGHT] = self.speed[HEIGHT].wrapping_add(0x8000);
                self.advance_all();
                let next = rules.factory.rods.get(usize::from(self.puffs));
                if next.is_some_and(|next| (*next as u16) < whole(self.place[HEIGHT]) as u16) {
                    self.puffs += 1;
                    if let Some(free) = free(scene.others, Some(scene.index), ANY.rev()) {
                        scene.others[free] = Some(Self {
                            holder: Some(Who::Other(scene.index)),
                            place: self.place.map(|at| i32::from(whole(at)) << 16),
                            ..Self::new(ROD, Doing::Appear)
                        });
                    }
                }
                if below(self) {
                    self.speed[HEIGHT] = -3 << 16;
                    (self.done, self.doing) = (0, Doing::Bounce);
                    // It is not heard if the picture is still shaking.
                    if !(scene.stage.shakes || scene.stage.shaken) {
                        Self::shake_street(scene);
                    }
                    self.stop_being_thrown(scene);
                }
            }
            Doing::Bounce => {
                self.speed[HEIGHT] = self.speed[HEIGHT].wrapping_add(0x4000);
                self.advance_all();
                if !below(self) {
                    return;
                }
                if self.done == 0 {
                    scene.orders.ask(noise::PRESS);
                }
                self.speed[HEIGHT] = self.speed[HEIGHT].wrapping_neg();
                self.done += 1;
                if self.done >= TIMES {
                    (self.timer, self.doing) = (WAIT, Doing::Rest);
                }
            }
            Doing::RollUp => {
                self.advance_all();
                if (whole(self.place[HEIGHT]) as u16) < UP as u16 {
                    (self.timer, self.doing) = (WAIT, Doing::Pause);
                    set_whole(&mut self.place[HEIGHT], UP);
                }
            }
            Doing::Rest | Doing::Pause => {
                self.timer = self.timer.wrapping_sub(1);
                if self.timer == 0 {
                    self.speed[HEIGHT] = -2 << 16;
                    self.doing =
                        if self.doing == Doing::Rest { Doing::RollUp } else { Doing::Open };
                }
            }
            _ => self.doing = Doing::Lie,
        }
    }

    fn rod(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const LENGTH: i16 = 0x1B;
        const NEAR: i16 = 0x18;
        let height = whole(self.place[HEIGHT]);
        if self.doing == Doing::Appear {
            set_whole(&mut self.place[HEIGHT], height - LENGTH);
            self.no_shadow = true;
            self.show(rules, 2);
            self.doing = Doing::Lie;
        }
        let Some(Who::Other(slot)) = self.holder else { return false };
        let Some(press) = &scene.others[usize::from(slot)] else { return false };
        match press.doing {
            Doing::Pause | Doing::Open => false,
            Doing::RollUp => {
                let height = whole(self.place[HEIGHT]) + NEAR;
                (height as u16) < whole(press.place[HEIGHT]) as u16
            }
            _ => true,
        }
    }

    /// If the lamp of a press has just changed, the number of the press and whether it is lit.
    pub(crate) fn lamp_of_press(&self) -> Option<(u8, bool)> {
        let blinks = self.kind == PRESS && self.doing == Doing::Blink;
        (blinks && self.second_timer < BLINKS).then_some((self.behavior, self.part != 0))
    }
}

#[cfg(test)]
mod tests {
    use super::super::thing::tests::{HIT, NOTHING, Street};
    use super::*;
    use crate::{enemy::Rules, player::ONE};
    use alloc::vec::Vec;

    fn of(street: &Street, kind: u8) -> Vec<Enemy> {
        street.world.others.iter().flatten().filter(|other| other.kind == kind).copied().collect()
    }

    fn part_rules(rules: &mut Rules) {
        for (i, part) in (0..).zip(&mut rules.factory.parts) {
            *part = ([(i - 4) * ONE, -4 * ONE], i as u8 + 1, 4 * i as i16);
        }
        rules.factory.rods = [0x50, 0x60, 0x70, 0x80, 0x90];
    }

    #[test]
    fn a_box_is_in_the_way_until_it_breaks() {
        let mut street = Street::new();
        part_rules(&mut street.rules);
        street.put(20, BOX, 215);
        (0..3).for_each(|_| street.step(NOTHING));
        assert!(of(&street, BOX)[0].solid);
        street.step(HIT);
        assert!(street.until(|world| world.others[20].is_some_and(|it| it.doing == Doing::Break)));
        assert!(street.world.orders.iter().any(|sound| sound == noise::BOX));
        let all = of(&street, BOX);
        assert_eq!((all.len(), all.iter().filter(|it| it.solid).count()), (9, 0));
        let heights: Vec<_> = all[1..].iter().map(|piece| whole(piece.place[HEIGHT])).collect();
        assert!(heights.is_sorted_by(|a, b| a > b), "{heights:?}");
    }

    #[test]
    fn a_press_falls_on_whoever_is_below() {
        let mut street = Street::new();
        part_rules(&mut street.rules);
        street.put(4, PRESS, 400);
        (0..50).for_each(|_| street.step(NOTHING));
        let press = |street: &Street| of(street, PRESS)[0];
        assert_eq!((press(&street).doing, press(&street).lamp_of_press()), (Doing::Lie, None));
        assert_eq!(whole(press(&street).place[HEIGHT]), UP);

        // Its lamp blinks before it falls.
        street.world.player.place[X] = 390 * ONE;
        let mut lamps = Vec::new();
        let falls = (0..200).any(|_| {
            street.step(NOTHING);
            lamps.extend(press(&street).lamp_of_press());
            press(&street).doing == Doing::Drop
        });
        assert!(falls);
        assert_eq!(lamps.len(), 10);
        assert!(lamps.iter().zip(0..).all(|((_, lit), i)| *lit == (i % 2 == 0)));

        // It shakes the street, bounces, and goes up with all its rods.
        assert!(street.until(|world| world.stage.shaken));
        assert!(street.world.orders.iter().any(|sound| sound == noise::CRASH));
        assert!(street.until(|world| world.orders.iter().any(|sound| sound == noise::PRESS)));
        assert_eq!(of(&street, ROD).len(), 5);
        street.world.player.place[X] = 200 * ONE;
        assert!(
            street.until(|world| {
                world.others[4].is_some_and(|press| press.doing == Doing::Pause)
            })
        );
        street.step(NOTHING);
        assert_eq!(of(&street, ROD).len(), 0);
        assert!(street.until(|world| world.others[4].is_some_and(|it| it.doing == Doing::Lie)));
    }

    #[test]
    fn it_is_not_heard_while_the_picture_shakes() {
        let mut street = Street::new();
        street.put(4, PRESS, 200);
        street.world.stage.shakes = true;
        assert!(street.until(|world| world.others[4].is_some_and(|it| it.doing == Doing::Bounce)));
        assert!(!street.world.stage.shaken);
        assert!(street.world.orders.iter().all(|sound| sound != noise::CRASH));
    }
}
