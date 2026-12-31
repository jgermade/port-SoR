//! A step of the first game: the player, and then the enemies.
//!
//! The program waits for the picture between both parts. Each object finds what the objects before it have just done.

use crate::{
    enemy::{self, Doing, Enemy, Scene, Who, thing},
    orders::Orders,
    player::{Around, Fighter, Others, Pad, Rules, Slot, whole},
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
    /// The first player, who may be the only one.
    pub player: Fighter,
    /// The second one, who may not be here.
    pub mate: Fighter,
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
    /// The strips of the players, who can be moved later too.
    pub(crate) player_rows: [usize; 2],
    /// What is drawn of each one, which advances just after that.
    pub(crate) frames: [Option<Shown>; OBJECTS],
    /// Whether each player is behind.
    pub(crate) players_behind: [bool; 2],
    /// Who has been the last one to touch the other.
    pub(crate) second_first: bool,
    /// What an object leaves in a register of the processor for the next one. See [`Enemy::choose_as_twin`].
    left_over: u8,
    /// See [`Others::carried`].
    carried: bool,
    /// What this step has asked the sound for. Who counts the steps takes it.
    pub orders: Orders,
}

impl World {
    /// A player alone.
    pub fn new(player: Fighter) -> Self {
        Self {
            player,
            mate: Fighter::absent(),
            others: [None; OBJECTS],
            thrown: [None; 5],
            random: 0,
            stage: Stage::default(),
            police: None,
            listed: [None; OBJECTS],
            player_rows: [0; 2],
            frames: [None; OBJECTS],
            players_behind: [false; 2],
            second_first: false,
            left_over: 0,
            carried: false,
            orders: Orders::default(),
        }
    }

    /// A player: 0 or 1.
    pub fn fighter(&self, seat: usize) -> &Fighter {
        if seat == 0 { &self.player } else { &self.mate }
    }

    pub(crate) fn fighter_mut(&mut self, seat: usize) -> &mut Fighter {
        if seat == 0 { &mut self.player } else { &mut self.mate }
    }

    /// One of the players, and then the other one.
    fn pair(&mut self, seat: u8) -> (&mut Fighter, Others<'_>) {
        let (one, mate) = match seat {
            0 => (&mut self.player, &mut self.mate),
            _ => (&mut self.mate, &mut self.player),
        };
        (one, Others { all: &mut self.others, mate, seat, carried: &mut self.carried })
    }

    /// The first part with one player.
    pub fn move_player(&mut self, rules: &Rules, pad: Pad, around: &Around) {
        if self.move_one(0, rules, pad, around) {
            self.player.stay(rules, around, self.stage.leaves.is_some());
        }
        self.player_rows[0] = row_of(whole(self.player.place[1]));
    }

    /// What each player does before anything looks at both. Says whether they have to stay in the picture.
    pub(crate) fn move_one(&mut self, seat: u8, rules: &Rules, pad: Pad, around: &Around) -> bool {
        self.carried &= seat != 0;
        let (player, mut others) = self.pair(seat);
        let stays = player.move_with(rules, pad, around, &mut others);
        self.end_player(seat);
        stays
    }

    /// What the program does after a player acts.
    pub(crate) fn end_player(&mut self, seat: u8) {
        self.take_orders();
        let players = [&mut self.player, &mut self.mate];
        thing::cast_shadow(&mut self.others, players, Who::Player(seat));
    }

    /// After both have acted: they stay in the picture. `None` is for one that does not.
    pub(crate) fn end_players(&mut self, rules: [Option<&Rules>; 2], around: &Around) {
        for (player, rules) in [&mut self.player, &mut self.mate].into_iter().zip(rules) {
            if let Some(rules) = rules {
                player.stay(rules, around, self.stage.leaves.is_some());
            }
        }
        self.player_rows = [&self.player, &self.mate].map(|player| row_of(whole(player.place[1])));
    }

    /// What the players do to each other when they touch.
    pub(crate) fn touch_each_other(&mut self, rules: [&Rules; 2]) {
        let players = [&self.player, &self.mate];
        if players.iter().any(|player| !player.here || player.safe.is_some() || player.hurt) {
            return;
        }
        let ways = [0, 1].map(|seat: usize| players[seat].way_to_touch(rules[seat]));
        if ways.contains(&0) {
            return;
        }
        self.second_first = !self.second_first;
        // Both are looked at in each step, and what the last one says stays.
        for seat in if self.second_first { [0, 1] } else { [1, 0] } {
            let (player, others) = self.pair(seat);
            player.touch_mate(rules[usize::from(seat)], others.mate, seat, ways);
        }
    }

    /// Those of the players.
    pub(crate) fn take_orders(&mut self) {
        for player in [&mut self.player, &mut self.mate] {
            self.orders.add(core::mem::take(&mut player.orders));
        }
    }

    /// The second part: all the enemies.
    pub fn move_enemies(&mut self, rules: &enemy::Rules, around: &Around) {
        let (ours, mut around) = (self.police.is_some(), *around);
        for index in 0..OBJECTS {
            self.act(index, rules, &around);
            if ours {
                around.police = self.police;
            }
        }
        self.draw(rules, &around);
    }

    /// What an object does in the second part.
    pub fn act(&mut self, index: usize, rules: &enemy::Rules, around: &Around) {
        self.listed[index] = None;
        if index == 0 {
            self.left_over = 0;
        }
        let Some(mut enemy) = self.others[index].take() else { return };
        let mut scene = Scene {
            around,
            player: &mut self.player,
            mate: &mut self.mate,
            seat: 0,
            others: &mut self.others,
            index: index as Slot,
            thrown: &mut self.thrown,
            random: &mut self.random,
            stage: &mut self.stage,
            police: &mut self.police,
            left_over: &mut self.left_over,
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
        thing::cast_shadow(&mut self.others, [&mut self.player, &mut self.mate], whose);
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
    pub(crate) fn knock_all(&mut self, to_left: bool) {
        const ENEMIES: usize = 32;
        self.stage.knocked = 3;
        let held = [&self.player, &self.mate].map(|player| player.held);
        let enemies = self.others.iter_mut().enumerate().take(ENEMIES);
        for (_, enemy) in
            enemies.filter(|(index, _)| !held.contains(&Some(Who::Other(*index as Slot))))
        {
            if let Some(enemy) = enemy {
                enemy.fall_back(to_left);
            }
        }
    }

    /// The end of the second part: the frames of the enemies advance when they are drawn.
    pub fn draw(&mut self, rules: &enemy::Rules, around: &Around) {
        let mut rows = [0; ROWS];
        let players = [&mut self.player, &mut self.mate].into_iter().zip(self.player_rows);
        for ((player, row), behind) in players.zip(&mut self.players_behind) {
            rows[row] += usize::from(player.here);
            *behind = core::mem::take(&mut player.behind);
        }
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
            tests::{around, fighter, rules, rules_for_two},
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
        world.move_enemies(&enemy::tests::rules(), &around);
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
        enemy.toucher = Some(enemy::Who::Player(0));
        (world.player.contact, world.player.other) = (Contact::Touching, Some(Who::Other(0)));
        let ground = Ground::flat(Floor::Still, 160);
        world.move_player(&rules(0), NOTHING, &around(&ground));
        world
    }

    #[test]
    fn holds_and_throws_an_enemy_which_hits_another_one() {
        let mut world = holding(&[120, 60]);
        assert_eq!((world.player.state, world.player.held), (State::Hold, Some(Who::Other(0))));
        let ground = Ground::flat(Floor::Still, 160);
        let (players, around) = (rules(0), around(&ground));
        let away = Pad { held: button::B | button::LEFT, pressed: button::B };
        world.move_player(&players, away, &around);
        assert_eq!((world.player.state, world.player.left), (State::Throw, true));
        // What the ROM says that this state tells the enemy.
        world.player.message = 5;
        world.act(0, &enemy::tests::rules(), &around);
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
            assert_eq!((world.player.state, world.player.held), (State::Hold, Some(Who::Other(0))));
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
            world.move_enemies(&rules, &around);
        }
        assert_eq!(world.player, before);
        assert_eq!([0, 1].map(|i| doing(&world, i)), [Some(Doing::Stop); 2]);

        // The fire only reaches the first one, and then all.
        world.others[0].as_mut().unwrap().place[1] = 90 * ONE;
        fire.line = 60;
        world.move_enemies(&rules, &Around { police: Some(fire), ..calm });
        assert_eq!([0, 1].map(|i| doing(&world, i)), [Some(Doing::Down), Some(Doing::Stop)]);
        fire.ends = true;
        world.move_enemies(&rules, &Around { police: Some(fire), ..calm });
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
        enemy.toucher = Some(enemy::Who::Player(0));
        (enemy.doing, enemy.done) = (catches.iter().find(|(of, _)| *of == kind).unwrap().1, 0);
        let player = &mut world.player;
        (player.contact, player.other, player.message) =
            (Contact::Hit, Some(Who::Other(0)), message);
        world
    }

    #[test]
    fn an_enemy_holds_the_player_who_kicks_and_throws_it() {
        let mut world = caught(kind::HOLDER, 3);
        let ground = Ground::flat(Floor::Still, 160);
        let (players, around, rules) = (rules(0), around(&ground), enemy::tests::rules());
        world.move_player(&players, NOTHING, &around);
        assert_eq!(
            (world.player.state, world.player.held),
            (State::CaughtBehind, Some(Who::Other(0)))
        );
        assert_eq!(world.player.energy, ENERGY);
        world.act(0, &rules, &around);
        // They are together now.
        assert_eq!(world.player.place[0], 136 * ONE);
        world.player.chance = Some(8);
        world.move_player(&players, Pad { held: button::B, pressed: button::B }, &around);
        assert_eq!((world.player.state, world.player.chance), (State::ThrowBack, None));
        // What the ROM says that this state tells the enemy.
        world.player.message = 8;
        world.act(0, &rules, &around);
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
        assert_eq!((world.player.state, world.player.held), (State::Caught, Some(Who::Other(0))));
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
            world.move_enemies(&enemy::tests::rules(), &around);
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
        world.act(0, &enemy::tests::rules(), &around(&Ground::flat(Floor::Still, 160)));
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
            world.act(0, &enemy::tests::rules(), &around);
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
        (enemy.behavior, enemy.toucher) = (1 << 4, Some(enemy::Who::Player(0)));
        step(&mut world, NOTHING);
        let enemy = world.others[0].unwrap();
        assert_eq!((enemy.doing, enemy.frame, enemy.animated), (Doing::Beg, 3, false));
        // It gets up as soon as the player goes away.
        world.player.place[0] = 30 * ONE;
        step(&mut world, NOTHING);
        assert_eq!(doing(&world, 0), Some(Doing::Whip));

        // The others only suffer, and those without energy fall.
        let mut world = alone(kind::WHIPPER, 130, Doing::Hurt);
        world.others[0].as_mut().unwrap().toucher = Some(enemy::Who::Player(0));
        step(&mut world, NOTHING);
        assert_eq!(doing(&world, 0), Some(Doing::Reel));
        let mut world = alone(kind::WHIPPER, 130, Doing::Hurt);
        let enemy = world.others[0].as_mut().unwrap();
        (enemy.behavior, enemy.toucher) = (1 << 4, Some(enemy::Who::Player(0)));
        (enemy.energy, world.player.damage) = (0, 1);
        let ground = Ground::flat(Floor::Still, 160);
        world.act(0, &enemy::tests::rules(), &around(&ground));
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
        world.act(32, &enemy::tests::rules(), &burning);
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
        world.player.held = Some(Who::Other(1));
        let hidden = world.others[2].as_mut().unwrap();
        hidden.visible = false;
        let before = world.others;
        world.knock_all(false);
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
        assert!(world.players_behind[0] && !world.player.behind);
        assert_eq!(world.frames[0].map(|shown| shown.behind), Some(true));
        step(&mut world, NOTHING);
        assert!(!world.players_behind[0]);
        assert_eq!(world.frames[0].map(|shown| shown.behind), Some(false));
    }

    /// Both are here, and nobody else. The second one is ahead of the first one.
    fn two(apart: i32) -> World {
        let mut world = world(&[]);
        let mut place = world.player.place;
        place[0] += apart * ONE;
        world.mate = Fighter { place, ..fighter() };
        world
    }

    fn step_two(world: &mut World, pads: [Pad; 2]) {
        let ground = Ground::flat(Floor::Still, 160);
        let (rules, around) = (rules_for_two(), around(&ground));
        for (seat, pad) in (0..).zip(pads) {
            world.move_one(seat, &rules, pad, &around);
        }
        world.touch_each_other([&rules; 2]);
        world.end_players([Some(&rules); 2], &around);
        world.move_enemies(&enemy::tests::rules(), &around);
    }

    #[test]
    fn a_player_hits_the_other_one() {
        let hits = Pad { held: button::B, pressed: button::B };
        let mut world = two(30);
        step_two(&mut world, [hits, NOTHING]);
        assert!((0..60).any(|_| {
            step_two(&mut world, [NOTHING; 2]);
            world.mate.energy < ENERGY
        }));
        assert_eq!((world.player.energy, world.mate.other), (ENERGY, Some(Who::Player(0))));
        // From far they do not touch.
        let mut world = two(150);
        step_two(&mut world, [hits, NOTHING]);
        (0..60).for_each(|_| step_two(&mut world, [NOTHING; 2]));
        assert_eq!(world.mate.energy, ENERGY);
    }

    #[test]
    fn nobody_touches_who_is_not_here() {
        let mut world = two(30);
        world.mate = Fighter { place: world.mate.place, ..Fighter::absent() };
        step_two(&mut world, [Pad { held: button::B, pressed: button::B }, NOTHING]);
        (0..60).for_each(|_| step_two(&mut world, [NOTHING; 2]));
        assert_eq!((world.mate.contact, world.second_first), (Fighter::absent().contact, false));
    }

    #[test]
    fn an_enemy_goes_for_the_player_who_is_nearer() {
        let target = |x: i32, first: bool, second: bool| {
            let mut world = two(100);
            (world.player.counted, world.mate.counted) = (first, second);
            let waits = Enemy { doing: Doing::Arrive, ..enemy::tests::enemy(x) };
            world.others[0] = Some(waits);
            step(&mut world, NOTHING);
            world.others[0].unwrap().target
        };
        assert_eq!([110, 190].map(|x| target(x, true, true)), [0, 1]);
        // In the middle, the second one.
        assert_eq!(target(150, true, true), 1);
        assert_eq!((target(190, true, false), target(110, false, true)), (0, 1));
    }

    #[test]
    fn an_enemy_thinks_again_when_its_player_has_gone() {
        let after = |here: bool| {
            let mut world = two(100);
            let stalks = (Doing::Stalk, 1, 1, 9);
            let mut enemy = enemy::tests::enemy(300);
            (enemy.doing, enemy.done, enemy.target, enemy.timer) = stalks;
            world.others[0] = Some(enemy);
            if !here {
                world.mate = Fighter { counted: true, ..Fighter::absent() };
            }
            step(&mut world, NOTHING);
            doing(&world, 0)
        };
        assert_eq!(after(true), Some(Doing::Stalk));
        assert_eq!(after(false), Some(Doing::Decide));
    }

    #[test]
    fn the_enemies_stop_until_there_is_somebody() {
        let mut world = two(100);
        let mut enemy = enemy::tests::enemy(300);
        (enemy.doing, enemy.done) = (Doing::Decide, 0);
        world.others[0] = Some(enemy);
        let players = (world.player, world.mate);
        (world.player, world.mate) = (Fighter::absent(), Fighter::absent());
        for _ in 0..50 {
            step(&mut world, NOTHING);
        }
        assert_eq!(doing(&world, 0), Some(Doing::Stop));
        (world.player, world.mate) = players;
        step(&mut world, NOTHING);
        assert_eq!(doing(&world, 0), Some(Doing::Decide));
    }

    #[test]
    fn a_floor_that_moves_carries_once_those_who_hold_each_other() {
        let mut world = two(20);
        let [ground, still] =
            [Floor::ToRight, Floor::Still].map(|floor| crate::ground::Ground::flat(floor, 160));
        let rules = [0, 1].map(crate::player::tests::rules);
        let pad = Pad { held: 0, pressed: 0 };
        let mut moved = |ground, held: Option<Who>| {
            (world.player.held, world.mate.held) = (held, held.map(|_| Who::Player(0)));
            let before = [world.player.place[0], world.mate.place[0]];
            for (seat, rules) in (0..).zip(&rules) {
                world.move_one(seat, rules, pad, &around(ground));
            }
            [world.player.place[0] - before[0], world.mate.place[0] - before[1]]
        };
        assert_eq!(moved(&still, None), [0, 0]);
        assert_eq!(moved(&ground, None), [ONE, ONE]);
        assert_eq!(moved(&ground, Some(Who::Player(1))), [ONE, ONE]);
    }
}
