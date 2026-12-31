//! The shutter of a shop, with an enemy behind it. When the player comes, its pieces go up one by one.
//!
//! The first object looks for the player and tells the enemy. [`Enemy::toucher`] is the enemy, and for the pieces, the
//! first object. [`Enemy::behavior`] is the number of the piece, and the last one is 0.

use super::{Doing, Enemy, HEIGHT, Rules, STAND, Scene, Who, X, set_whole, thing, whole};
use crate::{orders::noise, player::Slot};

/// The kind of these objects.
pub const KIND: u8 = 0x54;
/// Its animations.
pub(super) const ANIMATIONS: u32 = 0x2_6F7A;
/// Places for the enemies, where these ones are too.
pub(super) const PLACES: core::ops::Range<usize> = 0..32;
const PIECES: u8 = 5;
/// Bits of what they have done: the last piece is up, the player has come or the pieces go, and a piece goes up.
const ALL_UP: u8 = 1;
const GOES: u8 = 2;
const BEGUN: u8 = 3;

/// What the values of the program are.
pub(super) const DOINGS: &[(u8, Doing)] = &[
    (0, Doing::Appear),
    (1, Doing::Shut),
    (2, Doing::RollUp),
    (3, Doing::LookOut),
    (4, Doing::Open),
];

/// Puts a shutter before an enemy, who is not in the list.
pub(super) fn close(enemy: &Enemy, scene: &mut Scene) {
    if let Some(place) = thing::free(scene.others, Some(scene.index), PLACES) {
        let mut shutter = Enemy::new(KIND, Doing::Appear);
        for (ours, theirs) in shutter.place.iter_mut().zip(enemy.place) {
            set_whole(ours, whole(theirs));
        }
        set_whole(&mut shutter.place[super::DEPTH], whole(enemy.place[super::DEPTH]) + 1);
        shutter.toucher = Some(Who::Other(scene.index));
        scene.others[place] = Some(shutter);
    }
}

impl Enemy {
    /// Whom it tells something: the enemy, or the first object.
    fn owner<'a>(&self, scene: &'a mut Scene) -> Option<&'a mut Enemy> {
        match self.toucher {
            Some(Who::Other(slot)) => scene.others.get_mut(usize::from(slot))?.as_mut(),
            _ => None,
        }
    }

    /// What it does in a step. Says whether it is still there.
    pub(super) fn act_as_shutter(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        match self.doing {
            Doing::Appear => {
                (self.visible, self.stays, self.no_shadow) = (false, true, true);
                // It opens for the one who is near it, whoever the enemy goes to.
                self.choose_target(scene);
                self.put_pieces(scene);
            }
            Doing::Shut => {
                self.begin(rules, STAND, false);
                self.attributes = 0x6578;
                self.doing = Doing::RollUp;
            }
            Doing::LookOut => {
                let near = whole(self.place[X]) - 32 <= whole(scene.player.place[X]);
                if !self.has_done(GOES) && near {
                    self.done |= 1 << GOES;
                    if let Some(enemy) = self.owner(scene) {
                        enemy.visible = true;
                    }
                }
                if self.has_done(ALL_UP) {
                    if let Some(enemy) = self.owner(scene) {
                        enemy.done |= 1 << GOES;
                    }
                    return false;
                }
            }
            Doing::RollUp => return self.roll_up(scene),
            _ => {}
        }
        true
    }

    fn put_pieces(&mut self, scene: &mut Scene) {
        const HIGH: i16 = 16;
        let mut height = whole(self.place[HEIGHT]) - 18;
        for number in (0..PIECES).rev() {
            let Some(place) = thing::free(scene.others, Some(scene.index), PLACES) else { return };
            let mut piece = Enemy::new(KIND, Doing::Shut);
            for (ours, theirs) in piece.place.iter_mut().zip(self.place) {
                set_whole(ours, whole(theirs));
            }
            height -= HIGH;
            set_whole(&mut piece.place[HEIGHT], height);
            (piece.stays, piece.no_shadow) = (true, true);
            (piece.behavior, piece.toucher) = (number, Some(Who::Other(scene.index as Slot)));
            // The first ones go up for longer, but not the last one.
            piece.timer = if number == 0 { 64 } else { 16 * number };
            scene.others[place] = Some(piece);
        }
        self.go(Doing::LookOut);
    }

    fn roll_up(&mut self, scene: &mut Scene) -> bool {
        if !self.has_done(BEGUN) {
            if !self.owner(scene).is_some_and(|first| first.has_done(GOES)) {
                return true;
            }
            self.done |= 1 << BEGUN;
            scene.orders.ask(noise::SHUTTER);
            set_whole(&mut self.speed[HEIGHT], -1);
        }
        self.timer = self.timer.wrapping_sub(1);
        let last = self.behavior == 0;
        if self.timer == 0 {
            if last {
                if let Some(first) = self.owner(scene) {
                    first.done |= 1 << ALL_UP;
                }
                self.stays = false;
                self.go(Doing::Open);
            }
            return last;
        }
        if !last {
            self.behind = true;
            self.place[HEIGHT] += self.speed[HEIGHT];
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        enemy::{DEPTH, kind, tests::enemy},
        ground::{Floor, Ground},
        player::{
            ONE, Pad,
            tests::{around, fighter, rules},
        },
        world::World,
    };

    #[test]
    fn the_shutter_goes_up_when_the_player_comes_and_the_enemy_leaves_the_shop() {
        let mut world = World::new(fighter());
        let whipper = Enemy { kind: kind::WHIPPER, doing: Doing::BreakIn, ..enemy(290) };
        world.others[0] = Some(Enemy { visible: false, stays: true, no_shadow: true, ..whipper });
        let ground = Ground::flat(Floor::Still, 160);
        let step = |world: &mut World| {
            let (players, around) = (rules(0), around(&ground));
            world.move_player(&players, Pad { held: 0, pressed: 0 }, &around);
            world.move_enemies(&crate::enemy::tests::rules(), &around);
        };
        let pieces = |world: &World| {
            let all = world.others.iter().flatten();
            all.filter(|other| other.kind == KIND && other.visible).count()
        };
        for _ in 0..200 {
            step(&mut world);
        }
        assert_eq!(pieces(&world), 5);
        assert!(world.others[0].is_some_and(|enemy| enemy.doing == Doing::BreakIn));
        let place = world.others[0].unwrap().place;
        assert_eq!((place[X], place[DEPTH], place[HEIGHT]), (322 * ONE, 0, 142 * ONE));

        world.player.place[X] = 270 * ONE;
        let steps = (0..100).find(|_| {
            step(&mut world);
            world.others[0].is_some_and(|enemy| enemy.doing != Doing::BreakIn)
        });
        // The last piece stays where it was, and the first object is not there.
        assert!(steps.is_some_and(|steps| steps > 60));
        assert_eq!(pieces(&world), 1);
        let open = world.others.iter().flatten().filter(|other| other.doing == Doing::Open);
        assert_eq!(open.count(), 1);
        let enemy = world.others[0].unwrap();
        assert!(enemy.visible && !enemy.no_shadow && enemy.place[DEPTH] == 3 * ONE);
    }
}
