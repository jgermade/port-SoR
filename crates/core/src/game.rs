//! A round that is played with the buttons alone: everything that the other modules do, in the order of the program.
//!
//! The program does a step at `$01087A`, and the objects at `$00AD8E`.

use crate::{
    DataError,
    best::{Best, Entry, Writing, in_decimal},
    camera::{Camera, Stops},
    count::Count,
    enemy::{
        self, Doing, Enemy,
        thing::{kind::ARROW, show_sign},
    },
    ground::Ground,
    last::{Left, Question, Said},
    orders::{Orders, noise},
    player::{Around, Fighter, Obstacle, Pad, Rules, State, button, whole},
    police::{Police, QUAKE, Way},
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
    /// From 0, the easiest one, to 3.
    pub level: u8,
    /// Where the random numbers come from.
    pub random: u32,
    /// The program counts steps from the start of the round, and some things look at the low bits.
    pub steps: u16,
    /// Who plays. One of them has to be here.
    pub players: [Option<Start>; 2],
    /// The points of those who played before and have no lives left. There are as many enemies as with them.
    pub gone: [Option<u32>; 2],
    /// If the second player is not here nor was before, they can come in whenever they want with these lives.
    pub joins: Option<u8>,
    /// Times that each player may go on when they have no lives left, and the lives that they have then.
    pub continues: [u8; 2],
    /// See [`Setup::continues`].
    pub lives_again: u8,
    /// The table of the best ones. Without it, that of the ROM.
    pub best: Option<Best>,
}

/// How a player begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Start {
    /// 0 is Axel, 1 is Adam and 2 is Blaze.
    pub player: u8,
    /// Lives after the one that begins.
    pub lives: u8,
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
    /// Of those who play, or have played, in this round.
    players: [Option<Rules>; 2],
    enemies: enemy::Rules,
    ground: Ground,
    round: stage::Rules,
    stops: Stops,
    level: u8,
    /// All that acts.
    pub world: World,
    /// Which part of the street is in the picture.
    pub camera: Camera,
    /// How high the picture was at first.
    first_up: i32,
    /// What it is waiting for.
    pub moment: Moment,
    /// The time that is left, in decimal, and the steps of this unit.
    pub time: (u8, u8),
    /// Steps since the start.
    pub steps: u16,
    /// Where each player was drawn, across.
    seen: [Option<u16>; 2],
    /// Extra lives that the points of each one have given.
    extra: [u8; 2],
    /// What those without lives left wait for.
    pub left: [Left; 2],
    /// Nobody goes on, and the picture says so.
    ending: bool,
    /// See [`Setup::continues`].
    pub continues: [u8; 2],
    lives_again: u8,
    /// See [`Setup::joins`].
    joins: Option<u8>,
    /// The table of the best ones.
    pub best: Best,
    /// The time that is seen. It is not written again when it is over.
    seen_time: u8,
    /// The points that are seen: those that there were after the part of the players.
    scores: [u32; 2],
    /// Those of the end of the round, and the energy that is seen.
    bosses: [Option<(usize, i16)>; 2],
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

/// How a step of a player ends.
#[derive(Clone, Copy)]
enum Turn {
    Acts {
        /// The edges of the picture stop them.
        stays: bool,
    },
    /// They have lost a life, and begin another one.
    Back,
    /// They have lost the last one.
    Lost,
}

/// A player begins another life, and all the enemies fall.
fn come_back(world: &mut World, seat: usize, rules: &Rules, around: &Around) {
    world.fighter_mut(seat).come_in(rules, around.ground, around.camera[0], seat);
    world.knock_all(around.ground.round >= stage::LIFT);
    world.end_player(seat as u8);
}

/// What a player does in a step.
fn player_part(
    world: &mut World,
    seat: usize,
    rules: &Rules,
    extra: &mut u8,
    pad: Pad,
    around: &Around,
) -> Turn {
    let player = world.fighter_mut(seat);
    if !player.here {
        return Turn::Acts { stays: false };
    }
    let fallen = player.has_fallen();
    if fallen || player.is_lost() {
        if fallen {
            if player.energy != 0 {
                player.lose_life();
            }
            player.cry(rules);
        }
        if player.lives == 0 {
            // For the rest of this step they are still counted, and are at the edge of the picture.
            *player = Fighter {
                counted: true,
                number: player.number,
                score: player.score,
                orders: player.orders,
                place: [0; 3],
                ..Fighter::absent()
            };
            world.end_player(seat as u8);
            return Turn::Lost;
        }
        come_back(world, seat, rules, around);
        if fallen {
            world.fighter_mut(seat).wait_above(rules);
        }
        return Turn::Back;
    }
    let pad = match &mut world.stage.leaves {
        Some(left) => {
            let player = if seat == 0 { &mut world.player } else { &mut world.mate };
            let (pad, ends) = player.leave(pad, left);
            world.stage.ends |= ends;
            pad
        }
        None => pad,
    };
    let stays = world.move_one(seat as u8, rules, pad, around);
    let player = world.fighter_mut(seat);
    if *extra < EXTRA_LIVES && player.score >= life_points(*extra) {
        *extra += 1;
        player.gain_life();
        world.orders.ask(noise::LIFE);
    }
    Turn::Acts { stays }
}

/// What a step of a player without lives needs.
struct Last<'a> {
    left: &'a mut [Left; 2],
    world: &'a mut World,
    continues: &'a mut [u8; 2],
    screen: &'a mut Screen,
    ending: &'a mut bool,
    best: &'a mut Best,
    round: u16,
    level: u8,
}

impl Last<'_> {
    /// Says whether they come back.
    fn step(&mut self, rom: &Rom, seat: usize, pad: Pad) -> Result<bool, DataError> {
        let player = self.world.fighter_mut(seat);
        let score = in_decimal(player.score);
        let counted = core::mem::take(&mut player.counted);
        if matches!(self.left[seat], Left::Signs | Left::Begins | Left::Nothing) {
            player.place = [0; 3];
        }
        let all_gone = [&self.world.player, &self.world.mate].into_iter().all(|it| it.gone);
        match self.left[seat] {
            Left::Nothing | Left::Done => {}
            Left::Begins => {
                let other =
                    self.world.fighter(1 - seat).here || self.left[1 - seat] != Left::Nothing;
                self.screen.forget(seat);
                let times = self.continues[seat];
                self.left[seat] = if !counted {
                    Left::Ends(0)
                } else if times > 0 {
                    let new = seat == 0 && !other && !self.world.mate.gone;
                    self.screen.ask(rom, seat, times, new)?;
                    Left::Asked(Question::new(!other))
                } else {
                    self.world.fighter_mut(seat).gone = true;
                    if other {
                        Left::Nothing
                    } else {
                        self.screen.say_over(rom, seat)?;
                        Left::end()
                    }
                };
                self.world.fighter_mut(seat).no_shadow = self.left[seat] != Left::Nothing;
            }
            Left::Signs => {
                self.screen.forget(seat);
                self.screen.ask_name(rom, seat, score)?;
                self.world.fighter_mut(seat).no_shadow = true;
                self.left[seat] = Left::Writes(Writing::default());
            }
            Left::Writes(mut writing) => {
                let ends =
                    writing.step(pad, |at, letter| self.screen.write_letter(seat, at, letter));
                self.left[seat] = Left::Writes(writing);
                if ends {
                    let (name, level) = (writing.name, u16::from(self.level));
                    let entry = Entry { score, marks: 0, round: self.round + 1, name, level };
                    self.best.add(seat, entry);
                    self.world.fighter_mut(seat).counted = true;
                    self.left[seat] = Left::Begins;
                }
            }
            Left::Answered(Question { no: false, .. }) => {
                self.continues[seat] -= 1;
                self.left[seat] = Left::Nothing;
                return Ok(true);
            }
            Left::Answered(Question { alone, .. }) => {
                self.continues[seat] = 0;
                self.world.fighter_mut(seat).gone = true;
                if !alone {
                    self.screen.forget(seat);
                }
                self.left[seat] = if alone { Left::Begins } else { Left::Waits };
            }
            _ => {
                match self.left[seat].step(pad, all_gone) {
                    Said::Nothing => {}
                    Said::Changes => self.world.orders.ask(noise::CHOICE),
                    Said::Ends if core::mem::replace(self.ending, true) => {}
                    Said::Ends => self.world.orders.ask(noise::GAME_OVER),
                }
                if let Left::Asked(it) | Left::Answered(it) = self.left[seat] {
                    self.screen.mark_answer(seat, it.no, it.mark.1);
                }
            }
        }
        Ok(false)
    }
}

impl Game {
    /// Begins a round.
    pub fn new(rom: Rom, setup: Setup) -> Result<Self, DataError> {
        let Setup { round: number, level, .. } = setup;
        let read =
            |start: Option<Start>| start.map(|start| Rules::read(&rom, start.player)).transpose();
        let [first, second] = setup.players;
        let players = [read(first)?, read(second)?];
        let ground = Ground::read(&rom, number)?;
        let round = stage::Rules::read(&rom, number)?;
        let stops = Stops::read(&rom, number)?;
        let two = (0..2).all(|seat| setup.players[seat].is_some() || setup.gone[seat].is_some());
        let mut others = [None; OBJECTS];
        let map = Round::read(&rom, number)?;
        let start = map.planes[0].start.map(|at| at as i16);
        let stop = stops.of(0);
        let camera = Camera::at_start(number, start, stop as i16);
        let stage = Stage::start(&round, level, two, &mut others, &ground, start[0]);
        let mut fighters = [Fighter::absent(); 2];
        for (seat, fighter) in fighters.iter_mut().enumerate() {
            if let (Some(start_of), Some(rules)) = (setup.players[seat], &players[seat]) {
                *fighter = Fighter { score: start_of.score, ..Fighter::new(start_of.lives) };
                fighter.come_in(rules, &ground, start[0], seat);
                fighter.calls = start_of.calls;
            } else if let Some(score) = setup.gone[seat] {
                (fighter.gone, fighter.score) = (true, score);
            }
        }
        let screen = Screen::new(&rom, number, map, &stage)?;
        let mut world = World::new(fighters[0]);
        world.mate = fighters[1];
        (world.others, world.stage, world.random) = (others, stage, setup.random);
        let mut game = Self {
            players,
            enemies: enemy::Rules::read(&rom)?,
            ground,
            round,
            stops,
            level,
            world,
            first_up: camera.place[1],
            camera,
            moment: Moment::Coming(FADE),
            time: (time_for(number, 0), TIME_STEPS),
            steps: setup.steps,
            seen: [None; 2],
            extra: setup.players.map(|start| start.map_or(0, |start| start.extra)),
            left: [Left::Nothing; 2],
            ending: false,
            continues: setup.continues,
            lives_again: setup.lives_again,
            joins: setup.joins,
            scores: fighters.map(|player| player.score),
            best: setup.best.map_or_else(|| Best::first(&rom), Ok)?,
            seen_time: time_for(number, 0),
            bosses: [None; 2],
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

    /// A step of the game, with the buttons of each player.
    pub fn step(&mut self, pads: [Pad; 2]) -> Result<(), DataError> {
        let before = self.moment;
        self.orders = Orders::default();
        self.advance(pads)?;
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

    fn advance(&mut self, pads: [Pad; 2]) -> Result<(), DataError> {
        match self.moment {
            Moment::Over | Moment::Finished => return Ok(()),
            Moment::Counting(count) => self.count(count, pads)?,
            Moment::Leaving(left) => {
                self.steps = self.steps.wrapping_add(1);
                self.screen.darken(left);
                self.unpack()?;
                self.moment = Moment::Leaving(left - 1);
                if left == 1 {
                    self.orders.ask(noise::FAREWELL);
                    self.bosses = [None; 2];
                    let players = [&self.world.player, &self.world.mate].into_iter();
                    let calls = players.filter(|player| player.here).map(|player| player.calls);
                    self.moment = Moment::Counting(Count::new(
                        calls.sum(),
                        (self.time.0 >> 4) * 10 + (self.time.0 & 0xF),
                        self.level,
                    ));
                }
            }
            Moment::Coming(left) => {
                self.steps = self.steps.wrapping_add(1);
                self.camera.sail();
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
                    for seat in 0..2 {
                        self.world.fighter_mut(seat).energy = 0;
                    }
                    self.orders.ask(self.music());
                }
            }
            Moment::Playing => {
                self.steps = self.steps.wrapping_add(1);
                if self.left.contains(&Left::Done) {
                    self.moment = Moment::Over;
                    self.orders.ask(noise::FAREWELL);
                    return Ok(());
                }
                let alone = self.world.police.is_none();
                if alone && !self.world.stage.beaten {
                    self.pass_time();
                }
                self.watch_bosses();
                let joins = alone && self.call_second(pads[1].held)?;
                let players = [&self.world.player, &self.world.mate];
                self.screen.call_gone(&self.rom, players, self.scores)?;
                self.screen.cycle();
                let obstacles = obstacles(&self.world.others);
                self.players_part(pads, joins, &obstacles)?;
                self.unpack()?;
                self.objects(false, &obstacles)?;
                if let Some(shade) = self.world.stage.shade.take() {
                    self.screen.shade_rain(&self.rom, shade)?;
                }
                if self.world.stage.roll(self.ground.round) {
                    self.screen.roll(&self.rom, self.world.stage.wave)?;
                }
                if let Some(police) = &mut self.world.police
                    && let Some(colors) = police.colors.take()
                {
                    self.screen.police_colors(&self.rom, colors)?;
                }
                self.world.stage.loader.take_wanted(&self.round);
                self.world.stage.loader.begin();
                if let Some(piece) = self.world.stage.draw() {
                    self.screen.draw_twins(&self.rom, piece)?;
                }
                if self.world.police.is_some() {
                    // The last one can die while the police comes.
                    if self.world.stage.ends {
                        self.moment = Moment::Leaving(FADE);
                    }
                    return Ok(());
                }
                let plays = |player: &Fighter| player.here || player.counted;
                self.world.stage.both = plays(&self.world.player) && plays(&self.world.mate);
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
    fn count(&mut self, mut count: Count, pads: [Pad; 2]) -> Result<(), DataError> {
        let Self { rom, screen, orders, .. } = self;
        // The program does not count those that it needs to prepare it.
        self.steps = self.steps.wrapping_add(u16::from(count.begins() || !count.is_black()));
        if count.begins() {
            Count::prepare(rom, screen)?;
            orders.ask(noise::COUNT_MUSIC);
        }
        let skips = (0..2)
            .any(|seat| self.world.fighter(seat).here && pads[seat].held & button::START != 0);
        let given = count.step(rom, self.ground.round, skips, screen, orders)?;
        for (seat, score) in self.scores.iter_mut().enumerate() {
            let player = self.world.fighter_mut(seat);
            if player.here {
                *score += given.points;
                player.score = *score;
            }
        }
        for _ in 0..given.time {
            self.time.0 = less(self.time.0);
            self.seen_time = self.time.0;
        }
        if given.skipped {
            self.seen_time = 0;
        }
        let players = [&self.world.player, &self.world.mate];
        screen.write_bar(rom, players, self.scores, self.seen_time);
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
        let nobody = !(self.world.player.here || self.world.mate.here);
        if self.moment != Moment::Finished || round > LAST || nobody {
            return Ok(None);
        }
        let start = |seat: usize| {
            let player = self.world.fighter(seat);
            player.here.then(|| Start {
                player: player.number,
                lives: player.lives,
                score: self.scores[seat],
                calls: 1,
                extra: self.extra[seat],
            })
        };
        let setup = Setup {
            round,
            level: self.level,
            random: self.world.random,
            steps: 0,
            players: [start(0), start(1)],
            // Who has not answered yet does not go on.
            gone: [0, 1].map(|seat| {
                let gone = self.world.fighter(seat).gone || self.left[seat] != Left::Nothing;
                gone.then_some(self.scores[seat])
            }),
            continues: self.continues,
            lives_again: self.lives_again,
            joins: self.joins,
            best: Some(self.best),
        };
        Self::new(self.rom, setup).map(Some)
    }

    /// Tells a second player that they can come in, and says whether they do.
    fn call_second(&mut self, held: u8) -> Result<bool, DataError> {
        /// Who comes in, by who the first one is.
        const OTHERS: [u8; 3] = [1, 2, 0];
        const LAST: u16 = 7;
        let mate = &self.world.mate;
        let was = mate.here || mate.gone || mate.counted || self.left[1] != Left::Nothing;
        let Some(lives) = self.joins.filter(|_| !was && self.ground.round != LAST) else {
            return Ok(false);
        };
        let asked = self.left[0] != Left::Nothing;
        let looks = self.screen.call_second(asked, held & button::START != 0);
        if !looks || held & button::START == 0 {
            return Ok(false);
        }
        let number = OTHERS[usize::from(self.world.player.number) % OTHERS.len()];
        self.players[1] = Some(Rules::read(&self.rom, number)?);
        self.world.mate = Fighter { here: true, counted: true, number, ..Fighter::new(lives) };
        self.extra[1] = 0;
        Ok(true)
    }

    fn pass_time(&mut self) {
        let (time, left) = &mut self.time;
        *left -= 1;
        if *left == 0 {
            *left = TIME_STEPS;
            // Not while there is nobody, or if one has just lost the last life.
            let players = [&self.world.player, &self.world.mate];
            if players.iter().any(|it| it.here) && players.iter().all(|it| it.here == it.counted) {
                *time = less(*time);
                self.seen_time = *time;
                if *time == 0 {
                    self.orders.ask(noise::FAREWELL);
                }
            }
        }
    }

    /// Finds the one of the end of the round, or both of them, and their energy.
    fn watch_bosses(&mut self) {
        let others = &self.world.others;
        for (second, boss) in [false, true].into_iter().zip(&mut self.bosses) {
            let is_boss = |other: &Option<Enemy>| {
                other.is_some_and(|enemy| {
                    enemy::ends_round(enemy.kind)
                        && enemy.doing != Doing::Arrive
                        && enemy.is_second() == second
                })
            };
            if self.world.stage.flags & flag::LAST != 0
                && let Some(slot) =
                    boss.map(|(slot, _)| slot).or_else(|| others.iter().position(is_boss))
            {
                let left = others[slot].filter(|enemy| enemy::ends_round(enemy.kind));
                *boss = Some((slot, left.map_or(0, |enemy| enemy.energy)));
            }
        }
    }

    /// A piece of the graphics that the round needs.
    fn unpack(&mut self) -> Result<(), DataError> {
        match self.world.stage.loader.unpack() {
            Some(piece) => self.screen.unpacked(&self.rom, piece),
            None => Ok(()),
        }
    }

    /// The first part of the objects: the picture and the players.
    fn players_part(
        &mut self,
        pads: [Pad; 2],
        joins: bool,
        obstacles: &[Obstacle],
    ) -> Result<(), DataError> {
        self.unpack()?;
        let from = self.camera.place[0];
        let mut around = Around {
            ground: &self.ground,
            obstacles,
            camera: self.camera.pixels(),
            steps: self.steps,
            easy: self.level == 0,
            police: None,
            alone: self.camera.is_busy(&self.world.stage),
        };
        let stage = &mut self.world.stage;
        let mut caller = None;
        if let Some(police) = &mut self.world.police {
            police.view = whole(from);
            around.police = Some(*police);
        } else {
            let players = [&self.world.player, &self.world.mate];
            caller = (0..2).find(|seat| players[*seat].can_call(pads[*seat], &around));
        }
        if caller.is_some() {
            // The picture does not shake any more.
            self.camera.shakes = 0;
            if self.camera.lift.is_none() {
                self.camera.place[1] = 0;
            }
            self.camera.calm();
        }
        let mut advances = false;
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
                // The program moves the picture after the players act, and those who have just lost a life are at no place yet.
                let players = [&self.world.player, &self.world.mate];
                // Nor are those who are counted again in this step.
                let seen = [0, 1].map(|seat| match self.seen[seat] {
                    Some(_) if players[seat].loses_life() => Some(0),
                    None if self.left[seat].counts_again(pads[seat]) || joins && seat == 1 => {
                        Some(0)
                    }
                    seen => seen,
                });
                if self.camera.look(&self.stops, stage, seen, caller.is_some()) {
                    advances = true;
                    self.seen_time = time_for(self.ground.round, self.world.stage.segment);
                    self.time = (self.seen_time, TIME_STEPS);
                }
            }
        }
        self.camera.sail();
        around.camera = self.camera.pixels();
        let (mut stays, mut renews) = ([false; 2], false);
        let mut crashed = false;
        for seat in 0..2 {
            stays[seat] = {
                let Some(rules) = &self.players[seat] else { continue };
                if joins && seat == 1 {
                    come_back(&mut self.world, seat, rules, &around);
                    renews = true;
                    stays[seat] = true;
                    continue;
                }
                if !self.world.fighter(seat).here && self.world.police.is_none() {
                    let Self { rom, screen, ending, best, level, .. } = self;
                    let mut last = Last {
                        left: &mut self.left,
                        world: &mut self.world,
                        continues: &mut self.continues,
                        screen,
                        ending,
                        best,
                        round: self.ground.round,
                        level: *level,
                    };
                    if !last.step(rom, seat, pads[seat])? {
                        stays[seat] = self.left[seat] != Left::Nothing;
                        continue;
                    }
                    self.extra[seat] = 0;
                    let player = self.world.fighter_mut(seat);
                    (player.here, player.counted) = (true, true);
                    (player.lives, player.score) = (self.lives_again, 0);
                    come_back(&mut self.world, seat, rules, &around);
                    renews = true;
                    stays[seat] = true;
                    continue;
                }
                let extra = &mut self.extra[seat];
                let turn = player_part(&mut self.world, seat, rules, extra, pads[seat], &around);
                let shakes = core::mem::take(&mut self.world.fighter_mut(seat).shakes);
                if self.camera.start_shaking(shakes) {
                    crashed = true;
                } else if shakes && !crashed {
                    // It is already shaking, and that is not heard again.
                    self.world.orders.forget(noise::CRASH);
                }
                match turn {
                    Turn::Lost => {
                        let score = in_decimal(self.world.fighter(seat).score);
                        let admitted = self.best.admits(seat, score);
                        self.left[seat] = if admitted { Left::Signs } else { Left::Begins };
                    }
                    Turn::Back => renews = true,
                    _ => {}
                }
                matches!(turn, Turn::Back | Turn::Lost | Turn::Acts { stays: true })
            };
            if caller == Some(seat) {
                let police = Police::called(from, seat == 1, self.camera.lift.is_some());
                (self.world.police, around.police) = (Some(police), Some(police));
                self.screen.keep_colors();
            }
        }
        if advances && self.camera.lift.is_none() {
            show_sign(&mut self.world.others, Enemy::new(ARROW, Doing::Appear));
        }
        if renews {
            // All the time of this part of the round again.
            self.seen_time = time_for(self.ground.round, self.world.stage.segment);
            self.time = (self.seen_time, TIME_STEPS);
        }
        if let ([Some(first), Some(second)], None) = (&self.players, around.police) {
            self.world.touch_each_other([first, second]);
        }
        // What the players do shakes the picture in the same step. What the others do, in the next one.
        if crashed {
            self.camera.shake();
            around.camera = self.camera.pixels();
        }
        let rules = [0, 1].map(|seat| {
            self.players[seat].as_ref().filter(|_| stays[seat] && around.police.is_none())
        });
        self.world.end_players(rules, &around);
        self.scores = [self.world.player.score, self.world.mate.score];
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
        self.world.stage.shakes = self.camera.shakes > 0;
        self.world.move_enemies(&self.enemies, &around);
        self.camera.start_shaking(core::mem::take(&mut self.world.stage.shaken));
        if let Some(police) = &mut self.world.police
            && core::mem::take(&mut police.quakes)
        {
            self.camera.shakes = QUAKE;
        }
        let left = self.camera.pixels()[0];
        self.seen = [&self.world.player, &self.world.mate].map(|player| {
            let x = whole(player.place[0]).wrapping_sub(left).wrapping_add(ORIGIN) as u16;
            player.here.then_some(x)
        });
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
        if self.world.police.is_none() {
            let x = self.camera.pixels()[0];
            for (number, lit) in self.world.others.iter().flatten().filter_map(Enemy::lamp_of_press)
            {
                self.screen.light(&self.rom, number, lit, x)?;
            }
        }
        self.screen.move_planes(&self.camera);
        let players = [&self.world.player, &self.world.mate];
        self.screen.write_bar(&self.rom, players, self.scores, self.seen_time);
        let energies = self.bosses.map(|boss| boss.map(|(_, energy)| energy));
        self.screen.write_bosses(&self.rom, energies)?;
        let letters = match moment {
            Moment::Coming(_) => self.screen.letters[0].clone(),
            Moment::Late(_) => self.screen.letters[1].clone(),
            _ if self.ending => self.screen.letters[2].clone(),
            _ => Vec::new(),
        };
        let Self { rom, enemies, world, camera, .. } = self;
        // Until the players act they stay where they were first put, even if the picture goes up and down.
        let mut camera = *camera;
        if matches!(moment, Moment::Coming(_)) {
            camera.place[1] = self.first_up;
        }
        self.screen.put_sprites(rom, enemies, &letters, world, &camera)
    }

    /// Whether a player has come from above and is still in the air.
    pub fn is_coming_in(&self) -> bool {
        let coming = |player: &Fighter| player.returning && player.state == State::Fall;
        [&self.world.player, &self.world.mate].into_iter().any(coming)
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
