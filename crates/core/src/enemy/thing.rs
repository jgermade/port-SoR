//! What is not alive: weapons, what lies on the floor to be taken, what can be broken, and shadows.
//!
//! In the program they are objects like the enemies, with the same places for the same things. Some places have another
//! meaning here: [`Enemy::timer`] is how many times a weapon was taken, or what something that can be taken gives, and
//! [`Enemy::second_timer`] is what its holder says, see [`order`].

use super::{
    DEPTH, Doing, Enemy, HEIGHT, LAST, LIFT, Rules, Scene, Touch, Who, X, beach, boss, bridge,
    clawed, factory, fiery, lift, set_whole, shutter, strongman, twins, whole,
};
use crate::{
    DataError,
    ground::Floor,
    orders::noise,
    player::{Around, ENERGY, Fighter, Slot, one_more},
    police,
    rom::Rom,
};
use core::ops::Range;

/// The kinds of things.
pub mod kind {
    /// It can be thrown.
    pub const KNIFE: u8 = 0x08;
    /// It breaks once, and then stabs.
    pub const BOTTLE: u8 = 0x09;
    /// The first one that is used with both hands.
    pub const BAT: u8 = 0x0A;
    /// The second one.
    pub const PIPE: u8 = 0x0B;
    /// It is thrown, and nobody can do anything inside its cloud. The puffs of the cloud are of this kind too.
    pub const PEPPER: u8 = 0x0C;
    /// It can be broken, and its pieces are of the same kind.
    pub const BARREL: u8 = 0x11;
    /// The wind takes it along the street.
    pub const PAPER: u8 = 0x12;
    /// It is lit all the time, or only while there is wind.
    pub const LAMP: u8 = 0x13;
    /// Water that falls again and again.
    pub const DRIP: u8 = 0x14;
    /// It flies away when it is hit.
    pub const CONE: u8 = 0x19;
    /// It brings papers when the picture gets to some places. It is not seen.
    pub const WIND: u8 = 0x4D;
    /// A piece of a bottle.
    pub const SHARD: u8 = 0x1E;
    /// It gives points.
    pub const GOLD: u8 = 0x3F;
    /// It gives fewer points.
    pub const MONEY: u8 = 0x40;
    /// It gives all the energy.
    pub const BEEF: u8 = 0x47;
    /// What is under something that is in the air.
    pub const SHADOW: u8 = 0x4A;
    /// It says that the street goes on.
    pub const ARROW: u8 = 0x48;
    /// Where a hit has touched somebody.
    pub const SPARK: u8 = 0x49;
    /// It gives some energy.
    pub const APPLE: u8 = 0x4B;
    /// It gives a life.
    pub const LIFE: u8 = 0x4C;
    /// The police can be called once more.
    pub const CALL: u8 = 0x4F;
}
use kind::*;

/// What a weapon finds in [`Enemy::second_timer`].
pub mod order {
    /// Nobody has it.
    pub const NONE: u8 = 0;
    /// Somebody has it.
    pub const TAKEN: u8 = 1;
    /// It falls from the hands of its holder.
    pub const DROPPED: u8 = 2;
    /// Its holder throws it.
    pub const THROWN: u8 = 3;
}

/// The numbers of the objects where the program looks for a free place, in its order.
pub(crate) const HANDS: Range<usize> = 32..40;
pub(super) const SIGNS: Range<usize> = 48..66;
pub(super) const PIECES: Range<usize> = 40..48;
/// From the last one to the first one.
pub(super) const ANY: Range<usize> = 0..48;

/// A weapon that was dropped this number of times vanishes.
const WORN: u8 = 3;
/// The table of animations of each kind.
pub(super) const ANIMATIONS: [(u8, u32); 21] = [
    (KNIFE, 0x6_FA06),
    (BOTTLE, 0x6_FC1A),
    (BROKEN, 0x6_FCAE),
    (BAT, 0x6_FA9A),
    (PIPE, 0x6_FB5A),
    (PEPPER, 0x6_FD42),
    (BARREL, 0x6_CCE8),
    (PAPER, PAPERS),
    (LAMP, 0x6_D2E6),
    (DRIP, 0x6_D2A6),
    (CONE, 0x6_D25E),
    (WIND, PAPERS),
    (SHARD, 0x6_FD42),
    (GOLD, 0x7_222C),
    (MONEY, 0x7_223C),
    (BEEF, 0x6_F2B0),
    (APPLE, 0x6_F2C0),
    (LIFE, 0x6_F2D0),
    (CALL, 0x6_F2E0),
    (ARROW, 0x6_F06E),
    (SPARK, 0x6_F0A2),
];
const PAPERS: u32 = 0x6_D32E;
/// A bottle that is broken has other animations. No object is of this kind.
pub(super) const BROKEN: u8 = 0xFF;
const SHADOWS: u32 = 0x6_F0CC;
/// Where the cells of the shadows, the arrow and the sparks begin.
pub(super) const COMMON_CELLS: u16 = 0x6E0;
/// Where a weapon is from the one who has it, by animation and frame: along, up, and its own animation, with a bit that
/// tells something else.
const IN_HANDS: u32 = 0x5FC8;
const IN_HANDS_OF_ENEMIES: u32 = 0x60A0;
/// The first animation of each one that has a weapon.
const FIRST: u8 = 0x28;
const FIRST_OF_ENEMIES: u8 = 0x1C;
const FRAMES: usize = 8;
/// The heights of the floor where a weapon stops, by round.
const FLOORS: [i16; 8] = [160, 160, 160, 160, 160, 160, 136, 168];
/// What something that is broken leaves: its number is an index here.
const LEFT: [u8; 12] = [0, BEEF, APPLE, LIFE, CALL, KNIFE, BOTTLE, BAT, PIPE, PEPPER, GOLD, MONEY];
/// The pieces of a barrel: speed along and up, animation, and from where.
const PARTS: u32 = 0x6BD8;
const PART: u32 = 10;
const PART_PLACES: u32 = 0x6BD4;
/// Where the puffs of a cloud are, from where the pepper fell.
const PUFFS: u32 = 0x63C4;
/// How high the lamps are, by their color.
const LAMP_HEIGHTS: u32 = 0x6E06;
/// Where the papers begin: from the picture, across the street, up, and which one.
const GUST: u32 = 0x6F1E;
/// The places of the right side of the picture where the wind begins. They end with one below 0.
const WINDS: u32 = 0x6F3E;
/// Points, which the program keeps in decimal digits.
const POINTS: u32 = 0x1_0DDE;
const POINTS_OF_GOLD: u8 = 0x0E;
const POINTS_OF_MONEY: u8 = 0x0A;

type Held = [[i8; 3]; FRAMES];

/// What the ROM says about the things.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Things {
    /// By player, for each animation.
    in_hands: [[Held; 7]; 3],
    in_hands_of_enemies: [Held; 8],
    /// Speed along and up, animation, and place along.
    parts: [([i32; 2], u8, i16); 10],
    puffs: [[i16; 2]; 8],
    lamps: [i16; 4],
    gust: [[i16; 4]; 4],
    winds: [i16; 6],
    /// What each number in [`Enemy::points`] means.
    points: [u32; 26],
}

impl Things {
    pub fn read(rom: &Rom) -> Result<Self, DataError> {
        let byte = |address| rom.u8(address).ok_or(DataError { address });
        let word = |address| rom.u16(address).ok_or(DataError { address });
        let long = |address| rom.u32(address).ok_or(DataError { address });
        let held = |start: u32| {
            let mut all = [[0; 3]; FRAMES];
            for (at, held) in (start..).step_by(3).zip(&mut all) {
                *held = [byte(at)? as i8, byte(at + 1)? as i8, byte(at + 2)? as i8];
            }
            Ok::<_, DataError>(all)
        };
        let points = |number: u32| {
            let digits = long((POINTS + 4 * number) - 4)? & 0xFF_FFFF;
            Ok((0..6).rev().fold(0, |sum, i| sum * 10 + (digits >> (4 * i) & 0xF)))
        };
        let mut all = Self::default();
        for (number, amount) in (0..).zip(&mut all.points) {
            *amount = points(number)?;
        }
        for (player, animations) in (0..).zip(&mut all.in_hands) {
            for (i, animation) in (0..).zip(animations) {
                let list = IN_HANDS + u32::from(word(IN_HANDS + 2 * i)?);
                *animation = held(list + u32::from(byte(list + player)?))?;
            }
        }
        for (i, animation) in (0..).zip(&mut all.in_hands_of_enemies) {
            let list = u32::from(word(IN_HANDS_OF_ENEMIES + 2 * i)?);
            *animation = held(IN_HANDS_OF_ENEMIES + list)?;
        }
        for (i, height) in (0..).zip(&mut all.lamps) {
            *height = word(LAMP_HEIGHTS + 2 * i)? as i16;
        }
        for (i, wind) in (0..).zip(&mut all.winds) {
            *wind = word(WINDS + 2 * i)? as i16;
        }
        for (i, part) in (0..).zip(all.gust.as_flattened_mut()) {
            *part = word(GUST + 2 * i)? as i16;
        }
        for (i, part) in (0..).zip(&mut all.parts) {
            let at = PARTS + PART * i;
            let place = byte(PART_PLACES + u32::from(byte(at + 9)?))?;
            *part = ([long(at)? as i32, long(at + 4)? as i32], byte(at + 8)?, place.into());
        }
        for (i, puff) in (0..).zip(&mut all.puffs) {
            *puff = [word(PUFFS + 4 * i)? as i16, word(PUFFS + 4 * i + 2)? as i16];
        }
        Ok(all)
    }

    /// Gives points. There are six digits for them.
    pub fn reward(&self, number: u8, player: &mut Fighter) {
        const MOST: u32 = 999_900;
        let points = self.points.get(usize::from(number)).copied().unwrap_or(0);
        player.score += points;
        if player.score >= 1_000_000 {
            player.score = MOST;
        }
    }
}

/// The animations of the shadows go with the others.
pub(super) fn tables() -> impl Iterator<Item = (u8, u32)> {
    ANIMATIONS
        .into_iter()
        .chain(police::ANIMATIONS)
        .chain(beach::ANIMATIONS)
        .chain(bridge::ANIMATIONS)
        .chain(factory::ANIMATIONS)
        .chain(lift::ANIMATIONS)
        .chain([
            (SHADOW, SHADOWS),
            (shutter::KIND, shutter::ANIMATIONS),
            (boss::KIND, boss::ANIMATIONS),
            (boss::BOOMERANG, boss::ANIMATIONS),
            (fiery::KIND, fiery::ANIMATIONS),
            (fiery::FIRE, fiery::ANIMATIONS),
            (clawed::KIND, clawed::ANIMATIONS),
            (clawed::CLAWS, clawed::ANIMATIONS),
            (clawed::ECHO, clawed::ANIMATIONS),
            (twins::KIND, twins::ANIMATIONS),
            (strongman::KIND, strongman::ANIMATIONS),
            (strongman::ARMS, strongman::ANIMATIONS),
        ])
}

/// Whether a kind is one of those that are here.
pub fn is_thing(kind: u8) -> bool {
    !boss::is_here(kind)
        && !strongman::is_here(kind)
        && kind != BROKEN
        && kind != shutter::KIND
        && !police::ANIMATIONS.iter().any(|(of, _)| *of == kind)
        && tables().any(|(of, _)| of == kind)
}

/// Whether the cells of a kind go from [`COMMON_CELLS`] on.
pub(super) fn has_common_cells(kind: u8) -> bool {
    matches!(kind, SHADOW | ARROW | SPARK)
}

/// Whether a kind is something that is taken to use it.
pub(crate) fn is_weapon(kind: u8) -> bool {
    (KNIFE..=PEPPER).contains(&kind)
}

/// Whether a kind is something that is taken and vanishes.
pub(crate) fn is_prize(kind: u8) -> bool {
    matches!(kind, GOLD | MONEY | BEEF | APPLE | LIFE | CALL)
}

/// What the values of the program are for each kind.
pub(super) fn own(kind: u8) -> &'static [(u8, Doing)] {
    use Doing::*;
    match kind {
        KNIFE | BOTTLE | BAT | PIPE => &[
            (0, Appear),
            (1, Lie),
            (2, Drop),
            (3, Fly),
            (4, Carried),
            (5, Blink),
            (6, Bounce),
            (7, Vanish),
        ],
        PEPPER => &[
            (0, Appear),
            (1, Lie),
            (2, Drop),
            (3, Fly),
            (4, Carried),
            (5, Blink),
            (6, Burst),
            (7, FirstPuff),
            (8, Puff),
        ],
        BARREL => &[(0, Appear), (1, Lie), (2, Drop), (3, Break), (4, Vanish)],
        PAPER => &[(0, Appear), (1, Lie), (2, Fly), (3, Rest)],
        LAMP => &[(0, Appear), (1, Lie)],
        DRIP => &[(0, Appear), (1, Lie), (2, Show), (3, Shown), (4, Drop), (5, Burst), (6, Vanish)],
        CONE => &[(0, Appear), (1, Lie), (2, Drop)],
        WIND => &[(0, Appear), (1, Lie), (2, FirstPuff), (3, Puff), (4, Rest), (5, Hidden)],
        SHARD => &[(0, Appear), (1, Drop)],
        SHADOW | SPARK => &[(0, Appear), (1, Lie)],
        ARROW => &[(0, Appear), (1, Show), (2, Shown), (3, Hidden), (4, Rest)],
        kind if is_prize(kind) => &[(0, Appear), (1, Drop), (2, Lie)],
        kind if bridge::is_here(kind) => bridge::OWN,
        kind if factory::is_here(kind) => factory::own(kind),
        kind if lift::is_here(kind) => lift::own(kind),
        kind => beach::own(kind),
    }
}

/// The first free place. The object that acts is out of the list, and its place is not free.
pub(crate) fn free(
    others: &[Option<Enemy>],
    acting: Option<Slot>,
    mut places: impl Iterator<Item = usize>,
) -> Option<usize> {
    places.find(|i| {
        others.get(*i).is_some_and(Option::is_none) && acting.map(usize::from) != Some(*i)
    })
}

/// Puts a shadow below somebody. The program does this after each one acts, and the shadow goes away if they are on the
/// floor.
pub(crate) fn cast_shadow(others: &mut [Option<Enemy>], players: [&mut Fighter; 2], whose: Who) {
    const LAST: Slot = 48;
    let [first, second] = players;
    let place = free(others, None, HANDS);
    let in_front = match whose {
        Who::Player(0) => first.in_front,
        Who::Player(_) => second.in_front,
        Who::Other(slot) => others[usize::from(slot)].is_some_and(|other| other.in_front),
    };
    let has_it = match whose {
        Who::Player(0) => &mut first.shadow,
        Who::Player(_) => &mut second.shadow,
        Who::Other(slot) => match &mut others[usize::from(slot)] {
            Some(object) if slot < LAST && !object.no_shadow => &mut object.shadow,
            _ => return,
        },
    };
    if let Some(place) = place.filter(|_| !*has_it) {
        *has_it = true;
        let shadow = Enemy { toucher: Some(whose), in_front, ..Enemy::new(SHADOW, Doing::Appear) };
        others[place] = Some(shadow);
    }
}

/// Puts something that only is seen, if there is a place.
pub(crate) fn show_sign(others: &mut [Option<Enemy>], sign: Enemy) {
    if let Some(place) = free(others, None, SIGNS) {
        others[place] = Some(sign);
    }
}

pub(super) fn shift(place: &mut i32, pixels: i16) {
    set_whole(place, whole(*place).wrapping_add(pixels));
}

impl Enemy {
    fn put(kind: u8, place: [i32; 3]) -> Self {
        Self {
            // The program only copies the pixels.
            place: place.map(|at| i32::from(whole(at)) << 16),
            ..Self::new(kind, Doing::Appear)
        }
    }

    /// Begins an animation by its place in the table.
    pub(super) fn show(&mut self, rules: &Rules, animation: u8) {
        (self.animation, self.frame) = (animation, 0);
        if let Some((steps, boxes)) = rules.action(self.look(), animation) {
            (self.steps, self.left_steps) = (*steps, *steps);
            if let Some(Some(boxes)) = boxes.first() {
                self.boxes = *boxes;
            }
        }
    }

    pub(super) fn advance_all(&mut self) {
        for (place, speed) in self.place.iter_mut().zip(self.speed) {
            *place = place.wrapping_add(speed);
        }
    }

    /// A spark, which is there for one frame.
    fn shine(&mut self, rules: &Rules) -> bool {
        if self.doing == Doing::Appear {
            self.show(rules, 0);
            self.frame = u8::from(self.timer != 0);
            self.doing = Doing::Lie;
            return true;
        }
        self.left_steps = self.left_steps.wrapping_sub(1);
        self.left_steps != 0
    }

    /// The arrow, which blinks until the picture moves.
    fn point(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        let around = scene.around;
        const TIMES: u8 = 4;
        const DEPTH_IN_PICTURE: i16 = 113;
        let last = around.ground.round == LAST;
        if self.doing == Doing::Appear {
            (self.in_front, self.on_screen) = (true, true);
            self.pace = around.camera[0] as u16;
            let x = if last { 40 } else { 240 };
            self.place = [x, DEPTH_IN_PICTURE, 0].map(|at| i32::from(at) << 16);
            self.show(rules, if last { 2 } else { 0 });
            self.doing = Doing::Show;
            return true;
        }
        if self.doing == Doing::Show {
            self.timer = TIMES;
            scene.orders.ask(noise::ARROW);
            (self.doing, self.left_steps, self.visible) = (Doing::Shown, 12, true);
            return true;
        }
        self.left_steps = self.left_steps.wrapping_sub(1);
        if self.left_steps != 0 {
            return true;
        }
        match self.doing {
            Doing::Shown => {
                (self.doing, self.left_steps, self.visible) = (Doing::Hidden, 6, false);
            }
            Doing::Hidden if self.timer != 0 => {
                self.timer -= 1;
                scene.orders.ask(noise::ARROW);
                (self.doing, self.left_steps, self.visible) = (Doing::Shown, 12, true);
            }
            Doing::Hidden => {
                self.timer = u8::MAX;
                if self.pace != around.camera[0] as u16 {
                    return false;
                }
                (self.doing, self.left_steps) = (Doing::Rest, 48);
            }
            _ => self.doing = Doing::Show,
        }
        true
    }

    fn vanish(&mut self, scene: &mut Scene) -> bool {
        self.stop_being_thrown(scene);
        false
    }

    /// What it does in a step. Says whether it is still there.
    pub(super) fn act_as_thing(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        if beach::is_here(self.kind) {
            return self.act_at_beach(rules, scene);
        }
        if bridge::is_here(self.kind) {
            return self.act_on_bridge(rules, scene);
        }
        if factory::is_here(self.kind) {
            return self.act_in_factory(rules, scene);
        }
        if lift::is_here(self.kind) {
            return self.act_in_lift(rules, scene);
        }
        // In some rounds the street has things that would cover them.
        const COVERED: [bool; 8] = [false, true, false, true, true, true, false, false];
        let is_scenery = matches!(self.kind, BARREL | PAPER | LAMP | DRIP | CONE | WIND);
        if self.doing == Doing::Appear && !has_common_cells(self.kind) && !is_scenery {
            self.in_front |= COVERED[usize::from(scene.around.ground.round)];
        }
        self.behind |= is_weapon(self.kind);
        let stays = match self.kind {
            BARREL => self.barrel(rules, scene),
            CONE => self.cone(rules, scene),
            PAPER => return self.paper(rules, scene),
            LAMP => {
                self.lamp(rules, scene.stage.wind);
                return true;
            }
            DRIP => {
                self.drip(rules, scene.around);
                return true;
            }
            WIND => return self.wind(rules, scene),
            SHADOW => return self.be_a_shadow(rules, scene),
            SPARK => return self.shine(rules),
            ARROW => return self.point(rules, scene),
            SHARD => {
                if self.doing == Doing::Appear {
                    self.appear(rules, Doing::Drop, 4)
                } else {
                    self.speed[HEIGHT] = self.speed[HEIGHT].wrapping_add(0x8800);
                    self.advance_all();
                    self.floor(scene.around, [0; 3]).0 == Floor::Air
                }
            }
            kind if is_prize(kind) => {
                let stays = self.prize(rules, scene);
                if self.second_timer != 0 {
                    self.give(rules, scene.fighter(self.holder));
                    scene.orders.ask(match self.kind {
                        BEEF | APPLE => noise::FOOD,
                        LIFE => noise::LIFE,
                        _ => noise::PRIZE,
                    });
                    return false;
                }
                stays
            }
            _ => self.weapon(rules, scene),
        };
        if !matches!(self.kind, BOTTLE | BARREL | CONE) {
            self.contact = 0;
        }
        let taken = self.second_timer == order::TAKEN && !is_prize(self.kind);
        stays && (taken && self.kind != BARREL || !self.is_left_behind(scene))
    }

    /// The program forgets what is left behind.
    pub(super) fn is_left_behind(&self, scene: &Scene) -> bool {
        let x = whole(self.place[X]) as u16;
        let camera = scene.around.camera[0] as u16;
        if scene.around.ground.round == LAST {
            camera.wrapping_add(360) < x
        } else {
            camera.wrapping_sub(96) >= x
        }
    }

    fn appear(&mut self, rules: &Rules, next: Doing, animation: u8) -> bool {
        self.no_shadow = true;
        self.show(rules, animation);
        self.doing = next;
        true
    }

    fn weapon(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        match self.doing {
            Doing::Appear => {
                self.strength = match self.kind {
                    KNIFE => 5,
                    BOTTLE => 3,
                    PEPPER => 2,
                    _ => 4,
                };
                if self.kind == KNIFE {
                    self.stop_being_thrown(scene);
                }
                // The puffs already have their animation.
                let puff = self.animation;
                if self.kind != PEPPER || puff == 0 {
                    return self.appear(rules, Doing::Lie, 0);
                }
                self.timer = WORN;
                if puff == 4 {
                    return self.appear(rules, Doing::FirstPuff, puff);
                }
                self.animated = true;
                self.be_thrown(scene);
                self.appear(rules, Doing::Puff, puff)
            }
            Doing::Lie => {
                self.lie(rules, scene);
                true
            }
            Doing::Drop if self.kind == PEPPER => {
                if self.contact == 0 {
                    self.speed[HEIGHT] = self.speed[HEIGHT].wrapping_add(0xA800);
                    if self.floor(scene.around, [0; 3]).0 == Floor::Air {
                        self.advance_all();
                        return true;
                    }
                }
                self.burst(scene);
                true
            }
            Doing::Drop => {
                self.stop_being_thrown(scene);
                self.speed[HEIGHT] = self.speed[HEIGHT].wrapping_add(0x8800);
                let (floor, level) = self.floor(scene.around, [0; 3]);
                if floor == Floor::Air {
                    self.advance_all();
                    return true;
                }
                if level != 0 {
                    set_whole(&mut self.place[HEIGHT], level as i16);
                } else if !self.reaches_floor(scene) {
                    return true;
                }
                self.stop_falling();
                self.speed = [0; 3];
                (self.animation, self.frame) = (0, 0);
                true
            }
            Doing::Fly => self.fly_as_weapon(rules, scene),
            Doing::Carried => self.be_carried_by(rules, scene),
            Doing::Blink | Doing::FirstPuff => {
                self.part = self.part.wrapping_sub(1);
                self.part != 0
            }
            Doing::Bounce => {
                self.speed[HEIGHT] = self.speed[HEIGHT].wrapping_add(0x9800);
                self.advance_all();
                if self.floor(scene.around, [0; 3]).0 != Floor::Air && self.reaches_floor(scene) {
                    self.timer = WORN;
                    self.stop_falling();
                }
                true
            }
            Doing::Burst => self.spread(rules, scene),
            Doing::Puff => self.frame != 4 || self.vanish(scene),
            Doing::Vanish => self.vanish(scene),
            _ => true,
        }
    }

    /// It stops at the height that each round has for this.
    fn reaches_floor(&mut self, scene: &Scene) -> bool {
        let floor = FLOORS[usize::from(scene.around.ground.round) % FLOORS.len()];
        let reaches = (floor as u16) < whole(self.place[HEIGHT]) as u16;
        if reaches {
            set_whole(&mut self.place[HEIGHT], floor);
        }
        reaches
    }

    fn stop_falling(&mut self) {
        self.doing = Doing::Lie;
    }

    /// On the floor, until somebody takes it.
    fn lie(&mut self, rules: &Rules, scene: &mut Scene) {
        if self.timer >= WORN {
            (self.animated, self.part, self.doing) = (true, 16, Doing::Blink);
            return self.show(rules, 0x14);
        }
        if self.second_timer == order::TAKEN {
            self.timer += 1;
            self.doing = Doing::Carried;
            self.be_in_hands(rules, scene);
            return;
        }
        self.second_timer = order::NONE;
        let (floor, level) = self.floor(scene.around, [0; 3]);
        let x = whole(self.place[X]);
        match floor {
            Floor::Air => {}
            Floor::ToRight => set_whole(&mut self.place[X], x + 1),
            Floor::ToLeft => set_whole(&mut self.place[X], x - 1),
            Floor::Still => {
                if scene.around.ground.round == LIFT && matches!(level, 0 | 96) {
                    set_whole(&mut self.place[HEIGHT], FLOORS[usize::from(LIFT)]);
                }
            }
        }
    }

    fn fly_as_weapon(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        let end = if self.kind == PEPPER { Doing::Burst } else { Doing::Vanish };
        if !(112..464).contains(&self.screen[0]) {
            return self.vanish(scene);
        }
        let touched = self.touch(rules, scene) != Touch::None;
        if touched && matches!(self.toucher, Some(Who::Player(_))) && end == Doing::Vanish {
            scene.fighter(self.toucher).message = 1;
        }
        let in_air = self.floor(scene.around, [0; 3]).0 == Floor::Air;
        if !touched && self.contact == 0 && in_air {
            self.advance_all();
            return true;
        }
        if end == Doing::Burst {
            self.burst(scene);
            return true;
        }
        self.doing = end;
        if !touched && self.contact == 0 {
            self.doing = Doing::Bounce;
            self.speed[X] = self.speed[X].wrapping_neg() >> 2;
        }
        self.stop_being_thrown(scene);
        true
    }

    /// The pepper falls, and its cloud begins.
    fn burst(&mut self, scene: &mut Scene) {
        (self.visible, self.doing, self.part) = (false, Doing::Burst, 1);
        if let Some(place) = free(scene.others, Some(scene.index), HANDS) {
            let puff = Self { animation: 4, part: 4, ..Self::put(PEPPER, self.place) };
            scene.others[place] = Some(puff);
        }
        self.stop_being_thrown(scene);
    }

    fn spread(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        self.part = self.part.wrapping_sub(1);
        if self.part != 0 {
            return true;
        }
        self.part = 2;
        let Some(place) = free(scene.others, Some(scene.index), ANY.rev()) else { return true };
        let number = usize::from(self.puffs);
        let [x, up] = rules.things.puffs[number];
        let mut puff = Self { animation: 6, ..Self::put(PEPPER, self.place) };
        set_whole(&mut puff.place[X], whole(self.place[X]) + x);
        set_whole(&mut puff.place[HEIGHT], whole(self.place[HEIGHT]) + up);
        scene.others[place] = Some(puff);
        if number == rules.things.puffs.len() - 1 {
            return false;
        }
        self.puffs += 1;
        true
    }

    /// In the hands of somebody, who can throw it.
    fn be_carried_by(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        let thrown = self.second_timer == order::THROWN;
        let right = self.animation & 2 == 0;
        match self.kind {
            KNIFE if thrown => {
                let by_player = matches!(self.holder, Some(Who::Player(_)));
                // The two sides of the knife are not the same for all.
                let right = right != by_player;
                let [x, speed] = if right { [48, 16] } else { [-48, -16] };
                self.leave_hands(x);
                set_whole(&mut self.speed[X], speed);
                self.animation = if right { 4 } else { 6 };
                (self.doing, self.second_timer) = (Doing::Fly, order::NONE);
                if by_player {
                    self.be_thrown(scene);
                }
                return true;
            }
            PEPPER if thrown => {
                let [x, speed] = if right { [48, 6] } else { [-48, -6] };
                self.leave_hands(x);
                set_whole(&mut self.speed[X], speed);
                set_whole(&mut self.speed[HEIGHT], -3);
                self.doing = Doing::Drop;
                self.be_thrown(scene);
                return true;
            }
            BOTTLE if self.contact != 0 && !self.broken => {
                self.broken = true;
                scene.orders.ask(noise::BREAK);
                for (x, up) in [(3, -6), (4, -7), (-4, -7)] {
                    let Some(place) = free(scene.others, Some(scene.index), PIECES) else { break };
                    let mut shard = Self::put(SHARD, self.place);
                    set_whole(&mut shard.speed[X], if right { -x } else { x });
                    set_whole(&mut shard.speed[HEIGHT], up);
                    scene.others[place] = Some(shard);
                }
            }
            _ => {}
        }
        self.be_in_hands(rules, scene)
    }

    fn leave_hands(&mut self, x: i16) {
        let [along, height] = [X, HEIGHT].map(|i| whole(self.place[i]));
        set_whole(&mut self.place[X], along + x);
        set_whole(&mut self.place[HEIGHT], height + 16);
    }

    /// Goes with the hands of its holder. Says whether it is still there.
    fn be_in_hands(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        scene.turn_to_who(self.holder);
        let holder = match self.holder {
            Some(Who::Other(slot)) => scene.others[usize::from(slot)],
            _ => None,
        };
        match self.second_timer {
            order::NONE => {
                self.doing = Doing::Lie;
                let height = match self.holder {
                    Some(Who::Player(_)) => whole(scene.player.place[HEIGHT]),
                    _ => holder.map_or(0, |holder| whole(holder.place[HEIGHT])),
                };
                set_whole(&mut self.place[HEIGHT], height);
                self.stop_being_thrown(scene);
                return true;
            }
            order::DROPPED => {
                (self.visible, self.second_timer) = (true, order::NONE);
                self.doing = Doing::Drop;
                set_whole(&mut self.speed[HEIGHT], 2);
                self.stop_being_thrown(scene);
                return true;
            }
            _ => {}
        }
        if !matches!(self.holder, Some(Who::Player(_))) {
            self.go_with(rules, holder.as_ref());
            return true;
        }
        if scene.player.weapon != Some(scene.index) {
            return self.vanish(scene);
        }
        let player = &scene.player;
        let animation = player.animation.checked_sub(FIRST);
        let lists = &rules.things.in_hands[usize::from(scene.player.number)];
        let list = animation.and_then(|animation| lists.get(usize::from(animation / 4)));
        self.visible = list.is_some();
        let held = list.and_then(|list| list.get(usize::from(player.frame)));
        let Some([x, up, look]) = held.copied() else {
            self.stop_being_thrown(scene);
            return true;
        };
        let left = player.animation & 2 != 0;
        let turned = if self.kind == PEPPER { 0 } else { look as u8 & 0x7E };
        self.animation = turned ^ u8::from(left) << 1;
        let x = i16::from(if left { x.wrapping_neg() } else { x });
        set_whole(&mut self.place[X], whole(player.place[X]) + x);
        set_whole(&mut self.place[HEIGHT], whole(player.place[HEIGHT]) + i16::from(up));
        set_whole(&mut self.place[DEPTH], whole(player.place[DEPTH]));
        scene.player.behind |= look < 0;
        if look & 1 == 0 {
            self.stop_being_thrown(scene);
            return true;
        }
        // It hits now.
        let touch = self.touch(rules, scene);
        if touch != Touch::None {
            self.contact = touch.code();
            if matches!(self.toucher, Some(Who::Player(_))) {
                scene.fighter(self.toucher).message = 1;
            }
        }
        self.be_thrown(scene);
        true
    }

    fn go_with(&mut self, rules: &Rules, holder: Option<&Self>) {
        let Some(holder) = holder else {
            (self.place, self.visible) = (self.place.map(|at| at & 0xFFFF), false);
            return;
        };
        for i in [X, DEPTH, HEIGHT] {
            set_whole(&mut self.place[i], whole(holder.place[i]));
        }
        let animation = (holder.animation & !2).checked_sub(FIRST_OF_ENEMIES);
        self.visible = animation.is_some();
        let lists = &rules.things.in_hands_of_enemies;
        let list = animation.and_then(|animation| lists.get(usize::from(animation / 4)));
        let held = list.and_then(|list| list.get(usize::from(holder.frame)));
        let Some([x, up, look]) = held.copied() else { return };
        let left = holder.animation & 2 != 0;
        let x = i16::from(if left { x.wrapping_neg() } else { x });
        let place = |i: usize, far: i16| whole(holder.place[i]) + far;
        set_whole(&mut self.place[X], place(X, x));
        set_whole(&mut self.place[HEIGHT], place(HEIGHT, up.into()));
        set_whole(&mut self.place[DEPTH], place(DEPTH, if look & 1 != 0 { 1 } else { -1 }));
        self.animation = (look as u8 ^ u8::from(left) << 1) & !1;
    }

    fn prize(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        match self.doing {
            Doing::Appear => {
                self.timer = match self.kind {
                    BEEF => 0,
                    APPLE => 1,
                    LIFE => 2,
                    CALL => 3,
                    GOLD => 4,
                    _ => 5,
                };
                self.appear(rules, Doing::Drop, 0);
                self.stop_being_thrown(scene);
            }
            Doing::Drop => {
                if self.floor(scene.around, [0; 3]).0 == Floor::Air {
                    set_whole(&mut self.speed[HEIGHT], 3);
                    self.advance_all();
                } else {
                    self.doing = Doing::Lie;
                }
            }
            _ => {}
        }
        true
    }

    fn give(&self, rules: &Rules, player: &mut Fighter) {
        const SOME: i16 = 20;
        match self.kind {
            BEEF => player.energy = ENERGY,
            APPLE => player.energy = (player.energy + SOME).min(ENERGY),
            LIFE => player.lives = one_more(player.lives),
            CALL => player.calls = one_more(player.calls),
            GOLD => rules.things.reward(POINTS_OF_GOLD, player),
            _ => rules.things.reward(POINTS_OF_MONEY, player),
        }
    }

    fn barrel(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const HEIGHT_OF_ALL: i16 = 160;
        match self.doing {
            Doing::Appear => {
                self.appear(rules, Doing::Lie, 0);
                if self.done != 0 {
                    // It is a piece of another one.
                    (self.animation, self.doing) = (self.done, Doing::Drop);
                } else {
                    self.solid = true;
                    set_whole(&mut self.place[HEIGHT], HEIGHT_OF_ALL);
                }
                true
            }
            Doing::Lie => {
                match self.touch(rules, scene) {
                    Touch::Struck | Touch::Thrown(true) => self.be_broken(rules, scene),
                    Touch::Near => self.forget_toucher(scene),
                    _ => {}
                }
                true
            }
            Doing::Drop => self.fall_as_piece(scene),
            _ => {
                self.blinks.1 = self.blinks.1.wrapping_sub(1);
                if self.blinks.1 != 0 {
                    return true;
                }
                if self.doing != Doing::Break {
                    return false;
                }
                (self.blinks.1, self.doing) = (8, Doing::Vanish);
                true
            }
        }
    }

    /// A piece of something falls. Says whether it is still there.
    pub(super) fn fall_as_piece(&mut self, scene: &Scene) -> bool {
        self.advance_all();
        self.speed[HEIGHT] = self.speed[HEIGHT].wrapping_add(0xF000);
        self.floor(scene.around, [0; 3]).0 == Floor::Air
    }

    fn be_broken(&mut self, rules: &Rules, scene: &mut Scene) {
        self.solid = false;
        scene.orders.ask(noise::BREAK);
        self.leave(scene);
        (self.blinks.1, self.doing, self.animated) = (10, Doing::Break, true);
        let mut place = self.place;
        shift(&mut place[X], -12);
        shift(&mut place[DEPTH], 4);
        for ([along, up], look, x) in rules.things.parts {
            let Some(free) = free(scene.others, Some(scene.index), PIECES) else {
                // There are fewer places than pieces, so this always happens.
                return self.forget_toucher(scene);
            };
            shift(&mut place[HEIGHT], -8);
            let mut piece = Self::put(BARREL, place);
            set_whole(&mut piece.place[X], whole(place[X]) + x);
            (piece.speed, piece.done, piece.in_front) = ([along, 0, up], look, true);
            scene.others[free] = Some(piece);
        }
    }

    /// It stands in the street, until somebody hits it.
    fn cone(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        const HEIGHT_OF_ALL: i16 = 160;
        match self.doing {
            Doing::Appear => {
                self.appear(rules, Doing::Lie, 0);
                self.solid = true;
                set_whole(&mut self.place[HEIGHT], HEIGHT_OF_ALL);
            }
            Doing::Lie => match self.touch(rules, scene) {
                Touch::Struck | Touch::Thrown(true) => {
                    self.solid = false;
                    self.leave(scene);
                    let left = self.is_hit_to_left(scene);
                    let (speed, animation) = if left { (-4, 2) } else { (4, 4) };
                    set_whole(&mut self.speed[X], speed);
                    set_whole(&mut self.speed[HEIGHT], -9);
                    self.show(rules, animation);
                    (self.doing, self.blinks.1, self.animated) = (Doing::Drop, 24, true);
                    scene.orders.ask(noise::CONE);
                }
                Touch::Near => self.forget_toucher(scene),
                _ => {}
            },
            _ => {
                self.blinks.1 = self.blinks.1.wrapping_sub(1);
                if self.blinks.1 == 0 {
                    return false;
                }
                let up = self.speed[HEIGHT] < 0;
                let more = if up { 0xE800 } else { 0x1_8000 };
                self.speed[HEIGHT] = self.speed[HEIGHT].wrapping_add(more);
                self.advance_all();
                if self.floor(scene.around, [0; 3]).0 != Floor::Air {
                    self.speed[HEIGHT] = -4 << 16;
                }
            }
        }
        true
    }

    fn lamp(&mut self, rules: &Rules, wind: bool) {
        self.behind = true;
        if self.doing == Doing::Appear {
            self.appear(rules, Doing::Lie, 0);
            let height = rules.things.lamps.get(usize::from(self.color)).copied();
            set_whole(&mut self.place[HEIGHT], height.unwrap_or_default());
        } else if self.behavior != 0 {
            self.animated = wind;
        }
    }

    fn drip(&mut self, rules: &Rules, around: &Around) {
        const FROM: i16 = 80;
        /// Where it touches the floor, from its place.
        const FOOT: i16 = 0x18;
        match self.doing {
            Doing::Appear => {
                set_whole(&mut self.place[HEIGHT], FROM);
                (self.goal[0], self.blinks.1) = (FROM, 20);
                self.appear(rules, Doing::Lie, 0);
            }
            Doing::Shown => {
                set_whole(&mut self.speed[HEIGHT], 3);
                self.doing = Doing::Drop;
            }
            Doing::Drop => {
                self.speed[HEIGHT] = self.speed[HEIGHT].wrapping_add(0x5800);
                self.advance_all();
                if self.floor(around, [0, 0, FOOT]).0 != Floor::Air {
                    (self.blinks.1, self.frame, self.doing) = (4, self.frame + 1, Doing::Burst);
                }
            }
            Doing::Vanish => {
                // The program clears all but this, so it forgets its depth too.
                let mut again = Self::new(DRIP, Doing::Appear);
                set_whole(&mut again.place[X], whole(self.place[X]));
                set_whole(&mut again.place[HEIGHT], self.goal[0]);
                again.no_shadow = true;
                *self = again;
            }
            _ => {
                self.blinks.1 = self.blinks.1.wrapping_sub(1);
                if self.blinks.1 == 0 {
                    (self.blinks.1, self.frame) = (4, self.frame + 1);
                    self.doing = match self.doing {
                        Doing::Lie => Doing::Show,
                        Doing::Show => Doing::Shown,
                        _ => Doing::Vanish,
                    };
                }
            }
        }
    }

    /// The wind brings some papers, one after the other.
    fn wind(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        // The program looks at where the picture was in the step before.
        let edge = (self.pace as i16).wrapping_add(320);
        self.pace = scene.around.camera[0] as u16;
        match self.doing {
            Doing::Appear => {
                (self.visible, self.on_screen, self.stays) = (false, true, true);
                self.appear(rules, Doing::Lie, 0);
            }
            Doing::Lie => {
                let next = rules.things.winds.get(self.goal[0] as usize).filter(|next| **next >= 0);
                let Some(next) = next else { return false };
                if edge >= *next {
                    self.goal[0] += 1;
                    scene.stage.wind = true;
                    self.blow(rules, scene, edge);
                }
            }
            _ => {
                self.goal[1] -= i16::from(self.doing != Doing::Rest);
                match self.doing {
                    Doing::Rest => (self.goal[1], self.doing) = (64, Doing::Hidden),
                    _ if self.goal[1] != 0 => {}
                    Doing::Hidden => {
                        self.doing = Doing::Lie;
                        scene.stage.wind = false;
                    }
                    _ => self.blow(rules, scene, edge),
                }
            }
        }
        true
    }

    fn blow(&mut self, rules: &Rules, scene: &mut Scene, edge: i16) {
        self.goal[1] = 8;
        self.doing = match self.doing {
            Doing::Lie => Doing::FirstPuff,
            Doing::FirstPuff => Doing::Puff,
            _ => Doing::Rest,
        };
        for [x, depth, height, look] in rules.things.gust {
            let Some(place) = free(scene.others, Some(scene.index), PIECES) else { break };
            let mut paper = Self::new(PAPER, Doing::Appear);
            for (at, pixels) in paper.place.iter_mut().zip([edge + x, depth, height]) {
                set_whole(at, pixels);
            }
            // In the ROM it is a byte.
            paper.goal[0] = look << 8;
            scene.others[place] = Some(paper);
        }
    }

    fn paper(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        if scene.police.is_some() {
            self.doing = Doing::Rest;
        }
        match self.doing {
            Doing::Appear => {
                self.appear(rules, Doing::Lie, if self.goal[0] == 0 { 0 } else { 2 });
            }
            Doing::Lie => {
                for (speed, pixels) in self.speed.iter_mut().zip([-10, 2, 4]) {
                    set_whole(speed, pixels);
                }
                (self.animated, self.doing) = (true, Doing::Fly);
            }
            Doing::Fly => {
                if self.screen[0] < 96 {
                    return false;
                }
                self.speed[HEIGHT] = self.speed[HEIGHT].wrapping_sub(0x1800);
                self.advance_all();
            }
            _ => return (112..464).contains(&self.screen[0]),
        }
        true
    }

    /// As if whatever touched it had not done it. The bottle breaks.
    pub(super) fn forget_toucher(&self, scene: &mut Scene) {
        match self.toucher {
            Some(Who::Player(_)) => {
                let player = scene.fighter(self.toucher);
                (player.contact, player.other) = (crate::player::Contact::None, None);
            }
            Some(Who::Other(slot)) => {
                if let Some(other) = &mut scene.others[usize::from(slot)]
                    && other.kind != BOTTLE
                {
                    other.contact = 0;
                }
            }
            None => {}
        }
    }

    /// Leaves what it had inside.
    pub(super) fn leave(&mut self, scene: &mut Scene) {
        let number = usize::from(core::mem::take(&mut self.drop));
        let Some(kind) = LEFT.get(number).filter(|_| number != 0) else { return };
        let place = free(scene.others, Some(scene.index), PIECES)
            .or_else(|| free(scene.others, Some(scene.index), ANY.rev()));
        if let Some(place) = place {
            scene.others[place] = Some(Self::put(*kind, self.place));
        }
    }

    /// Below whom it belongs to, until they are on the floor.
    fn be_a_shadow(&mut self, rules: &Rules, scene: &mut Scene) -> bool {
        if self.doing == Doing::Appear {
            self.show(rules, 0);
            self.doing = Doing::Lie;
        }
        let owner = match self.toucher {
            Some(Who::Other(slot)) => scene.others[usize::from(slot)].as_mut(),
            _ => None,
        };
        let (place, stays) = match &owner {
            Some(owner) => (owner.place, !owner.no_shadow),
            None if matches!(self.toucher, Some(Who::Player(_))) => {
                let player = scene.fighter(self.toucher);
                (player.place, !player.no_shadow)
            }
            None => ([0; 3], true),
        };
        if stays {
            for (mine, its) in self.place.iter_mut().zip(place) {
                set_whole(mine, whole(its));
            }
            let (floor, level) = self.floor(scene.around, [0; 3]);
            if floor == Floor::Air {
                set_whole(&mut self.place[HEIGHT], level as i16);
                return true;
            }
        }
        match self.toucher {
            Some(Who::Other(slot)) => {
                if let Some(owner) = &mut scene.others[usize::from(slot)] {
                    owner.shadow = false;
                }
            }
            who => scene.fighter(who).shadow = false,
        }
        false
    }

    /// A weapon in the hands of this one, from now on. If there is no place for it, this one becomes another enemy.
    pub(super) fn take_weapon(&mut self, weapon: u8, scene: &mut Scene) -> bool {
        let Some(place) = free(scene.others, Some(scene.index), HANDS) else {
            (self.kind, self.behavior) = (super::kind::COMMON, 0);
            self.go(Doing::Decide);
            return false;
        };
        for thrown in scene.thrown.iter_mut().filter(|slot| **slot == Some(place as Slot)).take(2) {
            *thrown = None;
        }
        scene.others[place] = Some(Self {
            holder: Some(Who::Other(scene.index)),
            stays: true,
            second_timer: order::TAKEN,
            ..Self::new(weapon, Doing::Appear)
        });
        (self.weapon, self.armed) = (Some(place as Slot), true);
        true
    }

    /// Says something to the weapon that this one has. See [`order`].
    pub(super) fn tell_weapon(&self, scene: &mut Scene, order: u8) {
        let weapon = self.weapon.and_then(|slot| scene.others[usize::from(slot)].as_mut());
        if let Some(weapon) = weapon {
            (weapon.second_timer, weapon.stays) = (order, false);
        }
    }

    pub(super) fn drop_weapon(&mut self, scene: &mut Scene) {
        if self.weapon.is_some() {
            self.tell_weapon(scene, order::DROPPED);
            (self.weapon, self.armed) = (None, false);
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::{
        boxes::{Range, Volume},
        enemy::{self, tests::enemy},
        ground::Ground,
        orders::Orders,
        player::{
            self, Around, ONE, Pad, State, button,
            tests::{around, fighter},
        },
        world::World,
    };

    pub const NOTHING: Pad = Pad { held: 0, pressed: 0 };
    pub const HIT: Pad = Pad { held: button::B, pressed: button::B };
    const RIGHT: Pad = Pad { held: button::RIGHT, pressed: 0 };

    /// The floor is at 160, and the hands are 10 pixels ahead and 40 up. Weapons hit in the frame 1.
    pub struct Street {
        pub world: World,
        ground: Ground,
        players: player::Rules,
        pub rules: enemy::Rules,
    }

    impl Street {
        /// The player is at 200 and looks to the right.
        pub fn new() -> Self {
            let mut player = fighter();
            player.place[X] = 200 * ONE;
            let mut world = World::new(player);
            world.random = 1;
            let mut rules = enemy::tests::rules();
            let mut hands = [[10, -40, 0]; FRAMES];
            hands[1][2] = 1;
            rules.things.in_hands = [[hands; 7]; 3];
            rules.things.in_hands_of_enemies = [hands; 8];
            // From 10 to 30 pixels ahead of the weapon.
            const EDGE: u8 = 5;
            let range = |start, length| Range { start, length };
            let edge = Volume { x: range(10, 20), depth: range(-8, 16), height: range(-50, 50) };
            rules.boxes[usize::from(EDGE)] = Some(edge);
            for (_, actions) in rules.of_things.iter_mut().filter(|(kind, _)| is_weapon(*kind)) {
                for boxes in actions.iter_mut().flatten().flat_map(|(_, boxes)| boxes).flatten() {
                    boxes[0] = EDGE;
                }
            }
            rules.things.points = core::array::from_fn(|i| 100 * i as u32);
            let players = player::tests::armed_rules();
            Self { world, ground: Ground::flat(Floor::Still, 160), players, rules }
        }

        pub fn put(&mut self, index: usize, kind: u8, x: i32) {
            self.world.others[index] = Some(Enemy::put(kind, [x * ONE, 60 * ONE, 160 * ONE]));
        }

        pub fn step(&mut self, pad: Pad) {
            let police = self.world.police;
            let around = Around { camera: [128, 0], police, ..around(&self.ground) };
            let players = &self.players;
            self.world.move_player(players, pad, &around);
            self.world.move_enemies(&self.rules, &around);
        }

        pub fn until(&mut self, happens: impl Fn(&World) -> bool) -> bool {
            (0..200).any(|_| {
                self.step(NOTHING);
                happens(&self.world)
            })
        }

        /// With this in the hands.
        fn armed(kind: u8) -> Self {
            let mut street = Self::new();
            street.put(40, kind, 200);
            street.step(NOTHING);
            street.step(HIT);
            assert_eq!(street.world.player.state, State::Take);
            assert!(street.until(|world| world.player.state == State::ArmedStand));
            assert_eq!((street.world.player.armed, street.doing(40)), (kind, Some(Doing::Carried)));
            street
        }

        pub fn doing(&self, index: usize) -> Option<Doing> {
            self.world.others[index].map(|other| other.doing)
        }

        pub fn count(&self, kind: u8) -> usize {
            self.world.others.iter().flatten().filter(|other| other.kind == kind).count()
        }
    }

    /// What is heard with these buttons, and then with none, for some steps.
    fn heard(street: &mut Street, pad: Pad, steps: usize) -> alloc::vec::Vec<u8> {
        street.world.orders = Orders::default();
        for step in 0..steps {
            street.step(if step == 0 { pad } else { NOTHING });
        }
        street.world.orders.iter().collect()
    }

    #[test]
    fn what_happens_is_heard() {
        let mut street = Street::new();
        assert_eq!(heard(&mut street, NOTHING, 5), []);
        assert_eq!(heard(&mut street, HIT, 40), [noise::SWING]);
        let jump = Pad { held: button::C, pressed: button::C };
        assert_eq!(heard(&mut street, jump, 100), [noise::JUMP, noise::LAND]);
        for (kind, noise) in [(APPLE, noise::FOOD), (LIFE, noise::LIFE), (GOLD, noise::PRIZE)] {
            street = Street::new();
            street.put(40, kind, 210);
            heard(&mut street, NOTHING, 2);
            assert_eq!(heard(&mut street, HIT, 2), [noise]);
        }
        // An enemy that dies cries once, and falls twice.
        street.world.others[0] = Some(enemy(260));
        let enemy = street.world.others[0].as_mut().unwrap();
        (enemy.doing, enemy.energy) = (Doing::Down, -1);
        let cries = [noise::HIT, noise::CRY[0], noise::CRASH];
        assert_eq!(heard(&mut street, NOTHING, 100), cries);
        // The player lands badly, and does not get up.
        street.world.player.energy = 0;
        assert_eq!(heard(&mut street, NOTHING, 60), [noise::DIE[0], noise::CRASH]);
    }

    #[test]
    fn weapons_are_heard() {
        assert_eq!(heard(&mut Street::armed(PEPPER), HIT, 8)[0], noise::THROW);
        let long = [noise::SWING_LONG, noise::SWING];
        assert_eq!(heard(&mut Street::armed(PIPE), HIT, 8), long);
    }

    #[test]
    fn the_wind_brings_papers_and_moves_the_lamps() {
        let mut street = Street::new();
        street.rules.things.winds = [10, -1, 0, 0, 0, 0];
        street.rules.things.gust =
            [[0, 20, 100, 0], [10, 30, 90, 1], [20, 40, 80, 0], [30, 50, 70, 1]];
        street.put(60, WIND, 0);
        street.put(41, LAMP, 200);
        street.world.others[41].as_mut().unwrap().behavior = 1;
        assert!(street.until(|world| world.stage.wind));
        street.step(NOTHING);
        assert!(street.count(PAPER) > 0);
        assert!(street.world.others[41].unwrap().animated);
        // It ends, and there is no other one.
        assert!(street.until(|world| !world.stage.wind));
        assert!(street.until(|world| {
            world.others.iter().flatten().all(|other| ![PAPER, WIND].contains(&other.kind))
        }));
        assert!(!street.world.others[41].unwrap().animated);
    }

    #[test]
    fn a_drip_falls_again_and_again() {
        let mut street = Street::new();
        street.put(41, DRIP, 200);
        for _ in 0..2 {
            assert!(street.until(|world| world.others[41].unwrap().doing == Doing::Drop));
            assert!(street.until(|world| world.others[41].unwrap().doing == Doing::Burst));
        }
        assert_eq!(whole(street.world.others[41].unwrap().place[X]), 200);
    }

    #[test]
    fn a_cone_is_in_the_way_until_somebody_hits_it() {
        let mut street = Street::new();
        street.put(41, CONE, 215);
        (0..3).for_each(|_| street.step(NOTHING));
        assert!(street.world.others[41].unwrap().solid);
        street.world.orders = Orders::default();
        street.step(HIT);
        assert!(street.until(|world| world.others[41].is_none_or(|cone| !cone.solid)));
        assert!(street.world.orders.iter().any(|sound| sound == noise::CONE));
        assert!(street.until(|world| world.others[41].is_none()));
    }

    #[test]
    fn what_can_be_taken_gives_something() {
        let taken = |kind| {
            let mut street = Street::new();
            street.world.player.energy = 10;
            street.put(40, kind, 210);
            for pad in [NOTHING, NOTHING, HIT] {
                street.step(pad);
            }
            assert_eq!(street.doing(40), None);
            let Fighter { energy, lives, calls, score, armed, .. } = street.world.player;
            assert_eq!(armed, 0);
            (energy, lives, calls, score)
        };
        assert_eq!(taken(APPLE), (30, 3, 1, 0));
        assert_eq!(taken(BEEF), (ENERGY, 3, 1, 0));
        assert_eq!(taken(LIFE), (10, 4, 1, 0));
        assert_eq!(taken(CALL), (10, 3, 2, 0));
        assert_eq!(taken(GOLD), (10, 3, 1, 1400));
        assert_eq!(taken(MONEY), (10, 3, 1, 1000));
    }

    #[test]
    fn nothing_is_taken_from_far() {
        let mut street = Street::new();
        street.put(40, KNIFE, 221);
        street.step(NOTHING);
        street.step(HIT);
        assert_eq!((street.world.player.state, street.doing(40)), (State::Hit1, Some(Doing::Lie)));
    }

    #[test]
    fn there_are_six_digits_for_the_points() {
        let things = Street::new().rules.things;
        let mut player = fighter();
        player.score = 999_800;
        things.reward(1, &mut player);
        assert_eq!(player.score, 999_900);
        things.reward(5, &mut player);
        assert_eq!(player.score, 999_900);
    }

    #[test]
    fn a_weapon_goes_with_the_player() {
        let mut street = Street::armed(PIPE);
        for _ in 0..5 {
            street.step(RIGHT);
        }
        let Street { world: World { player, others, .. }, .. } = street;
        assert_eq!(player.state, State::ArmedWalk);
        let place = others[40].unwrap().place.map(whole);
        let its = player.place.map(whole);
        assert_eq!(place, [its[X] + 10, its[DEPTH], its[HEIGHT] - 40]);
    }

    #[test]
    fn a_weapon_can_be_taken_three_times() {
        let mut street = Street::armed(PIPE);
        for left in (0..3).rev() {
            street.world.others[40].as_mut().unwrap().second_timer = order::DROPPED;
            street.world.player.armed = 0;
            assert!(street.until(|world| {
                world.others[40].is_none_or(|it| matches!(it.doing, Doing::Lie | Doing::Blink))
                    && world.player.state == State::Stand
            }));
            if left > 0 {
                street.step(HIT);
                assert!(street.until(|world| world.player.state == State::ArmedStand));
            }
        }
        assert!(street.until(|world| world.others[40].is_none()));
    }

    #[test]
    fn a_pipe_knocks_enemies_down() {
        let mut street = Street::armed(PIPE);
        street.world.others[0] = Some(enemy(230));
        street.step(HIT);
        assert_eq!(street.world.player.state, State::Strike);
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Down));
        // What a pipe takes away.
        assert_eq!(street.world.others[0].unwrap().energy, enemy(230).energy - 4);
        assert_eq!(street.world.player.armed, PIPE);
    }

    #[test]
    fn a_knife_is_thrown_at_who_is_far_and_stabs_who_is_near() {
        let mut street = Street::armed(KNIFE);
        street.world.others[0] = Some(enemy(240));
        street.step(HIT);
        assert_eq!(street.world.player.state, State::Stab);

        // At the far edge of the street the program finds nobody near.
        let mut street = Street::armed(KNIFE);
        street.world.player.place[DEPTH] = 11 * ONE;
        street.world.others[0] =
            Some(Enemy { place: [240 * ONE, 11 * ONE, 160 * ONE], ..enemy(0) });
        street.step(HIT);
        assert_eq!(street.world.player.state, State::Swing);

        let mut street = Street::armed(KNIFE);
        // The knife looks the other way in the hands of a player.
        for held in street.rules.things.in_hands.iter_mut().flatten().flatten() {
            held[2] |= 2;
        }
        street.world.others[0] = Some(enemy(360));
        street.step(HIT);
        assert_eq!(street.world.player.state, State::Swing);
        assert!(street.until(|world| world.others[40].unwrap().doing == Doing::Fly));
        assert_eq!(street.world.player.armed, 0);
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Down));
        assert_eq!(street.world.others[0].unwrap().energy, enemy(360).energy - 5);
        assert!(street.until(|world| world.others[40].is_none()));
    }

    #[test]
    fn a_bottle_breaks_and_then_stabs() {
        let mut street = Street::armed(BOTTLE);
        street.world.others[0] = Some(enemy(230));
        street.step(HIT);
        assert_eq!(street.world.player.state, State::Swing);
        assert!(street.until(|world| world.others[40].unwrap().broken));
        assert_eq!(street.count(SHARD), 3);
        assert!(street.world.orders.iter().any(|sound| sound == noise::BREAK));
        assert!(street.until(|world| world.player.state == State::ArmedStand));
        street.step(HIT);
        assert_eq!(street.world.player.state, State::Stab);
    }

    #[test]
    fn nobody_can_do_anything_in_the_pepper() {
        let mut street = Street::armed(PEPPER);
        street.world.others[0] = Some(enemy(290));
        street.step(HIT);
        assert!(street.until(|world| world.others[0].unwrap().doing == Doing::Stop));
        // It does not hurt.
        assert_eq!(street.world.others[0].unwrap().energy, enemy(290).energy);
        assert!(
            street.until(|world| {
                !world.others.iter().flatten().any(|other| other.kind == PEPPER)
            })
        );
    }

    #[test]
    fn pepper_that_was_not_in_a_hand_does_not_hurt_either() {
        let mut street = Street::armed(PEPPER);
        street.world.others[0] = Some(enemy(290));
        street.step(HIT);
        let touched = (0..200).find_map(|_| {
            let before = street.world.clone();
            street.step(NOTHING);
            match street.world.others[0].unwrap().toucher {
                Some(Who::Other(place)) => Some((before, place)),
                _ => None,
            }
        });
        let (before, place) = touched.unwrap();
        // The same step again, with the pepper in one of the places of the others.
        street.world = before;
        street.world.others[31] = street.world.others[usize::from(place)].take();
        let thrown = street.world.thrown.iter_mut().find(|thrown| **thrown == Some(place));
        *thrown.unwrap() = Some(31);
        let energy = street.world.others[0].unwrap().energy;
        street.step(NOTHING);
        let there = street.world.others[0].unwrap();
        assert_eq!((there.doing, there.toucher), (Doing::Stop, Some(Who::Other(31))));
        assert_eq!(there.energy, energy);
    }

    #[test]
    fn a_barrel_breaks_and_leaves_what_was_inside() {
        let mut street = Street::new();
        street.put(46, BARREL, 230);
        street.world.others[46].as_mut().unwrap().drop = 2;
        street.step(NOTHING);
        assert!(street.world.others[46].unwrap().solid);
        street.step(HIT);
        assert!(street.until(|world| world.others[46].unwrap().doing == Doing::Break));
        assert!(!street.world.others[46].unwrap().solid);
        assert_eq!(street.count(APPLE), 1);
        assert!(street.count(BARREL) > 1);
        assert!(
            street.until(|world| {
                !world.others.iter().flatten().any(|other| other.kind == BARREL)
            })
        );
    }

    #[test]
    fn who_is_in_the_air_has_a_shadow() {
        let mut street = Street::new();
        street.step(NOTHING);
        assert_eq!((street.world.player.shadow, street.count(SHADOW)), (false, 0));
        street.world.player.change(&street.players, State::Jump);
        street.world.player.speed[HEIGHT] = -8 * ONE;
        street.step(NOTHING);
        street.step(NOTHING);
        assert_eq!((street.world.player.shadow, street.count(SHADOW)), (true, 1));
        let shadow = street.world.others.iter().flatten().next().unwrap();
        assert_eq!(whole(shadow.place[HEIGHT]), 160);
        assert!(street.until(|world| !world.player.shadow));
        assert_eq!(street.count(SHADOW), 0);
    }

    #[test]
    fn what_is_left_behind_goes_away() {
        let mut street = Street::new();
        street.put(40, APPLE, 33);
        street.put(41, APPLE, 32);
        street.step(NOTHING);
        assert_eq!([40, 41].map(|i| street.doing(i).is_some()), [true, false]);
    }

    #[test]
    fn a_spark_lasts_one_frame() {
        let mut street = Street::new();
        let place = SIGNS.start;
        show_sign(&mut street.world.others, Enemy::new(SPARK, Doing::Appear));
        assert_eq!(street.count(SPARK), 1);
        street.step(NOTHING);
        assert_eq!(street.doing(place), Some(Doing::Lie));
        assert!(street.until(|world| world.others[place].is_none()));
    }

    #[test]
    fn the_arrow_blinks_until_the_picture_moves() {
        let mut street = Street::new();
        let place = SIGNS.start;
        show_sign(&mut street.world.others, Enemy::new(ARROW, Doing::Appear));
        let mut seen = alloc::vec::Vec::new();
        for _ in 0..120 {
            street.step(NOTHING);
            let now = street.world.others[place].map(|arrow| arrow.visible);
            if seen.last() != Some(&now) {
                seen.push(now);
            }
        }
        // Five times, and then it waits.
        assert_eq!(seen.iter().filter(|now| **now == Some(false)).count(), 5, "{seen:?}");
        // When somebody has walked it does not come back.
        street.world.others[place].as_mut().unwrap().pace = 5;
        assert!(street.until(|world| world.others[place].is_none()));
    }

    #[test]
    fn some_streets_cover_things() {
        for (round, covered) in [(0, false), (1, true), (4, true), (6, false)] {
            let mut street = Street::new();
            street.ground.round = round;
            street.put(40, KNIFE, 300);
            street.step(NOTHING);
            assert_eq!(street.world.others[40].map(|knife| knife.in_front), Some(covered));
        }
    }
}
