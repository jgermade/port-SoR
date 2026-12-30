//! A step of the first game: the player, and then the enemies.
//!
//! The program waits for the picture between both parts. Each object finds what the objects before it have just done.

use crate::{
    enemy::{self, Doing, Enemy, Scene, Who, thing},
    orders::Orders,
    player::{Around, Fighter, Pad, Rules, Slot, whole},
    police::Police,
    stage::Stage,
};

/// How many objects there are, without the players.
pub const OBJECTS: usize = 66;

/// Objects that are drawn in each strip of 4 pixels of depth, with the player, and how many strips there are. The frames
/// of the others wait.
pub(crate) const IN_ROW: usize = 15;
pub(crate) const ROWS: usize = 64;

/// The strip of a depth.
pub(crate) fn row_of(depth: i16) -> usize {
    depth.clamp(0, 0xF0) as usize / 4
}

/// What is drawn of an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Shown {
    pub frame: u8,
    pub behind: bool,
    /// The strip.
    pub row: usize,
}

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
    /// How the round goes.
    pub stage: Stage,
    /// The scene of the police, if it goes on here.
    pub police: Option<Police>,
    /// Which ones are drawn in this step, and in which strip. The program notes it when each one ends, and what others do
    /// to it later, or what is put in a place that has already passed, waits for the next step.
    listed: [Option<usize>; OBJECTS],
    /// The strip of the player, who can be moved later too.
    pub(crate) player_row: usize,
    /// What is drawn of each one, which advances just after that.
    pub(crate) frames: [Option<Shown>; OBJECTS],
    /// Whether the player is behind.
    pub(crate) player_behind: bool,
    /// What this step has asked the sound for. Who counts the steps takes it.
    pub orders: Orders,
}

impl World {
    /// A player alone.
    pub fn new(player: Fighter) -> Self {
        Self {
            player,
            others: [None; OBJECTS],
            thrown: [None; 5],
            random: 0,
            stage: Stage::default(),
            police: None,
            listed: [None; OBJECTS],
            player_row: 0,
            frames: [None; OBJECTS],
            player_behind: false,
            orders: Orders::default(),
        }
    }

    /// The first part.
    pub fn move_player(&mut self, rules: &Rules, pad: Pad, around: &Around) {
        self.player.step(rules, pad, around, &mut self.others);
        self.take_orders();
        self.cast_player_shadow();
    }

    /// Those of the player.
    pub(crate) fn take_orders(&mut self) {
        self.orders.add(core::mem::take(&mut self.player.orders));
    }

    pub(crate) fn cast_player_shadow(&mut self) {
        self.player_row = row_of(whole(self.player.place[1]));
        thing::cast_shadow(&mut self.others, &mut self.player, Who::Player);
    }

    /// The second part: all the enemies.
    pub fn move_enemies(&mut self, players: &Rules, rules: &enemy::Rules, around: &Around) {
        let (ours, mut around) = (self.police.is_some(), *around);
        for index in 0..OBJECTS {
            self.act(index, players, rules, &around);
            if ours {
                around.police = self.police;
            }
        }
        self.draw(rules, &around);
    }

    /// What an object does in the second part.
    pub fn act(&mut self, index: usize, players: &Rules, rules: &enemy::Rules, around: &Around) {
        self.listed[index] = None;
        let Some(mut enemy) = self.others[index].take() else { return };
        let mut scene = Scene {
            around,
            player: &mut self.player,
            number: players.number(),
            others: &mut self.others,
            index: index as Slot,
            thrown: &mut self.thrown,
            random: &mut self.random,
            stage: &mut self.stage,
            police: &mut self.police,
            orders: &mut self.orders,
        };
        if enemy.act(rules, &mut scene) {
            self.listed[index] = enemy.visible.then(|| row_of(whole(enemy.place[1])));
            self.others[index] = Some(enemy);
        }
        self.cast_shadow(index);
    }

    /// What the program does after each object acts, even if it is not one of ours.
    pub fn cast_shadow(&mut self, index: usize) {
        let whose = Who::Other(index as Slot);
        thing::cast_shadow(&mut self.others, &mut self.player, whose);
    }

    /// What the program does when an enemy dies, for one that is not of ours.
    pub fn lose(&mut self, rules: &enemy::Rules, round: u16, enemy: &Enemy) {
        self.stage.lose(&rules.looks, round, enemy.kind, enemy.color);
    }

    /// After the second part, when the picture stops at the end of a street: nobody stays behind.
    pub fn come_back(&mut self, around: &Around) {
        const ENEMIES: usize = 32;
        for enemy in self.others.iter_mut().take(ENEMIES).flatten() {
            enemy.come_back(around);
        }
    }

    /// A player comes back, and all the enemies that are standing fall.
    pub(crate) fn knock_all(&mut self) {
        const ENEMIES: usize = 32;
        self.stage.checks = true;
        self.stage.knocked = true;
        let held = self.player.held.map(usize::from);
        let enemies = self.others.iter_mut().enumerate().take(ENEMIES);
        for (_, enemy) in enemies.filter(|(index, _)| Some(*index) != held) {
            if let Some(enemy) = enemy {
                enemy.fall_back();
            }
        }
    }

    /// The end of the second part: the frames of the enemies advance when they are drawn.
    pub fn draw(&mut self, rules: &enemy::Rules, around: &Around) {
        self.player_behind = core::mem::take(&mut self.player.behind);
        let mut rows = [0; ROWS];
        rows[self.player_row] = 1;
        for (other, listed) in self.others.iter().zip(&mut self.listed) {
            if let (Some(_), Some(row)) = (other, *listed) {
                rows[row] += 1;
                *listed = listed.filter(|_| rows[row] <= IN_ROW);
            }
        }
        let frames = self.listed.into_iter().zip(&mut self.frames);
        for (slot, (listed, shown)) in self.others.iter_mut().zip(frames) {
            *shown = None;
            *slot = slot.take().and_then(|mut enemy| {
                let (frame, behind) = (enemy.frame, enemy.behind);
                let stays =
                    listed.is_none() || enemy.doing == Doing::Foreign || enemy.draw(rules, around);
                enemy.behind &= listed.is_none();
                *shown = listed.filter(|_| stays).map(|row| Shown { frame, behind, row });
                stays.then_some(enemy)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        enemy::kind,
        ground::{Floor, Ground},
        player::{
            Contact, ENERGY, ONE, State, button,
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
        World { others, random: 1, ..World::new(fighter()) }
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

    #[test]
    fn the_police_stops_the_enemies_and_burns_them() {
        let police = |world: &World| {
            let all = world.others.iter().flatten();
            all.filter(|other| other.doing == Doing::Police).count()
        };
        let mut world = world(&[200, 201, 202]);
        // It does not touch this one, at the end of a round.
        world.others[2].as_mut().unwrap().kind = 0x2B;
        let ground = Ground::flat(Floor::Still, 160);
        let (players, rules) = (rules(0), enemy::tests::rules());
        let call = Pad { held: button::A, pressed: button::A };
        let calm = around(&ground);
        world.move_player(&players, call, &Around { alone: true, ..calm });
        assert_eq!((world.player.calls, police(&world)), (1, 0));
        world.move_player(&players, call, &calm);
        assert_eq!((world.player.calls, police(&world)), (0, 1));
        let [first, second, last] = [0, 1, 2].map(|i| world.others[i].unwrap());
        assert_eq!((first.doing, first.energy, second.part), (Doing::Stop, -1, 1));
        assert_eq!(last.doing, Doing::Decide);

        // Nobody moves meanwhile.
        world.others[2] = None;
        world.player.speed[1] = ONE;
        let before = Fighter { shadow: false, ..world.player };
        let mut fire = Police::default();
        for _ in 0..50 {
            let around = Around { police: Some(fire), ..calm };
            world.move_player(&players, call, &around);
            world.move_enemies(&players, &rules, &around);
        }
        assert_eq!(world.player, before);
        assert_eq!([0, 1].map(|i| doing(&world, i)), [Some(Doing::Stop); 2]);

        // The fire only reaches the first one, and then all.
        world.others[0].as_mut().unwrap().place[1] = 90 * ONE;
        fire.line = 60;
        world.move_enemies(&players, &rules, &Around { police: Some(fire), ..calm });
        assert_eq!([0, 1].map(|i| doing(&world, i)), [Some(Doing::Down), Some(Doing::Stop)]);
        fire.ends = true;
        world.move_enemies(&players, &rules, &Around { police: Some(fire), ..calm });
        assert_eq!((doing(&world, 1), police(&world)), (Some(Doing::Down), 0));

        // There are no more calls.
        world.move_player(&players, call, &calm);
        assert_ne!(doing(&world, 32), Some(Doing::Police));
    }

    #[test]
    fn whoever_is_out_of_the_picture_stands_while_the_police_comes() {
        let mut world = world(&[]);
        world.player.state = State::Walk;
        world.player.speed = [ONE, 0, 0];
        let ground = Ground::flat(Floor::Still, 160);
        let mut fire = Police::default();
        let mut wait = |fire| {
            let around = Around { police: Some(fire), ..around(&ground) };
            world.move_player(&rules(0), NOTHING, &around);
            world.player.state
        };
        assert_eq!(wait(fire), State::Walk);
        fire.view = -300;
        assert_eq!(wait(fire), State::Stand);
    }

    #[test]
    fn an_enemy_that_the_fire_does_not_touch_goes_on() {
        let mut world = world(&[200]);
        let enemy = world.others[0].as_mut().unwrap();
        (enemy.doing, enemy.done) = (Doing::Stop, 0);
        step(&mut world, NOTHING);
        assert_eq!(doing(&world, 0), Some(Doing::Stop));
        assert!(until(&mut world, |world| doing(world, 0) != Some(Doing::Stop)));
    }

    /// The player, and an enemy of some kind who has just caught them.
    fn caught(kind: u8, message: u8) -> World {
        let mut world = world(&[120]);
        let enemy = world.others[0].as_mut().unwrap();
        let catches = [(kind::HOLDER, Doing::Grip), (kind::THROWER, Doing::Throw)];
        enemy.kind = kind;
        enemy.toucher = Some(enemy::Who::Player);
        (enemy.doing, enemy.done) = (catches.iter().find(|(of, _)| *of == kind).unwrap().1, 0);
        let player = &mut world.player;
        (player.contact, player.other, player.message) = (Contact::Hit, Some(0), message);
        world
    }

    #[test]
    fn an_enemy_holds_the_player_who_kicks_and_throws_it() {
        let mut world = caught(kind::HOLDER, 3);
        let ground = Ground::flat(Floor::Still, 160);
        let (players, around, rules) = (rules(0), around(&ground), enemy::tests::rules());
        world.move_player(&players, NOTHING, &around);
        assert_eq!((world.player.state, world.player.held), (State::CaughtBehind, Some(0)));
        assert_eq!(world.player.energy, ENERGY);
        world.act(0, &players, &rules, &around);
        // They are together now.
        assert_eq!(world.player.place[0], 136 * ONE);
        world.player.chance = Some(8);
        world.move_player(&players, Pad { held: button::B, pressed: button::B }, &around);
        assert_eq!((world.player.state, world.player.chance), (State::ThrowBack, None));
        // What the ROM says that this state tells the enemy.
        world.player.message = 8;
        world.act(0, &players, &rules, &around);
        assert_eq!(doing(&world, 0), Some(Doing::Down));
        assert_eq!(world.others[0].unwrap().energy, 6);
    }

    #[test]
    fn an_enemy_that_holds_the_player_lets_them_go_when_it_is_hit() {
        let mut world = caught(kind::HOLDER, 3);
        step(&mut world, NOTHING);
        world.player.message = 5;
        let ground = Ground::flat(Floor::Still, 160);
        world.move_player(&rules(0), NOTHING, &around(&ground));
        assert_eq!((world.player.state, world.player.held), (State::Stand, None));
        step(&mut world, NOTHING);
        assert_ne!(doing(&world, 0), Some(Doing::Grip));
    }

    #[test]
    fn an_enemy_throws_the_player() {
        let mut world = caught(kind::THROWER, 2);
        step(&mut world, NOTHING);
        assert_eq!((world.player.state, world.player.held), (State::Caught, Some(0)));
        assert_eq!(world.player.place[0], 72 * ONE);
        // Otherwise they would be free too soon: the frames of these rules are short.
        world.player.left_steps = 20;
        assert!(until(&mut world, |world| world.player.state == State::Thrown));
        assert!(until(&mut world, |world| world.player.state == State::Knocked));
        assert_eq!((world.player.held, world.player.can_land), (None, true));
        // It hurts when they reach the floor.
        assert_eq!(world.player.energy, ENERGY);
        assert!(until(&mut world, |world| world.player.energy == ENERGY - 8));
    }

    #[test]
    fn those_behind_come_back_when_the_picture_stops() {
        let mut world = world(&[100, 300]);
        let ground = Ground::flat(Floor::Still, 160);
        world.come_back(&Around { camera: [200, 0], ..around(&ground) });
        let places = [0, 1].map(|i| world.others[i].unwrap().place.map(|at| at / ONE));
        assert_eq!(places, [[168, 96, 160], [300, 60, 160]]);
    }

    #[test]
    fn those_out_of_the_picture_go_unless_the_police_come() {
        let ground = Ground::flat(Floor::Still, 160);
        let calm = Around { camera: [0, 400], ..around(&ground) };
        let police = Some(Police::default());
        for (around, stays) in [(Around { police, ..calm }, true), (calm, false)] {
            let mut world = world(&[100]);
            world.move_enemies(&rules(0), &enemy::tests::rules(), &around);
            assert_eq!(world.others[0].is_some(), stays);
        }
    }

    /// One enemy of a kind, which has just begun to do something.
    fn alone(kind: u8, x: i32, doing: Doing) -> World {
        let mut world = world(&[x]);
        let enemy = world.others[0].as_mut().unwrap();
        (enemy.kind, enemy.doing, enemy.behavior) = (kind, doing, 0);
        world
    }

    #[test]
    fn a_kick_from_far_knocks_the_player_down() {
        let mut world = alone(kind::LEAPER, 200, Doing::Kick);
        step(&mut world, NOTHING);
        let enemy = world.others[0].unwrap();
        assert!(enemy.left() && enemy.speed[0] == -10 * ONE && enemy.place[2] < 160 * ONE);
        assert!(until(&mut world, |world| doing(world, 0) != Some(Doing::Kick)));
        let enemy = world.others[0].unwrap();
        assert_eq!((doing(&world, 0), enemy.place[2] >> 16), (Some(Doing::Decide), 160));
        assert!(enemy.place[0] < 200 * ONE);

        // Whoever kicks cannot be held, and what it hits falls.
        let mut world = alone(kind::LEAPER, 110, Doing::Kick);
        let enemy = world.others[0].as_mut().unwrap();
        (enemy.boxes, enemy.done) = ([2, 0], 1);
        let ground = Ground::flat(Floor::Still, 160);
        world.move_player(&rules(0), NOTHING, &around(&ground));
        world.act(0, &rules(0), &enemy::tests::rules(), &around(&Ground::flat(Floor::Still, 160)));
        assert_eq!((world.player.contact, world.player.message), (Contact::Hit, 1));
    }

    #[test]
    fn whoever_faces_the_player_loses_patience() {
        let mut world = alone(kind::LEAPER, 160, Doing::Face);
        world.others[0].as_mut().unwrap().pace = 0x200;
        // The player does nothing: it waits where it wants to be.
        let steps = (0..300).position(|_| {
            step(&mut world, NOTHING);
            doing(&world, 0) != Some(Doing::Face)
        });
        assert!(steps.is_some_and(|steps| steps >= 0x2F));
        assert_eq!(doing(&world, 0), Some(Doing::Sidestep));
    }

    #[test]
    fn a_player_who_comes_near_makes_it_leap_back() {
        let mut world = alone(kind::LEAPER, 130, Doing::Face);
        world.others[0].as_mut().unwrap().behavior = 1;
        step(&mut world, NOTHING);
        assert_eq!(doing(&world, 0), Some(Doing::LeapBack));
        step(&mut world, NOTHING);
        assert_eq!(world.others[0].unwrap().speed[0], 5 * -ONE);
        assert!(until(&mut world, |world| doing(world, 0) == Some(Doing::Follow)));
    }

    #[test]
    fn some_land_on_their_feet() {
        let ground = Ground::flat(Floor::Still, 160);
        for (steps, next) in [(1, Doing::Fall), (2, Doing::Flip)] {
            let mut world = alone(kind::LEAPER, 200, Doing::Down);
            world.others[0].as_mut().unwrap().behavior = 1 << 4;
            let around = Around { steps, ..around(&ground) };
            world.act(0, &rules(0), &enemy::tests::rules(), &around);
            assert_eq!(doing(&world, 0), Some(next));
        }
        let mut world = alone(kind::LEAPER, 200, Doing::Flip);
        assert!(until(&mut world, |world| doing(world, 0) != Some(Doing::Flip)));
        assert!(matches!(doing(&world, 0), Some(Doing::Follow | Doing::Kick)));
    }

    #[test]
    fn a_whip_reaches_the_player() {
        let mut world = alone(kind::WHIPPER, 130, Doing::Whip);
        world.others[0].as_mut().unwrap().behavior = 2;
        step(&mut world, NOTHING);
        assert_ne!(world.others[0].unwrap().animation, 2, "it hits at once");
        // It does not go on after four frames, and goes away.
        assert!(until(&mut world, |world| doing(world, 0) == Some(Doing::Wander)));
    }

    #[test]
    fn some_beg_when_they_are_hit() {
        let mut world = alone(kind::WHIPPER, 130, Doing::Hurt);
        let enemy = world.others[0].as_mut().unwrap();
        (enemy.behavior, enemy.toucher) = (1 << 4, Some(enemy::Who::Player));
        step(&mut world, NOTHING);
        let enemy = world.others[0].unwrap();
        assert_eq!((enemy.doing, enemy.frame, enemy.animated), (Doing::Beg, 3, false));
        // It gets up as soon as the player goes away.
        world.player.place[0] = 30 * ONE;
        step(&mut world, NOTHING);
        assert_eq!(doing(&world, 0), Some(Doing::Whip));

        // The others only suffer, and those without energy fall.
        let mut world = alone(kind::WHIPPER, 130, Doing::Hurt);
        world.others[0].as_mut().unwrap().toucher = Some(enemy::Who::Player);
        step(&mut world, NOTHING);
        assert_eq!(doing(&world, 0), Some(Doing::Reel));
        let mut world = alone(kind::WHIPPER, 130, Doing::Hurt);
        let enemy = world.others[0].as_mut().unwrap();
        (enemy.behavior, enemy.toucher) = (1 << 4, Some(enemy::Who::Player));
        (enemy.energy, world.player.damage) = (0, 1);
        let ground = Ground::flat(Floor::Still, 160);
        world.act(0, &rules(0), &enemy::tests::rules(), &around(&ground));
        assert_eq!(doing(&world, 0), Some(Doing::Down));
    }

    #[test]
    fn the_shutter_lets_the_enemy_out_and_the_fire_does_not_reach_behind_it() {
        let mut world = alone(kind::WHIPPER, 200, Doing::BreakIn);
        for _ in 0..50 {
            step(&mut world, NOTHING);
        }
        let enemy = world.others[0].unwrap();
        assert_eq!((enemy.doing, enemy.place), (Doing::BreakIn, [232 * ONE, 0, 142 * ONE]));

        let ground = Ground::flat(Floor::Still, 160);
        world.others[32] = Some(Enemy::new(crate::police::KIND, Doing::Police));
        let police = Police { line: 1, ends: true, ..Police::default() };
        let burning = Around { police: Some(police), ..around(&ground) };
        world.act(32, &rules(0), &enemy::tests::rules(), &burning);
        assert_eq!(doing(&world, 0), Some(Doing::BreakIn));

        world.others[0].as_mut().unwrap().done |= 1 << 2;
        assert!(until(&mut world, |world| doing(world, 0) == Some(Doing::Decide)));
        assert_eq!(world.others[0].unwrap().place[2] >> 16, 160);
    }

    #[test]
    fn whoever_comes_back_cannot_call_until_they_touch_the_floor() {
        let mut world = world(&[]);
        (world.player.returning, world.player.state) = (true, State::Fall);
        (world.player.place[2], world.player.speed[2]) = (100 * ONE, ONE);
        let call = Pad { held: button::A, pressed: button::A };
        step(&mut world, call);
        assert_eq!((world.player.calls, world.player.returning), (1, true));
        assert!(until(&mut world, |world| !world.player.returning));
        step(&mut world, call);
        assert_eq!(world.player.calls, 0);
    }

    #[test]
    fn all_fall_when_a_player_comes_back() {
        let mut world = world(&[300, 320, 340]);
        for enemy in world.others.iter_mut().flatten() {
            (enemy.visible, enemy.attributes) = (true, 1);
        }
        world.player.held = Some(1);
        let hidden = world.others[2].as_mut().unwrap();
        hidden.visible = false;
        let before = world.others;
        world.knock_all();
        assert_ne!(world.others[0], before[0]);
        assert_eq!(world.others[0].map(|enemy| enemy.speed), Some([4 << 16, 0, -7 << 16]));
        assert_eq!(world.others[1..], before[1..]);
    }

    #[test]
    fn being_behind_lasts_until_it_is_drawn() {
        let mut world = world(&[300]);
        until(&mut world, |world| world.listed[0].is_some());
        world.others[0].as_mut().unwrap().behind = true;
        world.player.behind = true;
        step(&mut world, NOTHING);
        assert!(world.player_behind && !world.player.behind);
        assert_eq!(world.frames[0].map(|shown| shown.behind), Some(true));
        step(&mut world, NOTHING);
        assert!(!world.player_behind);
        assert_eq!(world.frames[0].map(|shown| shown.behind), Some(false));
    }
}
