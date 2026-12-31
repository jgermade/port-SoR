//! What stands in the street of the fourth round, which is a bridge, and in the ship of the fifth, until somebody hits it.

use super::{
    Doing, Enemy, HEIGHT, Rules, Scene, Touch, Who, X, set_whole,
    thing::{PIECES, free},
    whole,
};
use crate::orders::noise;

/// A cone.
pub const CONE: u8 = 0x1B;
/// A post with stripes.
pub const POST: u8 = 0x1C;
/// A barrier, which breaks in two. What flies away from above is of this kind too.
pub const BARRIER: u8 = 0x1D;
/// A vent of the ship.
pub const VENT: u8 = 0x1F;

/// The table of animations of each kind.
pub(super) const ANIMATIONS: [(u8, u32); 4] =
    [(CONE, 0x6_DB60), (POST, 0x6_DB94), (BARRIER, 0x6_DBC8), (VENT, 0x6_DEBE)];
/// Where all of them are on the floor.
const FLOOR: i16 = 160;

/// Whether a kind is one of these.
pub fn is_here(kind: u8) -> bool {
    matches!(kind, CONE | POST | BARRIER | VENT)
}

/// What the values of the program are for each kind.
pub(super) const OWN: &[(u8, Doing)] = &[(0, Doing::Appear), (1, Doing::Lie), (2, Doing::Drop)];

impl Enemy {
    /// What it does in a step. Says whether it is still there.
    pub(super) fn act_on_bridge(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const PIECE: u8 = 4;
        match self.doing {
            Doing::Appear => {
                self.no_shadow = true;
                self.show(rules, 0);
                self.doing = Doing::Lie;
                if self.part != 0 {
                    (self.animation, self.doing) = (self.part, Doing::Drop);
                } else {
                    self.solid = matches!(self.kind, BARRIER | VENT);
                    self.in_front |= self.kind == VENT;
                    set_whole(&mut self.place[HEIGHT], FLOOR);
                }
            }
            Doing::Lie => match self.touch(rules, scene) {
                Touch::Near => self.forget_toucher(scene),
                Touch::Struck | Touch::Thrown(true) => {
                    self.solid = false;
                    let (sound, along, up) = match self.kind {
                        CONE => (noise::CONE_OF_BRIDGE, 5, -6),
                        POST => (noise::POST, 5, -6),
                        VENT => (noise::CONE, 6, -7),
                        _ => (noise::CONE, 4, -4),
                    };
                    scene.orders.ask(sound);
                    self.leave(scene);
                    let left = self.is_hit_to_left(scene);
                    let side = |speed: i16| if left { -speed } else { speed };
                    set_whole(&mut self.speed[X], side(along));
                    set_whole(&mut self.speed[HEIGHT], up);
                    self.doing = Doing::Drop;
                    self.show(
                        rules,
                        if left || matches!(self.kind, BARRIER | VENT) { 2 } else { 4 },
                    );
                    if self.kind == VENT {
                        (self.animated, self.blinks.1) = (true, 24);
                    }
                    if self.kind != BARRIER {
                        return !self.is_left_behind(scene);
                    }
                    if let Some(free) = free(scene.others, Some(scene.index), PIECES) {
                        let mut place = self.place.map(|at| i32::from(whole(at)) << 16);
                        set_whole(&mut place[HEIGHT], whole(self.place[HEIGHT]) - 0x20);
                        let mut piece =
                            Self { part: PIECE, place, ..Self::new(BARRIER, Doing::Appear) };
                        set_whole(&mut piece.speed[X], side(5));
                        set_whole(&mut piece.speed[HEIGHT], -6);
                        scene.others[free] = Some(piece);
                    }
                }
                _ => {}
            },
            _ => {
                if !self.bounce_away(scene) {
                    return false;
                }
            }
        }
        !self.is_left_behind(scene)
    }

    /// Whether what has just hit it looks to the left.
    pub(super) fn is_hit_to_left(&self, scene: &mut Scene) -> bool {
        match self.toucher {
            Some(Who::Other(slot)) => {
                scene.others[usize::from(slot)].is_some_and(|by| by.animation & 2 != 0)
            }
            who => scene.fighter(who).animation & 2 != 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::thing::tests::{HIT, NOTHING, Street};
    use super::*;
    use alloc::{vec, vec::Vec};

    /// Somebody hits it from the left. Which pieces there are after that, and which way they go.
    fn hit(kind: u8) -> (bool, Vec<bool>, u8) {
        let mut street = Street::new();
        street.put(41, kind, 215);
        (0..3).for_each(|_| street.step(NOTHING));
        let solid = street.world.others[41].unwrap().solid;
        street.step(HIT);
        assert!(street.until(|world| world.others[41].is_none_or(|it| it.doing == Doing::Drop)));
        street.step(NOTHING);
        let pieces = street.world.others.iter().flatten().filter(|other| other.kind == kind);
        let right = pieces.map(|piece| !piece.solid && piece.speed[X] > 0).collect();
        let heard = [noise::CONE_OF_BRIDGE, noise::POST, noise::CONE];
        let sound = street.world.orders.iter().find(|sound| heard.contains(sound));
        assert!(street.until(|world| world.others.iter().flatten().all(|it| it.kind != kind)));
        (solid, right, sound.unwrap_or_default())
    }

    #[test]
    fn they_fly_away_when_somebody_hits_them() {
        assert_eq!(hit(CONE), (false, vec![true], noise::CONE_OF_BRIDGE));
        assert_eq!(hit(POST), (false, vec![true], noise::POST));
        // Only this one is in the way, and it breaks in two.
        assert_eq!(hit(BARRIER), (true, vec![true; 2], noise::CONE));
    }
}
