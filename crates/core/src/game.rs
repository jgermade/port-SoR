//! A round that is played with the buttons alone: everything that the other modules do, in the order of the program.
//!
//! The program does a step at `$01087A`, and the objects at `$00AD8E`.

use crate::{
    DataError,
    camera::{Camera, Stops},
    count::Count,
    enemy::{
        self, Doing, Enemy,
        thing::{kind::ARROW, show_sign},
    },
    ground::Ground,
    orders::{Orders, noise},
    player::{Around, Fighter, Obstacle, Pad, Rules, State, button, whole},
    police::{Police, Way},
    rom::Rom,
    round::Round,
    screen::Screen,
    stage::{self, Stage, flag},
    video::Unsupported,
    world::{OBJECTS, World},
};
use alloc::vec::Vec;

/// Steps that the picture takes to come from black.
const FADE: u16 = 64;
/// Steps of each unit of time.
const TIME_STEPS: u8 = 90;
/// Steps that nothing moves when the time is over, and the time that there is then.
const LATE: u16 = 256;
const TIME_AFTER: u8 = 0x55;
/// Rounds from this one on have more time.
const LONG_ROUNDS: u16 = 4;
/// The place of the picture where the objects are measured from.
const ORIGIN: i16 = 128;
/// The points of the first extra life, and how many more for each of the next ones.
const LIFE_POINTS: [u32; 2] = [50_000, 100_000];
/// There are no more after this many.
const EXTRA_LIVES: u8 = 10;

/// How a game begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setup {
    /// The round, from 0 on.
    pub round: u16,
    /// 0 is Axel, 1 is Adam and 2 is Blaze.
    pub player: u8,
    /// From 0, the easiest one, to 3.
    pub level: u8,
    /// Lives after the one that begins.
    pub lives: u8,
    /// Where the random numbers come from.
    pub random: u32,
    /// The program counts steps from the start of the round, and some things look at the low bits.
    pub steps: u16,
    /// The points of the rounds before.
    pub score: u32,
    /// Times that the player can call the police.
    pub calls: u8,
    /// Extra lives that the points have already given.
    pub extra: u8,
}

/// What a game is waiting for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// The picture comes from black, with these steps left.
    Coming(u16),
    /// The player plays.
    Playing,
    /// The time is over, and nothing moves for these steps.
    Late(u16),
    /// The round has ended, and the picture goes to black with these steps left.
    Leaving(u16),
    /// The points that the round gives are counted.
    Counting(Count),
    /// The points have been counted, and the next thing is another round: see [`Game::next`].
    Finished,
    /// There are no lives left.
    Over,
}

/// A round that is being played.
#[derive(Debug, Clone)]
pub struct Game {
    rom: Rom,
    players: Rules,
    enemies: enemy::Rules,
    ground: Ground,
    round: stage::Rules,
    stops: Stops,
    level: u8,
    /// All that acts.
    pub world: World,
    /// Which part of the street is in the picture.
    pub camera: Camera,
    /// What it is waiting for.
    pub moment: Moment,
    /// The time that is left, in decimal, and the steps of this unit.
    pub time: (u8, u8),
    /// Steps since the start.
    pub steps: u16,
    /// Where the player was drawn, across.
    seen: u16,
    /// Extra lives that the points have given.
    extra: u8,
    /// The time that is seen. It is not written again when it is over.
    seen_time: u8,
    /// The points that are seen: those that there were after the part of the player.
    score: u32,
    /// The one of the end of the round, and the energy that is seen.
    boss: Option<(usize, i16)>,
    screen: Screen,
    /// What the last step has asked the sound for.
    pub orders: Orders,
}

/// Those that cannot be walked through.
fn obstacles(others: &[Option<Enemy>]) -> Vec<Obstacle> {
    let solid = others.iter().flatten().filter(|other| other.solid);
    solid
        .map(|other| Obstacle {
            kind: other.kind,
            x: whole(other.place[0]),
            depth: whole(other.place[1]),
            moving: other.speed[0] != 0,
        })
        .collect()
}

/// The time that there is for a part of a round, in decimal.
fn time_for(round: u16, segment: u16) -> u8 {
    const LAST: u16 = 7;
    match (round, segment) {
        (LAST, _) => 0x60,
        (LONG_ROUNDS.., _) | (_, 3..) => 0x50,
        _ => 0x40,
    }
}

/// The points for another life, after some others.
fn life_points(extra: u8) -> u32 {
    let [first, more] = LIFE_POINTS;
    first + more * u32::from(extra)
}

/// One less, in decimal.
fn less(count: u8) -> u8 {
    if count & 0xF == 0 { count.wrapping_sub(7) } else { count - 1 }
}

impl Game {
    /// Begins a round.
    pub fn new(rom: Rom, setup: Setup) -> Result<Self, DataError> {
        let Setup { round: number, player, level, .. } = setup;
        let players = Rules::read(&rom, player)?;
        let ground = Ground::read(&rom, number)?;
        let round = stage::Rules::read(&rom, number)?;
        let stops = Stops::read(&rom, number)?;
        let mut others = [None; OBJECTS];
        let map = Round::read(&rom, number)?;
        let start = map.planes[0].start.map(|at| at as i16);
        let stop = stops.of(0);
        let camera = Camera {
            place: start.map(|at| i32::from(at) << 16),
            limits: [start[0], stop as i16].map(|at| i32::from(at) << 16),
            shakes: 0,
        };
        let stage = Stage::start(&round, level, &mut others, &ground, start[0]);
        let mut fighter = Fighter::new(setup.lives);
        fighter.score = setup.score;
        fighter.come_in(&players, start[0]);
        fighter.calls = setup.calls;
        let screen = Screen::new(&rom, number, map, &stage)?;
        let mut world = World::new(fighter);
        (world.others, world.stage, world.random) = (others, stage, setup.random);
        let mut game = Self {
            players,
            enemies: enemy::Rules::read(&rom)?,
            ground,
            round,
            stops,
            level,
            world,
            camera,
            moment: Moment::Coming(FADE),
            time: (time_for(number, 0), TIME_STEPS),
            steps: setup.steps,
            seen: 0,
            extra: setup.extra,
            score: setup.score,
            seen_time: time_for(number, 0),
            boss: None,
            screen,
            orders: Orders::default(),
            rom,
        };
        // The objects act once before the picture comes.
        game.objects(true, &[])?;
        game.orders = core::mem::take(&mut game.world.orders);
        game.orders.ask(game.music());
        game.show(game.moment)?;
        Ok(game)
    }

    /// A step of the game, with the buttons.
    pub fn step(&mut self, pad: Pad) -> Result<(), DataError> {
        let before = self.moment;
        self.orders = Orders::default();
        self.advance(pad)?;
        self.orders.add(core::mem::take(&mut self.world.orders));
        self.orders.add(core::mem::take(&mut self.world.stage.orders));
        match before {
            _ if self.moment == Moment::Over => Ok(()),
            Moment::Counting(_) | Moment::Finished => Ok(()),
            _ => self.show(before),
        }
    }

    /// The number of the music of the round.
    fn music(&self) -> u8 {
        noise::MUSIC[usize::from(self.ground.round) % noise::MUSIC.len()]
    }

    fn advance(&mut self, pad: Pad) -> Result<(), DataError> {
        match self.moment {
            Moment::Over | Moment::Finished => return Ok(()),
            Moment::Counting(count) => self.count(count, pad)?,
            Moment::Leaving(left) => {
                self.steps = self.steps.wrapping_add(1);
                self.screen.darken(left);
                self.unpack()?;
                self.moment = Moment::Leaving(left - 1);
                if left == 1 {
                    self.orders.ask(noise::FAREWELL);
                    self.boss = None;
                    self.moment = Moment::Counting(Count::new(
                        self.world.player.calls,
                        (self.time.0 >> 4) * 10 + (self.time.0 & 0xF),
                        self.level,
                    ));
                }
            }
            Moment::Coming(left) => {
                self.steps = self.steps.wrapping_add(1);
                self.program(true)?;
                self.screen.brighten(left);
                self.unpack()?;
                self.moment = if left == 1 { Moment::Playing } else { Moment::Coming(left - 1) };
            }
            Moment::Late(left) => {
                self.steps = self.steps.wrapping_add(1);
                self.unpack()?;
                if left == LATE {
                    self.orders.ask(noise::TIME_OVER);
                }
                self.moment = Moment::Late(left - 1);
                if left == 1 {
                    self.moment = Moment::Playing;
                    self.time.0 = TIME_AFTER;
                    self.world.player.energy = 0;
                    self.orders.ask(self.music());
                }
            }
            Moment::Playing => {
                self.steps = self.steps.wrapping_add(1);
                let alone = self.world.police.is_none();
                if alone && !self.world.stage.beaten {
                    self.pass_time();
                }
                self.watch_boss();
                if alone {
                    self.screen.call_second();
                }
                self.screen.cycle();
                let obstacles = obstacles(&self.world.others);
                self.players_part(pad, &obstacles)?;
                if self.moment == Moment::Over {
                    return Ok(());
                }
                self.objects(false, &obstacles)?;
                if let Some(shade) = self.world.stage.shade.take() {
                    self.screen.shade_rain(&self.rom, shade)?;
                }
                if self.world.stage.roll(self.ground.round) {
                    self.screen.roll(&self.rom, self.world.stage.wave)?;
                }
                self.unpack()?;
                if let Some(police) = &mut self.world.police
                    && let Some(colors) = police.colors.take()
                {
                    self.screen.police_colors(&self.rom, colors)?;
                }
                self.world.stage.loader.take_wanted(&self.round);
                self.world.stage.loader.begin();
                if self.world.police.is_some() {
                    return Ok(());
                }
                self.program(false)?;
                if self.world.stage.ends {
                    self.moment = Moment::Leaving(FADE);
                } else if self.time == (0, TIME_STEPS) && !self.world.stage.beaten {
                    self.moment = Moment::Late(LATE);
                }
            }
        }
        Ok(())
    }

    /// The colors of the picture, by rows.
    pub fn draw(&self) -> Result<Vec<u16>, Unsupported> {
        self.screen.draw()
    }

    /// What the video chip has.
    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    /// A picture of the scene that counts the points of the round.
    fn count(&mut self, mut count: Count, pad: Pad) -> Result<(), DataError> {
        let Self { rom, screen, orders, .. } = self;
        // The program does not count those that it needs to prepare it.
        self.steps = self.steps.wrapping_add(u16::from(count.begins() || !count.is_black()));
        if count.begins() {
            Count::prepare(rom, screen)?;
            orders.ask(noise::COUNT_MUSIC);
        }
        let skips = pad.held & button::START != 0;
        let given = count.step(rom, self.ground.round, skips, screen, orders)?;
        self.score += given.points;
        self.world.player.score = self.score;
        for _ in 0..given.time {
            self.time.0 = less(self.time.0);
            self.seen_time = self.time.0;
        }
        if given.skipped {
            self.seen_time = 0;
        }
        screen.write_bar(rom, &self.world.player, self.score, self.seen_time);
        self.moment = if given.ends { Moment::Finished } else { Moment::Counting(count) };
        Ok(())
    }

    /// The round, from 0.
    pub fn round(&self) -> u16 {
        self.ground.round
    }

    /// Begins the round after this one, if this one has finished and there are more.
    pub fn next(self) -> Result<Option<Self>, DataError> {
        const LAST: u16 = 7;
        let round = self.ground.round + 1;
        if self.moment != Moment::Finished || round > LAST {
            return Ok(None);
        }
        let player = &self.world.player;
        let setup = Setup {
            round,
            player: self.players.number(),
            level: self.level,
            lives: player.lives,
            random: self.world.random,
            steps: 0,
            score: self.score,
            calls: 1,
            extra: self.extra,
        };
        Self::new(self.rom, setup).map(Some)
    }

    /// The time that there is for a part of the round.
    fn set_time(&mut self, segment: u16) {
        self.seen_time = time_for(self.ground.round, segment);
        self.time = (self.seen_time, TIME_STEPS);
    }

    fn pass_time(&mut self) {
        let (time, left) = &mut self.time;
        *left -= 1;
        if *left == 0 {
            (*time, *left) = (less(*time), TIME_STEPS);
            self.seen_time = *time;
            if *time == 0 {
                self.orders.ask(noise::FAREWELL);
            }
        }
    }

    /// Finds the one of the end of the round, and its energy.
    fn watch_boss(&mut self) {
        let is_boss = |other: &Option<Enemy>| {
            other.is_some_and(|enemy| enemy::ends_round(enemy.kind) && enemy.doing != Doing::Arrive)
        };
        let others = &self.world.others;
        if self.world.stage.flags & flag::LAST != 0
            && let Some(slot) =
                self.boss.map(|(slot, _)| slot).or_else(|| others.iter().position(is_boss))
        {
            let left = others[slot].filter(|enemy| enemy::ends_round(enemy.kind));
            self.boss = Some((slot, left.map_or(0, |enemy| enemy.energy)));
        }
    }

    /// A piece of the graphics that the round needs.
    fn unpack(&mut self) -> Result<(), DataError> {
        match self.world.stage.loader.unpack() {
            Some(piece) => self.screen.unpacked(&self.rom, piece),
            None => Ok(()),
        }
    }

    /// The first part of the objects: the picture and the player.
    fn players_part(&mut self, pad: Pad, obstacles: &[Obstacle]) -> Result<(), DataError> {
        self.unpack()?;
        let from = self.camera.place[0];
        let mut around = Around {
            ground: &self.ground,
            obstacles,
            camera: self.camera.pixels(),
            steps: self.steps,
            easy: self.level == 0,
            police: None,
            alone: false,
        };
        let stage = &mut self.world.stage;
        let mut calls = false;
        if let Some(police) = &mut self.world.police {
            police.view = whole(from);
            around.police = Some(*police);
        } else {
            calls = self.world.player.can_call(pad, &around);
        }
        if calls {
            // The picture does not shake any more.
            (self.camera.shakes, self.camera.place[1]) = (0, 0);
        }
        match &mut self.world.police {
            Some(police) if police.way != Way::Here => {
                police.move_picture(
                    self.ground.round,
                    &mut self.camera,
                    stage,
                    &mut self.world.others,
                );
            }
            _ => {
                if self.camera.look(&self.stops, stage, self.seen, calls) {
                    show_sign(&mut self.world.others, Enemy::new(ARROW, Doing::Appear));
                    self.seen_time = time_for(self.ground.round, self.world.stage.segment);
                    self.time = (self.seen_time, TIME_STEPS);
                }
            }
        }
        around.camera = self.camera.pixels();
        let player = &mut self.world.player;
        if player.has_fallen() || player.is_lost() {
            if player.has_fallen() {
                if player.energy != 0 {
                    player.lose_life();
                }
                player.cry(&self.players);
            }
            if player.lives == 0 {
                self.moment = Moment::Over;
                self.orders.ask(noise::FAREWELL);
                return Ok(());
            }
            self.world.take_orders();
            self.world.knock_all();
            let player = &mut self.world.player;
            player.come_in(&self.players, around.camera[0]);
            player.stay_inside(&around, true);
            let segment = self.world.stage.segment;
            self.set_time(segment);
            self.world.cast_player_shadow();
            return Ok(());
        }
        self.world.move_player(&self.players, pad, &around);
        if calls {
            self.world.police = Some(Police::called(from));
            self.screen.keep_colors();
        }
        let player = &mut self.world.player;
        if self.extra < EXTRA_LIVES && player.score >= life_points(self.extra) {
            self.extra += 1;
            player.gain_life();
            self.orders.ask(noise::LIFE);
        }
        self.score = player.score;
        Ok(())
    }

    /// The second part: all the others, and the sprites.
    fn objects(&mut self, start: bool, obstacles: &[Obstacle]) -> Result<(), DataError> {
        let around = Around {
            ground: &self.ground,
            obstacles,
            camera: self.camera.pixels(),
            steps: self.steps,
            easy: self.level == 0,
            police: self.world.police,
            alone: start,
        };
        self.world.move_enemies(&self.players, &self.enemies, &around);
        const SHAKES: u8 = 8;
        if core::mem::take(&mut self.world.stage.shaken) && self.camera.shakes == 0 {
            self.camera.shakes = SHAKES;
        }
        let x = whole(self.world.player.place[0]);
        self.seen = x.wrapping_sub(self.camera.pixels()[0]).wrapping_add(ORIGIN) as u16;
        Ok(())
    }

    /// Brings what comes next in the round.
    fn program(&mut self, coming: bool) -> Result<(), DataError> {
        let (camera, ahead) = (self.camera.pixels()[0], self.camera.ahead());
        let stage = &mut self.world.stage;
        let stops = stage.step(&self.round, &mut self.world.others, &self.ground, camera, ahead);
        if stops && !coming {
            let around = Around {
                ground: &self.ground,
                obstacles: &[],
                camera: self.camera.pixels(),
                steps: self.steps,
                easy: self.level == 0,
                police: None,
                alone: false,
            };
            self.world.come_back(&around);
        }
        self.screen.enemy_colors(&self.rom, &self.world.stage, coming)
    }

    /// Gives everything to the video chip.
    fn show(&mut self, moment: Moment) -> Result<(), DataError> {
        self.screen.move_planes(&self.camera);
        self.screen.write_bar(&self.rom, &self.world.player, self.score, self.seen_time);
        if let Some((_, energy)) = self.boss {
            self.screen.write_boss(&self.rom, energy)?;
        }
        let number = self.players.number();
        let letters = match moment {
            Moment::Coming(_) => self.screen.letters[0].clone(),
            Moment::Late(_) => self.screen.letters[1].clone(),
            _ => Vec::new(),
        };
        let Self { rom, enemies, world, camera, .. } = self;
        self.screen.put_sprites(rom, enemies, &letters, world, number, camera)
    }

    /// Whether the player has come from above and is still in the air.
    pub fn is_coming_in(&self) -> bool {
        self.world.player.returning && self.world.player.state == State::Fall
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_goes_down_in_decimal() {
        assert_eq!([0x50, 0x41, 0x10].map(less), [0x49, 0x40, 9]);
        assert_eq!(
            [(0, 0), (0, 3), (4, 0), (7, 1)].map(|(r, s)| time_for(r, s)),
            [0x40, 0x50, 0x50, 0x60]
        );
    }

    #[test]
    fn only_solid_things_are_in_the_way() {
        let mut thing = Enemy::new(0x19, Doing::Foreign);
        (thing.solid, thing.speed[0]) = (true, 5);
        thing.place = [100 << 16, 20 << 16, 0];
        let all = [None, Some(thing), Some(Enemy { solid: false, ..thing })];
        let found = [Obstacle { kind: 0x19, x: 100, depth: 20, moving: true }];
        assert_eq!(obstacles(&all), found);
    }
}
