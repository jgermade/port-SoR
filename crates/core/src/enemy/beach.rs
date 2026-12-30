//! What there is in the third round besides those who fight: a beach, at night.

use super::{
    DEPTH, Doing, Enemy, HEIGHT, Rules, Scene, Touch, Who, X, random, set_whole,
    thing::{ANY, PIECES, free},
    whole,
};
use crate::{
    DataError,
    ground::Floor,
    orders::noise,
    rom::Rom,
    stage::{RAIN_SHADES, flag},
};

/// It walks along the edge of the water, or flees from the waves.
pub const CRAB: u8 = 0x16;
/// Rain before the city, which also changes one color. Its drops are of this kind too.
pub const RAIN: u8 = 0x17;
/// They can be broken, and the pieces are of this kind too.
pub const TYRES: u8 = 0x18;
/// Something at the back, which changes when the one of the end of the round comes.
pub const GATE: u8 = 0x4E;

/// The table of animations of each kind.
pub(super) const ANIMATIONS: [(u8, u32); 4] =
    [(CRAB, 0x6_D5D2), (RAIN, 0x6_D5EE), (TYRES, 0x6_D628), (GATE, 0x6_D672)];
/// How fast a crab goes, in 1/65536 of a pixel.
const PACES: u32 = 0x727A;
/// Where the drops are in the picture: along, across and up.
const DROPS: u32 = 0x702C;
/// How fast each tyre flies, for each side, and up.
const TYRES_ALONG: u32 = 0x71C4;
const TYRES_UP: u32 = 0x71D4;
/// Where all of them are on the floor.
const FLOOR: i16 = 160;
/// The wave that makes some crabs flee.
const HIGH: u8 = 1;

/// What the ROM says about them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Tables {
    pub paces: [i16; 8],
    pub drops: [[i16; 3]; 7],
    /// To the left, to the right and up.
    pub tyres: [[i16; 3]; 4],
}

impl Tables {
    pub fn read(rom: &Rom) -> Result<Self, DataError> {
        let word = |address| rom.u16(address).map(|word| word as i16).ok_or(DataError { address });
        let mut all = Self::default();
        for (at, pace) in (PACES..).step_by(2).zip(&mut all.paces) {
            *pace = word(at)?;
        }
        for (at, place) in (DROPS..).step_by(2).zip(all.drops.as_flattened_mut()) {
            *place = word(at)?;
        }
        for (i, tyre) in (0..).zip(&mut all.tyres) {
            let along = TYRES_ALONG + 4 * i;
            *tyre = [word(along)?, word(along + 2)?, word(TYRES_UP + 2 * i)?];
        }
        Ok(all)
    }
}

/// Whether a kind is one of these.
pub fn is_here(kind: u8) -> bool {
    matches!(kind, CRAB | RAIN | TYRES | GATE)
}

/// What the values of the program are for each kind.
pub(super) fn own(kind: u8) -> &'static [(u8, Doing)] {
    use Doing::*;
    match kind {
        CRAB => &[
            (0, Appear),
            (1, Lie),
            (2, Slide),
            (3, Wander),
            (4, Wait),
            (5, Pause),
            (6, Retreat),
            (7, Rest),
            (8, ComeBack),
        ],
        RAIN => &[(0, Appear), (1, Burst), (2, Rest), (3, Drop)],
        TYRES => &[(0, Appear), (1, Lie), (2, Drop)],
        GATE => &[(0, Appear), (1, Lie)],
        _ => &[],
    }
}

impl Enemy {
    /// What it does in a step. Says whether it is still there.
    pub(super) fn act_at_beach(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        match self.kind {
            CRAB => {
                self.behind = true;
                self.be_a_crab(rules, scene);
                !self.is_left_behind(scene)
            }
            RAIN => self.rain(rules, scene),
            TYRES => self.be_tyres(rules, scene) && !self.is_left_behind(scene),
            _ => {
                self.behind = true;
                if self.doing == Doing::Appear {
                    self.no_shadow = true;
                    set_whole(&mut self.place[HEIGHT], 0x60);
                    self.show(rules, 0);
                    self.doing = Doing::Lie;
                } else if scene.stage.flags & flag::LAST != 0 && scene.stage.named {
                    self.frame = 1;
                }
                true
            }
        }
    }

    fn be_a_crab(&mut self, rules: &Rules, scene: &mut Scene) {
        let paces = &rules.beach.paces;
        match self.doing {
            Doing::Appear => {
                self.no_shadow = true;
                set_whole(&mut self.place[HEIGHT], FLOOR);
                self.show(rules, 0);
                self.doing = Doing::from_code(CRAB, self.behavior.wrapping_add(1));
            }
            Doing::Slide => {
                if self.first(0) {
                    self.speed[X] = paces[usize::from(random(scene.random) & 7)].into();
                    self.animated = true;
                }
                self.advance_all();
            }
            Doing::Wander => {
                if self.first(0) {
                    self.timer = random(scene.random) as u8 & 0x1F;
                    self.speed[X] = paces[usize::from(self.timer & 7)].into();
                    self.animated = true;
                }
                if self.goes_on_waiting() {
                    self.advance_all();
                } else {
                    (self.timer, self.doing, self.animated) = (16, Doing::Pause, false);
                }
            }
            Doing::Pause => {
                if !self.goes_on_waiting() {
                    self.go(Doing::Wander);
                }
            }
            Doing::Wait => {
                if scene.stage.wave == HIGH {
                    self.speed[DEPTH] = -4 << 16;
                    (self.doing, self.animated) = (Doing::Retreat, true);
                }
            }
            Doing::Retreat => {
                self.speed[DEPTH] += 0x1000;
                self.advance_all();
                if (whole(self.place[DEPTH]) as u16) < 0x30 {
                    (self.doing, self.timer, self.animated) = (Doing::Rest, 10, false);
                }
            }
            Doing::Rest => {
                if !self.goes_on_waiting() {
                    self.speed[DEPTH] = 0x1_8000;
                    (self.doing, self.animated) = (Doing::ComeBack, true);
                }
            }
            Doing::ComeBack => {
                self.advance_all();
                if whole(self.place[DEPTH]) as u16 >= 0x58 {
                    (self.doing, self.animated) = (Doing::Wait, false);
                }
            }
            _ => {}
        }
    }

    /// Counts a step of [`Enemy::timer`].
    pub(super) fn goes_on_waiting(&mut self) -> bool {
        self.timer = self.timer.wrapping_sub(1);
        self.timer != 0
    }

    /// It rains for a while when the picture gets there, before everything else.
    fn rain(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const WIDTH: i16 = 320;
        const TIMES: u8 = 5;
        const STEPS: u8 = 8;
        let is_drop = self.part != 0;
        if scene.police.is_some() {
            scene.stage.shade = Some(RAIN_SHADES - 1);
            return false;
        }
        match self.doing {
            Doing::Appear => {
                self.visible = is_drop;
                // The program looks at where the picture was in the step before.
                let edge = (self.pace as i16).wrapping_add(WIDTH);
                self.pace = scene.around.camera[0] as u16;
                if !is_drop && (edge as u16) < whole(self.place[X]) as u16 {
                    return true;
                }
                (self.visible, self.pace) = (true, 0);
                (self.on_screen, self.animated, self.stays) = (true, true, true);
                self.no_shadow = true;
                self.show(rules, 0);
                if is_drop {
                    set_whole(&mut self.speed[X], -4);
                    set_whole(&mut self.speed[HEIGHT], 8);
                    self.doing = Doing::Drop;
                } else {
                    scene.stage.rain = (0, 0);
                    (self.second_timer, self.doing) = (TIMES, Doing::Burst);
                }
            }
            Doing::Burst => {
                scene.stage.flash();
                for place in rules.beach.drops {
                    let free = free(scene.others, Some(scene.index), PIECES)
                        .or_else(|| free(scene.others, Some(scene.index), ANY.rev()));
                    let Some(free) = free else { break };
                    let place = place.map(|at| i32::from(at) << 16);
                    let drop = Self { part: 1, place, ..Self::new(RAIN, Doing::Appear) };
                    scene.others[free] = Some(drop);
                }
                (self.timer, self.doing) = (STEPS, Doing::Rest);
            }
            Doing::Rest => {
                scene.stage.flash();
                if self.goes_on_waiting() {
                    return true;
                }
                self.second_timer -= 1;
                if self.second_timer == 0 {
                    scene.stage.shade = Some(RAIN_SHADES - 1);
                    return false;
                }
                self.doing = Doing::Burst;
            }
            _ => {
                if whole(self.place[HEIGHT]) as u16 >= FLOOR as u16 {
                    return false;
                }
                self.advance_all();
            }
        }
        true
    }

    fn be_tyres(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const TOP: i16 = 0x24;
        const APART: i32 = 12;
        match self.doing {
            Doing::Appear if self.part != 0 => {
                self.no_shadow = true;
                self.show(rules, 2);
                self.doing = Doing::Drop;
            }
            Doing::Appear => {
                (self.no_shadow, self.solid) = (true, true);
                set_whole(&mut self.place[HEIGHT], FLOOR);
                self.show(rules, 0);
                self.doing = Doing::Lie;
            }
            Doing::Lie => match self.touch(rules, scene) {
                Touch::Near => self.forget_toucher(scene),
                Touch::Struck | Touch::Thrown(true) => {
                    self.solid = false;
                    scene.orders.ask(noise::TYRE);
                    self.leave(scene);
                    let to_left = match self.toucher {
                        Some(Who::Other(slot)) => {
                            scene.others[usize::from(slot)].is_some_and(|by| by.left())
                        }
                        who => scene.fighter(who).animation & 2 != 0,
                    };
                    let mut place = self.place.map(|at| i32::from(whole(at)) << 16);
                    set_whole(&mut place[HEIGHT], whole(self.place[HEIGHT]) - TOP);
                    for [left, right, up] in rules.beach.tyres.into_iter().rev() {
                        let Some(free) = free(scene.others, Some(scene.index), PIECES) else {
                            break;
                        };
                        let mut tyre = Self { part: 1, place, ..Self::new(TYRES, Doing::Appear) };
                        set_whole(&mut tyre.speed[X], if to_left { left } else { right });
                        set_whole(&mut tyre.speed[HEIGHT], up);
                        scene.others[free] = Some(tyre);
                        place[HEIGHT] += APART << 16;
                    }
                    return false;
                }
                _ => {}
            },
            _ => {
                self.speed[HEIGHT] = self.speed[HEIGHT].wrapping_add(0x8800);
                self.advance_all();
                let (floor, level) = self.floor(scene.around, [0; 3]);
                if floor != Floor::Air {
                    set_whole(&mut self.place[HEIGHT], level as i16);
                    self.animated = true;
                    self.timer += 1;
                    if self.timer >= 2 {
                        return false;
                    }
                    self.speed[HEIGHT] = -self.speed[HEIGHT] >> 1;
                    scene.orders.ask(noise::TYRE);
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{super::thing::tests::Street, *};
    use crate::player::{ONE, Pad, button};

    const NOTHING: Pad = Pad { held: 0, pressed: 0 };

    fn street() -> Street {
        let mut street = Street::new();
        street.rules.beach = Tables {
            paces: [0x4000; 8],
            drops: [[10, 20, 30]; 7],
            tyres: [[-2, 2, -3], [-3, 3, -4], [-4, 4, -5], [-5, 5, -6]],
        };
        street
    }

    #[test]
    fn a_crab_flees_from_the_wave_and_comes_back() {
        let mut street = street();
        street.put(9, CRAB, 300);
        let crab = street.world.others[9].as_mut().unwrap();
        (crab.behavior, crab.place[DEPTH]) = (3, 0x58 * ONE);
        (0..20).for_each(|_| street.step(NOTHING));
        assert_eq!(street.doing(9), Some(Doing::Wait));
        street.world.stage.wave = HIGH;
        street.step(NOTHING);
        street.world.stage.wave = 0;
        assert_eq!(street.doing(9), Some(Doing::Retreat));
        assert!(street.until(|world| world.others[9].unwrap().doing == Doing::Rest));
        assert!(street.until(|world| world.others[9].unwrap().doing == Doing::Wait));
        assert!(whole(street.world.others[9].unwrap().place[DEPTH]) >= 0x58);
    }

    #[test]
    fn a_crab_walks_and_stops() {
        let mut street = street();
        street.put(9, CRAB, 300);
        street.world.others[9].as_mut().unwrap().behavior = 2;
        assert!(street.until(|world| world.others[9].unwrap().doing == Doing::Pause));
        let place = street.world.others[9].unwrap().place;
        assert!(street.until(|world| world.others[9].unwrap().doing == Doing::Wander));
        assert_eq!(street.world.others[9].unwrap().place, place);
    }

    #[test]
    fn it_rains_when_the_picture_gets_there() {
        let mut street = street();
        // The picture ends at 448.
        street.put(9, RAIN, 449);
        (0..5).for_each(|_| street.step(NOTHING));
        assert_eq!((street.count(RAIN), street.world.stage.shade), (1, None));
        street.world.others[9].as_mut().unwrap().place[X] = 448 * ONE;
        (0..2).for_each(|_| street.step(NOTHING));
        assert_eq!((street.count(RAIN), street.world.stage.shade), (8, Some(1)));
        assert!(street.until(|world| world.others[9].is_none()));
        assert_eq!(street.world.stage.shade, Some(RAIN_SHADES - 1));
        assert!(street.until(|world| world.others.iter().flatten().all(|it| it.kind != RAIN)));
    }

    #[test]
    fn tyres_fly_away_from_the_player() {
        let mut street = street();
        street.put(6, TYRES, 230);
        street.step(NOTHING);
        assert!(street.world.others[6].unwrap().solid);
        street.step(Pad { held: button::B, pressed: button::B });
        assert!(street.until(|world| world.others[6].is_none()));
        let tyres = || street.world.others.iter().flatten().filter(|it| it.kind == TYRES);
        assert_eq!(tyres().count(), 4);
        assert!(tyres().all(|tyre| tyre.speed[X] > 0 && tyre.part != 0));
        assert!(street.until(|world| world.others.iter().flatten().all(|it| it.kind != TYRES)));
    }

    #[test]
    fn the_gate_changes_when_the_boss_comes() {
        let mut street = street();
        street.put(9, GATE, 300);
        (0..3).for_each(|_| street.step(NOTHING));
        street.world.stage.named = true;
        street.step(NOTHING);
        assert_eq!(street.world.others[9].unwrap().frame, 0);
        street.world.stage.flags = flag::LAST;
        street.step(NOTHING);
        assert_eq!(street.world.others[9].unwrap().frame, 1);
    }
}
