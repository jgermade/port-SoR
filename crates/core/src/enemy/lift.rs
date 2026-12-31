//! What the seventh round, which is a lift, has besides those who fight: the building that goes by behind it, what is in
//! front of it, and what makes it move for the first time.

use super::{DEPTH, Doing, Enemy, HEIGHT, Rules, Scene, X, set_whole, whole};
use crate::orders::noise;

/// What is in front of the lift.
pub const RAIL: u8 = 0x50;
/// A part of the building that goes down while the lift goes up.
pub const PASSING: u8 = 0x51;
/// The same, but it does not move.
pub const STILL: u8 = 0x52;
/// It cannot be seen, and makes the lift move for the first time.
pub const SWITCH: u8 = 0x53;
/// Those that there are at the start, in their order.
pub(crate) const ALL: [u8; 4] = [SWITCH, STILL, PASSING, RAIL];

/// The table of animations of each kind.
pub(super) const ANIMATIONS: [(u8, u32); 4] =
    [(RAIL, 0x6_E7EA), (PASSING, 0x6_E822), (STILL, 0x6_E84C), (SWITCH, 0x6_E84C)];
/// Where they are along and across the street, and their height.
const PLACES: [(u8, [i16; 3]); 3] =
    [(RAIL, [0x3B0, 0xF0, 0]), (PASSING, [0x300, 0, UP]), (STILL, [0x300, 1, UP])];
const UP: i16 = 0xA0;
/// It goes from here to the top again.
const BOTTOM: i16 = 0x160;

/// Whether a kind is one of these.
pub fn is_here(kind: u8) -> bool {
    matches!(kind, RAIL..=SWITCH)
}

/// What the values of the program are for each kind.
pub(super) fn own(kind: u8) -> &'static [(u8, Doing)] {
    use Doing::*;
    match kind {
        PASSING => &[(0, Appear), (1, Lie), (2, Drop)],
        RAIL..=SWITCH => &[(0, Appear), (1, Lie)],
        _ => &[],
    }
}

impl Enemy {
    /// What it does in a step. Says whether it is still there.
    pub(super) fn act_in_lift(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const WAIT: u8 = 8;
        const SPEED: i32 = 0x8_5E00;
        match (self.kind, self.doing) {
            (_, Doing::Appear) => {
                (self.stays, self.in_front, self.no_shadow) =
                    (self.kind != SWITCH, self.kind == RAIL, true);
                (self.visible, self.timer) =
                    if self.kind == SWITCH { (false, WAIT) } else { (true, 0) };
                if let Some((_, place)) = PLACES.iter().find(|(kind, _)| *kind == self.kind) {
                    for (part, value) in [X, DEPTH, HEIGHT].into_iter().zip(place) {
                        set_whole(&mut self.place[part], *value);
                    }
                }
                self.show(rules, 0);
                self.doing = Doing::Lie;
            }
            (SWITCH, _) => {
                self.timer = self.timer.wrapping_sub(1);
                scene.stage.goes_on |= self.timer == 0;
                return self.timer != 0;
            }
            (PASSING, Doing::Lie) if scene.stage.lift.moves => {
                self.doing = Doing::Drop;
                self.speed[HEIGHT] = SPEED;
                scene.orders.ask(noise::LIFT);
            }
            (PASSING, Doing::Drop) if scene.stage.lift.moves => {
                self.advance_all();
                if whole(self.place[HEIGHT]) as u16 >= BOTTOM as u16 {
                    set_whole(&mut self.place[HEIGHT], 0);
                }
            }
            (PASSING, Doing::Drop) => {
                self.doing = Doing::Lie;
                set_whole(&mut self.place[HEIGHT], UP);
                scene.orders.ask(noise::LIFT_STOPS);
            }
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::thing::tests::{NOTHING, Street};
    use super::*;

    fn street() -> Street {
        let mut street = Street::new();
        for (index, kind) in ALL.into_iter().enumerate() {
            street.put(index, kind, 0);
        }
        street.step(NOTHING);
        street
    }

    #[test]
    fn the_switch_moves_the_lift_once_and_goes_away() {
        let mut street = street();
        assert!(!street.world.others[0].unwrap().visible);
        for _ in 0..7 {
            street.step(NOTHING);
            assert!(!street.world.stage.goes_on);
        }
        street.step(NOTHING);
        assert!(street.world.stage.goes_on);
        assert_eq!(street.world.others[0], None);
        let rail = street.world.others[3].unwrap();
        assert!(rail.in_front && rail.stays);
        assert_eq!(rail.place.map(whole), [0x3B0, 0xF0, 0]);
    }

    #[test]
    fn the_building_goes_by_while_the_lift_moves() {
        let mut street = street();
        let height = |street: &Street| whole(street.world.others[2].unwrap().place[HEIGHT]);
        let heard = |street: &mut Street, sound| {
            core::mem::take(&mut street.world.orders).iter().any(|other| other == sound)
        };
        street.world.stage.lift.moves = true;
        street.step(NOTHING);
        assert!(heard(&mut street, noise::LIFT));
        let mut heights = alloc::vec::Vec::new();
        for _ in 0..100 {
            street.step(NOTHING);
            heights.push(height(&street));
        }
        assert_eq!(heights[0], 0xA8);
        assert!(heights.contains(&0) && heights.iter().all(|height| (0..BOTTOM).contains(height)));
        street.world.stage.lift.moves = false;
        street.step(NOTHING);
        assert!(heard(&mut street, noise::LIFT_STOPS));
        assert_eq!(height(&street), UP);
    }
}
