//! A step of the first game: the player, and then the enemies.
//!
//! The program waits for the picture between both parts. Each object finds what the objects before it have just done.

use crate::{
    enemy::{self, Doing, Enemy, Scene},
    player::{Around, Fighter, Pad, Rules, Slot},
};

/// How many objects there are, without the players.
pub const OBJECTS: usize = 66;

/// All that acts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct World {
    /// The player.
    pub player: Fighter,
    /// The enemies, in the order in which they act.
    pub others: [Option<Enemy>; OBJECTS],
    /// Those that fly and hit the others.
    pub thrown: [Option<Slot>; 5],
    /// What the random numbers come from.
    pub random: u32,
}

impl World {
    /// The first part.
    pub fn move_player(&mut self, rules: &Rules, pad: Pad, around: &Around) {
        self.player.step(rules, pad, around, &mut self.others);
    }

    /// The second part: all the enemies.
    pub fn move_enemies(&mut self, players: &Rules, rules: &enemy::Rules, around: &Around) {
        for index in 0..OBJECTS {
            self.act(index, players, rules, around);
        }
        self.draw(rules, around.camera);
    }

    /// What an object does in the second part.
    pub fn act(&mut self, index: usize, players: &Rules, rules: &enemy::Rules, around: &Around) {
        let Some(mut enemy) = self.others[index].take() else { return };
        let mut scene = Scene {
            around,
            player: &mut self.player,
            number: players.number(),
            others: &mut self.others,
            index: index as Slot,
            thrown: &mut self.thrown,
            random: &mut self.random,
        };
        if enemy.act(rules, &mut scene) {
            self.others[index] = Some(enemy);
        }
    }

    /// The end of the second part: the frames of the enemies advance when they are drawn.
    pub fn draw(&mut self, rules: &enemy::Rules, camera: [i16; 2]) {
        for slot in &mut self.others {
            *slot = slot.take().and_then(|mut enemy| {
                let stays = enemy.doing == Doing::Foreign || enemy.draw(rules, camera);
                stays.then_some(enemy)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ground::{Floor, Ground},
        player::{
            Contact, ENERGY, State, button,
            tests::{around, fighter, rules},
        },
    };

    const NOTHING: Pad = Pad { held: 0, pressed: 0 };

    /// The player is at 100, and looks to the right.
    fn world(enemies: &[i32]) -> World {
        let mut others = [None; OBJECTS];
        for (other, x) in others.iter_mut().zip(enemies) {
            *other = Some(enemy::tests::enemy(*x));
        }
        World { player: fighter(), others, thrown: [None; 5], random: 1 }
    }

    fn step(world: &mut World, pad: Pad) {
        let ground = Ground::flat(Floor::Still, 160);
        let (players, around) = (rules(0), around(&ground));
        world.move_player(&players, pad, &around);
        world.move_enemies(&players, &enemy::tests::rules(), &around);
    }

    /// Steps until something happens, and says whether it does.
    fn until(world: &mut World, happens: impl Fn(&World) -> bool) -> bool {
        (0..300).any(|_| {
            step(world, NOTHING);
            happens(world)
        })
    }

    fn doing(world: &World, index: usize) -> Option<Doing> {
        world.others[index].map(|enemy| enemy.doing)
    }

    #[test]
    fn an_enemy_comes_and_knocks_the_player_down() {
        let mut world = world(&[300]);
        assert!(until(&mut world, |world| doing(world, 0) == Some(Doing::Hit)));
        assert!(until(&mut world, |world| world.player.contact == Contact::Hit));
        assert!(until(&mut world, |world| world.player.state == State::Knocked));
        assert_eq!((world.player.energy, world.player.left), (ENERGY - 8, false));
        assert!(until(&mut world, |world| world.player.state == State::Lie));
        assert!(until(&mut world, |world| world.player.state == State::Risen));
        assert!(world.player.safe.is_some());
    }

    #[test]
    fn a_player_without_energy_dies() {
        let mut world = world(&[]);
        world.player.energy = 0;
        assert!(until(&mut world, |world| world.player.is_lost()));
    }

    #[test]
    fn an_enemy_without_energy_falls_blinks_and_goes() {
        let mut world = world(&[200]);
        let enemy = world.others[0].as_mut().unwrap();
        (enemy.doing, enemy.energy) = (Doing::Down, -1);
        assert!(until(&mut world, |world| doing(world, 0) == Some(Doing::Die)));
        assert!(until(&mut world, |world| world.others[0].is_some_and(|enemy| !enemy.visible)));
        assert!(until(&mut world, |world| world.others[0].is_none()));
    }

    /// The player holds the first enemy, face to face. The rules that are made up do not say it to the enemy.
    fn holding(enemies: &[i32]) -> World {
        let mut world = world(enemies);
        let enemy = world.others[0].as_mut().unwrap();
        (enemy.doing, enemy.animation) = (Doing::Held, 2);
        enemy.toucher = Some(enemy::Who::Player);
        (world.player.contact, world.player.other) = (Contact::Touching, Some(0));
        let ground = Ground::flat(Floor::Still, 160);
        world.move_player(&rules(0), NOTHING, &around(&ground));
        world
    }

    #[test]
    fn holds_and_throws_an_enemy_which_hits_another_one() {
        let mut world = holding(&[120, 60]);
        assert_eq!((world.player.state, world.player.held), (State::Hold, Some(0)));
        let ground = Ground::flat(Floor::Still, 160);
        let (players, around) = (rules(0), around(&ground));
        let away = Pad { held: button::B | button::LEFT, pressed: button::B };
        world.move_player(&players, away, &around);
        assert_eq!((world.player.state, world.player.left), (State::Throw, true));
        // What the ROM says that this state tells the enemy.
        world.player.message = 5;
        world.act(0, &players, &enemy::tests::rules(), &around);
        assert_eq!((doing(&world, 0), world.thrown[0]), (Some(Doing::Down), Some(0)));
        assert!(world.others[0].unwrap().energy < 10);
        assert!(until(&mut world, |world| world.thrown == [None; 5]));
    }

    #[test]
    fn walking_away_lets_the_enemy_go() {
        let mut world = holding(&[120]);
        let ground = Ground::flat(Floor::Still, 160);
        let away = Pad { held: button::LEFT, pressed: 0 };
        for _ in 0..3 {
            world.move_player(&rules(0), away, &around(&ground));
            assert_eq!((world.player.state, world.player.held), (State::Hold, Some(0)));
        }
        world.move_player(&rules(0), away, &around(&ground));
        assert_eq!((world.player.state, world.player.held), (State::Stand, None));
    }
}
