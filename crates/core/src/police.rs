//! The police car of the first game, which burns all the enemies.
//!
//! The picture goes back along the street to where the car comes (`$018D46`), the car stops and somebody shoots
//! (`$00597C`), and the picture returns (`$018E20`) to see the fire fall and go from near to far (`$00654E`). The enemies
//! stand and wait meanwhile, and the fire knocks them down (`$0100B6`).
//!
//! [`Enemy::done`] is the state of the pieces of the car and of the fire, as the program has it.

use crate::{
    DataError,
    camera::{Camera, SHIP},
    enemy::{Doing, Enemy, Rules, Scene, Who, thing},
    ground::Floor,
    orders::noise,
    player::{ONE, Slot, set_whole, whole},
    rom::Rom,
    stage::{Stage, flag},
};

/// The object that waits for the fire.
pub const KIND: u8 = 0x29;
/// The enemies are the first objects, and the one that waits for the fire goes after them.
const ENEMIES: usize = 32;
const LAST: usize = 56;
/// Those who are already in the air, but not on the floor.
const FALLING: u8 = 4;
const LYING: u8 = 3;

/// The kinds of the car, with whoever is in it, and of the fire, and their animations.
pub const CAR: u8 = 0x05;
/// See [`CAR`].
pub const FIRE: u8 = 0x0E;
/// The rockets that come instead of the fire when the second player calls.
pub const ROCKETS: u8 = 0x0D;
pub(crate) const ANIMATIONS: [(u8, u32); 3] =
    [(CAR, 0x7_0A78), (FIRE, 0x1_E78C), (ROCKETS, 0x1_E2B2)];
const ATTRIBUTES: [u16; 2] = [0x25C, 6];
/// The colors of the car.
pub(crate) const COLORS: u32 = 0x5A78;
/// The lists of cells of the car, and of the shot and the fire, or of the rockets.
const CELLS: [[u8; 2]; 2] = [[0, 9], [0, 10]];
/// The first list of the cells of the enemies that were where the car goes. There are three for each kind.
const ENEMY_CELLS: u8 = 12;
/// The places of the objects of the scene.
const PLACES: core::ops::Range<usize> = 48..66;
/// Pixels that the picture moves in a step.
const FAST: i32 = 16 * ONE;
/// How far back the picture can go, how far it is when the car is made, where the car is then, and how far it is when
/// its cells are no longer needed.
const BACK: i32 = 0x300 * ONE;
const MADE: u16 = 0x200;
const CAR_AT: i16 = 0x140;
const GONE: u16 = 0x220;
/// Heights and depths of the car. In the round of the bridge it is somewhere else.
const CAR_PLACE: [i16; 2] = [0x40, 0xA8];
const CAR_ON_BRIDGE: i16 = 0x20;
pub(crate) const BRIDGE: u16 = 3;
/// Rounds, a bit for each, in which the scene goes in front of the street.
const IN_FRONT: u8 = 0b0011_1010;
/// Flames that there are to each side of the first one, and the one that burns whoever is left.
const FLAMES: u8 = 15;
const LAST_ROW: u8 = 11;
/// The animation of a flame when it burns.
const BURNS: u8 = 0xC;
/// Where each flame is from the one before, and its animations.
const PATH: [u32; 2] = [0x66B4, 0x66A5];
const FLAME: u32 = 0x6720;
/// Where the rockets come from, along and across the picture.
const LAUNCHES: u32 = 0x64B2;
const PLACES_OF_ROCKETS: usize = 16;
/// How long the picture shakes with them.
pub(crate) const QUAKE: u8 = 0x74;

/// What the picture does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Way {
    /// It is where it was.
    #[default]
    Here,
    /// It goes up from the lift, before it goes to see the car.
    Up,
    /// It goes to see the car, and waits there.
    Away,
    /// It comes back.
    Back,
    /// It goes down to the lift again.
    Down,
}

/// What the ROM says about the fire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Tables {
    /// Along and across the street, by the number of the flame.
    path: [[i8; 2]; FLAMES as usize + 1],
    /// The last one is negative.
    flame: [u8; 12],
    /// Along and across the picture, for each rocket.
    launches: [[i16; 2]; PLACES_OF_ROCKETS],
}

impl Tables {
    pub(crate) fn read(rom: &Rom) -> Result<Self, DataError> {
        let [along, across] = PATH.map(|address| {
            rom.array::<{ FLAMES as usize + 1 }>(address).ok_or(DataError { address })
        });
        let (along, across) = (along?, across?);
        let mut launches = [[0; 2]; PLACES_OF_ROCKETS];
        for (address, value) in (LAUNCHES..).step_by(2).zip(launches.as_flattened_mut()) {
            *value = rom.u16(address).ok_or(DataError { address })? as i16;
        }
        Ok(Self {
            launches,
            path: core::array::from_fn(|i| [along[i] as i8, across[i] as i8]),
            flame: rom.array(FLAME).ok_or(DataError { address: FLAME })?,
        })
    }
}

/// How the scene goes, while there is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Police {
    /// Depth of the fire, which begins near and goes away. It is 0 before the fire.
    pub line: i16,
    /// The fire has ended, and nobody stands.
    pub ends: bool,
    /// The left side of the picture when the step begins. It goes to look at the car, and comes back.
    pub view: i16,
    /// What the picture does.
    pub way: Way,
    /// Where it was, along the street.
    pub from: i32,
    /// The car has been made, and its cells are still there.
    pub car: bool,
    /// The fire has been heard.
    pub heard: bool,
    /// The second player has called.
    pub by_second: bool,
    /// With rockets, the picture shakes from now on.
    pub quakes: bool,
    /// With rockets, the steps until another enemy falls.
    pub wait: u8,
    /// With rockets, the first enemy that has not been looked at.
    pub next: u8,
    /// In this step the car has its colors, or the street has its own again.
    pub colors: Option<Colors>,
}

/// Colors that change in the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colors {
    /// Those of the car.
    Car,
    /// Those that there were before.
    Street,
}

fn put(others: &mut [Option<Enemy>], place: Option<usize>, new: Enemy) -> Option<Slot> {
    let place = place?;
    others[place] = Some(new);
    Some(place as Slot)
}

impl Police {
    /// A player has called when the left side of the picture was at some place.
    pub(crate) fn called(from: i32, by_second: bool, in_lift: bool) -> Self {
        const FIRST_WAIT: u8 = 0x30;
        Self {
            by_second,
            wait: FIRST_WAIT,
            way: if in_lift { Way::Up } else { Way::Away },
            view: whole(from),
            from,
            ..Self::default()
        }
    }

    /// With rockets, the enemies fall one after another. Says whether there are more.
    fn knock_next(&mut self, others: &mut [Option<Enemy>]) -> bool {
        const PAUSE: u8 = 4;
        if self.wait > 0 {
            self.wait -= 1;
            return true;
        }
        self.wait = PAUSE;
        let enemies = others.iter_mut().zip(1..).take(ENEMIES).skip(self.next.into());
        for (enemy, next) in enemies {
            if let Some(enemy) = enemy
                && enemy.visible
                && enemy.is_common()
            {
                (enemy.doing, enemy.done, enemy.toucher) = (Doing::Down, 0, Some(Who::Player(1)));
                self.next = next;
                return true;
            }
        }
        false
    }

    /// Moves the picture in a step, if it does not follow the player.
    pub(crate) fn move_picture(
        &mut self,
        round: u16,
        camera: &mut Camera,
        stage: &mut Stage,
        others: &mut [Option<Enemy>],
    ) {
        let speed = match self.way {
            Way::Here => return,
            Way::Up | Way::Down => {
                if camera.climb(self.way == Way::Up) {
                    if self.way == Way::Up {
                        self.way = Way::Away;
                    } else {
                        self.end(camera, others);
                    }
                }
                return;
            }
            Way::Away => -FAST,
            Way::Back => FAST,
        };
        let least = (self.from - BACK).max(0);
        let place = if camera.lift.is_some() {
            i32::from(camera.slide(whole(speed))) << 16
        } else {
            camera.place[0] = (camera.place[0] + speed).min(camera.limits[1]).max(least);
            camera.place[0]
        };
        // The program compares words without a sign.
        let (from, now) = (whole(self.from) as u16, whole(place) as u16);
        if self.way == Way::Away {
            let near = from.wrapping_sub(MADE);
            if !self.car && now <= near {
                let mut car = Enemy::new(CAR, Doing::Drive);
                let [depth, height] = CAR_PLACE;
                let depth = if round == BRIDGE { CAR_ON_BRIDGE } else { depth };
                let height = height + camera.rise_of_scene();
                car.place =
                    [near as i16 - CAR_AT, depth, height].map(|place| i32::from(place) << 16);
                put(others, thing::free(others, None, PLACES), car);
                self.car = true;
            }
            return;
        }
        if self.car && !stage.loader.is_busy() && now >= from.wrapping_sub(GONE) {
            self.car = false;
            self.colors = Some(Colors::Street);
            // The cells of the enemies that were there.
            const COMMON: usize = 1;
            const LAST: usize = 3;
            let (common, last) = (stage.sets[COMMON], stage.sets[LAST]);
            if round == SHIP && stage.flags & flag::LAST != 0 {
                stage.drawing = Some(0);
            } else if last != 0 || stage.flags & flag::LAST != 0 {
                stage.loader.want(last);
            } else if common != 0 {
                stage.loader.want((common - 1) * 3 + ENEMY_CELLS);
            }
        }
        if now >= from {
            if camera.lift.is_some() {
                self.way = Way::Down;
                camera.come_down(whole(self.from));
            } else {
                self.end(camera, others);
            }
        }
    }

    /// The picture is where it was, and the fire comes.
    fn end(&mut self, camera: &Camera, others: &mut [Option<Enemy>]) {
        self.way = Way::Here;
        let mut fire = Enemy::new(if self.by_second { ROCKETS } else { FIRE }, Doing::Burn);
        set_whole(&mut fire.place[0], camera.pixels()[0]);
        put(others, thing::free(others, None, PLACES), fire);
    }
}

/// The pieces of the scene when they begin.
fn begins(this: &mut Enemy, rules: &Rules, animation: u8, attributes: u16, round: u16) {
    this.begin(rules, animation, animation & 2 != 0);
    this.attributes = attributes;
    this.in_front |= IN_FRONT >> round & 1 != 0;
}

fn advance(this: &mut Enemy) {
    for (place, speed) in this.place.iter_mut().zip(this.speed) {
        *place = place.wrapping_add(speed);
    }
}

/// Counts down. Says whether it has just ended.
fn ends(timer: &mut u8) -> bool {
    *timer = timer.wrapping_sub(1);
    *timer == 0
}

/// What the car, its wheels, whoever shoots, the flash and the smoke do. Says whether they are still there.
pub(crate) fn drive(this: &mut Enemy, rules: &Rules, scene: &mut Scene) -> bool {
    const WHEELS: u8 = 1;
    const GUNNER: u8 = 2;
    const FLASH: u8 = 3;
    const SMOKE: u8 = 4;
    /// Steps until the rockets are far.
    const LAUNCH: u8 = 0x3C;
    let by_second = scene.police.is_some_and(|police| police.by_second);
    let round = scene.around.ground.round;
    let camera = scene.around.camera[0];
    // One more of them, where this one is.
    let more = |this: &Enemy, part, timer| Enemy {
        part,
        timer,
        place: this.place.map(|place| i32::from(whole(place)) << 16),
        animated: true,
        ..Enemy::new(CAR, Doing::Drive)
    };
    let first = |others: &[_], index| thing::free(others, Some(index), PLACES);
    match this.done {
        0 if scene.stage.loader.is_busy() => this.visible = false,
        0 => {
            let (state, animation) = match this.part {
                WHEELS => (5, 4),
                GUNNER if by_second => (6, 12),
                FLASH if by_second => (11, 24),
                GUNNER => (6, 8),
                FLASH => (9, 16),
                SMOKE => (10, 20),
                _ => (1, 0),
            };
            begins(this, rules, animation, ATTRIBUTES[0], round);
            this.done = state;
            if state == 1 {
                this.visible = false;
                CELLS[usize::from(by_second)]
                    .into_iter()
                    .for_each(|list| scene.stage.loader.want(list));
            }
        }
        1 if scene.stage.loader.is_busy() => {}
        1 => {
            const SPEED: i16 = 0x18;
            scene.orders.ask(noise::CAR);
            if let Some(police) = scene.police {
                police.colors = Some(Colors::Car);
            }
            (this.done, this.visible) = (2, true);
            set_whole(&mut this.speed[0], SPEED);
            let mut wheels =
                Enemy { holder: Some(Who::Other(scene.index)), ..more(this, WHEELS, 0) };
            wheels.place[1] += 4 * ONE;
            let last = thing::free(scene.others, Some(scene.index), PLACES.rev());
            this.holder = put(scene.others, last, wheels).map(Who::Other);
        }
        2 => {
            const SLOWER: i32 = 0x1_6000;
            const STOP: i16 = 0x80;
            this.speed[0] -= SLOWER;
            advance(this);
            if camera + STOP < whole(this.place[0]) {
                scene.orders.ask(noise::CAR_STOPS);
                (this.done, this.timer) = (3, 20);
                if let Some(Who::Other(slot)) = this.holder
                    && let Some(wheels) = &mut scene.others[usize::from(slot)]
                {
                    wheels.animated = false;
                }
            }
        }
        3 => {
            if ends(&mut this.timer) {
                this.done = 4;
                let mut gunner = Enemy { animated: false, ..more(this, GUNNER, 0) };
                gunner.place[2] -= 0x10 * ONE;
                gunner.goal[0] = whole(this.place[2]) - 0x20;
                gunner.place[1] -= 4 * ONE;
                gunner.speed[2] = -3 * ONE;
                put(scene.others, first(scene.others, scene.index), gunner);
            }
        }
        5 => {
            if let Some(Who::Other(slot)) = this.holder
                && let Some(car) = &scene.others[usize::from(slot)]
            {
                set_whole(&mut this.place[0], whole(car.place[0]));
            }
        }
        6 => {
            advance(this);
            if this.goal[0] as u16 >= whole(this.place[2]) as u16 {
                (this.done, this.timer) = (7, 12);
            }
        }
        7 => {
            if ends(&mut this.timer) {
                (this.done, this.animated) = (8, true);
                let flash = Enemy { second_timer: LAUNCH, ..more(this, FLASH, 6) };
                put(scene.others, first(scene.others, scene.index), flash);
                scene.orders.ask(if by_second { noise::ROCKET } else { noise::SHOT });
            }
        }
        8 => this.animated &= this.frame < 2,
        9 => {
            if ends(&mut this.timer) {
                put(scene.others, first(scene.others, scene.index), more(this, SMOKE, 0x40));
            }
            return this.frame < 3;
        }
        11 if !ends(&mut this.second_timer) => {}
        11 => {
            if let Some(police) = scene.police {
                police.way = Way::Back;
            }
            return false;
        }
        10 if this.frame >= 3 => {
            if let Some(police) = scene.police {
                police.way = Way::Back;
            }
            return false;
        }
        _ => {}
    }
    true
}

/// What the shot and the flames do. Says whether they are still there.
pub(crate) fn burn(this: &mut Enemy, rules: &Rules, scene: &mut Scene) -> bool {
    const FALLS: u8 = 4;
    if this.kind == ROCKETS {
        return launch(this, rules, scene);
    }
    let round = scene.around.ground.round;
    let Some(police) = scene.police else {
        // The two last ones end in the same step, and the first of them has ended the scene.
        return !ends(&mut this.timer);
    };
    // They stay where they are in the picture.
    let x = whole(this.place[0]) + scene.around.camera[0] - police.view;
    set_whole(&mut this.place[0], x);
    match this.done {
        0 => {
            this.animated = true;
            if this.part != 0 {
                begins(this, rules, FALLS, ATTRIBUTES[1], round);
                (this.done, this.timer) = (3, 2);
                return true;
            }
            begins(this, rules, 0, ATTRIBUTES[1], round);
            (this.done, this.timer, this.visible) = (1, 40, false);
            for (place, value) in this.place.iter_mut().zip([x + 0x80, 0x60, 0]) {
                set_whole(place, value);
            }
            scene.orders.ask(noise::SHOT_FALLS);
        }
        1 => {
            if ends(&mut this.timer) {
                (this.done, this.visible) = (2, true);
                this.speed = [3 * ONE, 0, 0x10 * ONE];
            }
        }
        2 => {
            advance(this);
            let [x, depth, height] = this.place.map(whole);
            const HOLE: u16 = 0x1000;
            match scene.around.ground.at(x, depth, height) {
                (Floor::Air, HOLE) if round == BRIDGE => set_whole(&mut this.place[1], 0x40),
                (Floor::Air, _) => {}
                (_, level) => {
                    set_whole(&mut this.place[2], level as i16);
                    (this.done, this.timer) = (3, 3);
                    this.begin(rules, FALLS, false);
                }
            }
        }
        3 => {
            if !ends(&mut this.timer) {
                return true;
            }
            if !core::mem::replace(&mut police.heard, true) {
                scene.orders.ask(noise::FIRE);
            }
            (this.done, this.second_timer, this.points) = (4, 1, 0);
            if this.puffs < FLAMES {
                let sides: &[u8] = match this.part {
                    0 => &[1, 0xFF],
                    1 => &[1],
                    _ => &[0xFF],
                };
                sides.iter().for_each(|side| spread(this, *side, rules, scene));
            }
        }
        4 => {
            if !ends(&mut this.second_timer) {
                return true;
            }
            this.second_timer = 2;
            let flames = &rules.police.flame;
            this.animation = flames[usize::from(this.points).min(flames.len() - 1)];
            if this.animation & 0x80 != 0 {
                (this.visible, this.done, this.timer) = (false, 5, 24);
                return this.puffs >= FLAMES;
            }
            if this.animation == BURNS {
                police.line = whole(this.place[1]) - 12;
                police.ends |= this.puffs == LAST_ROW;
            }
            this.points += 1;
        }
        _ => {
            if ends(&mut this.timer) {
                *scene.police = None;
                return false;
            }
        }
    }
    true
}

/// What the rockets do, and what sends them. Says whether they are still there.
fn launch(this: &mut Enemy, rules: &Rules, scene: &mut Scene) -> bool {
    const EXPLODES: u8 = 4;
    const LAST: u8 = 0x30;
    const FASTER: i32 = 0x8880;
    let round = scene.around.ground.round;
    let camera = scene.around.camera[0];
    if let Some(police) = scene.police {
        let x = whole(this.place[0]) + camera - police.view;
        set_whole(&mut this.place[0], x);
    }
    match this.done {
        0 => {
            begins(this, rules, 0, 0, round);
            this.timer = 40;
            this.done = if this.part == 0 { 1 } else { 3 };
            if this.part == 0 {
                this.visible = false;
                scene.orders.ask(noise::ROCKETS_COME);
            }
        }
        1 => {
            if !ends(&mut this.timer) {
                return true;
            }
            this.timer = 2;
            let Some(place) = thing::free(scene.others, Some(scene.index), PLACES) else {
                return true;
            };
            let number = usize::from(this.second_timer) % PLACES_OF_ROCKETS;
            let [along, across] = rules.police.launches[number];
            let mut rocket = Enemy { part: 1, animated: true, ..Enemy::new(ROCKETS, Doing::Burn) };
            set_whole(&mut rocket.speed[0], 8);
            set_whole(&mut rocket.speed[2], 14);
            set_whole(&mut rocket.place[1], across);
            set_whole(&mut rocket.place[0], along + camera - 0x30);
            scene.others[place] = Some(rocket);
            this.second_timer += 1;
            if this.second_timer >= LAST {
                (this.done, this.timer) = (5, 56);
            }
        }
        3 => {
            this.speed[2] += FASTER;
            advance(this);
            let [x, depth, height] = this.place.map(whole);
            let (floor, level) = scene.around.ground.at(x, depth, height);
            if floor == Floor::Air || level == 0 {
                return true;
            }
            if let Some(police) = scene.police {
                police.quakes |= !core::mem::replace(&mut police.heard, true);
                police.ends = true;
            }
            this.done = 4;
            this.begin(rules, EXPLODES, false);
        }
        4 => return this.frame < 7,
        _ => {
            if ends(&mut this.timer) {
                *scene.police = None;
                return false;
            }
        }
    }
    true
}

/// Another flame to a side. If there is no place, it tries again in the next step.
fn spread(this: &mut Enemy, side: u8, rules: &Rules, scene: &mut Scene) {
    let Some(place) = thing::free(scene.others, Some(scene.index), PLACES) else {
        this.done -= 1;
        this.timer = 1;
        return;
    };
    let number = this.puffs + 1;
    let [along, across] = rules.police.path[usize::from(number)].map(i16::from);
    let mut flame = Enemy::new(FIRE, Doing::Burn);
    (flame.part, flame.puffs) = (side, number);
    let [x, depth, height] = this.place.map(whole);
    let along = if side == 1 { along } else { -along };
    flame.place = [x + along, depth + across, height].map(|place| i32::from(place) << 16);
    scene.others[place] = Some(flame);
}

/// A player calls: the enemies stop, and lose all their energy.
pub(crate) fn call(others: &mut [Option<Enemy>]) {
    let enemies = others.iter_mut().take(ENEMIES).flatten();
    for enemy in
        enemies.filter(|enemy| enemy.visible && enemy.doing != Doing::Foreign && enemy.is_common())
    {
        (enemy.doing, enemy.done, enemy.energy) = (Doing::Stop, 0, -1);
        enemy.part = whole(enemy.place[0]) as u8 & 3;
    }
    // If there is no place, the program uses the first one.
    let places = ENEMIES..LAST.min(others.len());
    if let Some(place) = places.clone().find(|i| others[*i].is_none()).or(places.clone().next()) {
        others[place] = Some(Enemy::new(KIND, Doing::Police));
    }
}

/// What the object that waits does in a step. Says whether it is still there.
pub(crate) fn act(this: &mut Enemy, scene: &mut Scene) -> bool {
    this.done |= 1;
    this.visible = false;
    if let Some(police) = scene.police
        && police.by_second
    {
        this.done |= 4;
        return !police.ends || police.knock_next(scene.others);
    }
    let (police, others) = (scene.around.police, &mut *scene.others);
    let Some(police) = police.filter(|police| police.line != 0) else { return true };
    for enemy in others.iter_mut().take(ENEMIES).flatten() {
        let falls = enemy.animation & !2 == FALLING;
        let safe = enemy.is_coming()
            || if police.ends {
                falls && enemy.frame != LYING
            } else {
                falls || whole(enemy.place[1]) <= police.line
            };
        if enemy.visible && enemy.doing != Doing::Foreign && enemy.is_common() && !safe {
            (enemy.doing, enemy.done, enemy.toucher) = (Doing::Down, 0, Some(Who::Player(0)));
        }
    }
    !police.ends
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        enemy::tests::{enemy, rules as enemy_rules},
        ground::Ground,
        player::{
            Around,
            tests::{around, fighter},
        },
        stage::Loader,
        world::World,
    };
    use alloc::vec::Vec;

    /// The left side of the picture when the player calls.
    const FROM: i16 = 0x500;

    struct Street {
        world: World,
        camera: Camera,
        rules: Rules,
        /// What has been heard, and how many flames there have been at once.
        heard: Vec<u8>,
        most: usize,
    }

    /// Somebody has just called.
    fn called(others: &[Enemy]) -> Street {
        let from = i32::from(FROM) << 16;
        let camera = Camera {
            place: [from, 0],
            limits: [0, i32::from(FROM) << 17],
            shakes: 0,
            ship: None,
            lift: None,
        };
        let mut rules = enemy_rules();
        rules.police.flame = [0xFF; 12];
        rules.police.flame[..3].copy_from_slice(&[4, 8, BURNS]);
        let mut world = World::new(fighter());
        world.player.place[0] = from + (100 << 16);
        for (place, other) in world.others.iter_mut().zip(others) {
            *place = Some(*other);
        }
        call(&mut world.others);
        world.police = Some(Police::called(from, false, false));
        Street { world, camera, rules, heard: Vec::new(), most: 0 }
    }

    impl Street {
        fn step(&mut self) {
            let ground = Ground::flat(Floor::Still, 160);
            let World { police, stage, others, .. } = &mut self.world;
            if let Some(police) = police {
                police.view = self.camera.pixels()[0];
                police.colors = None;
                police.move_picture(0, &mut self.camera, stage, others);
            }
            let around =
                Around { camera: self.camera.pixels(), police: *police, ..around(&ground) };
            self.world.move_enemies(&self.rules, &around);
            // The cells are ready when the picture gets there. The car would be too far before that.
            if self.world.police.is_none_or(|police| police.view == self.camera.pixels()[0]) {
                self.world.stage.loader = Loader::default();
            }
            self.heard.extend(core::mem::take(&mut self.world.orders).iter());
            let flames = self.world.others.iter().flatten().filter(|other| other.kind == FIRE);
            self.most = self.most.max(flames.count());
        }

        /// Steps until something happens.
        fn until(&mut self, happens: impl Fn(&Self) -> bool) -> u32 {
            for steps in 1..1000 {
                self.step();
                if happens(self) {
                    return steps;
                }
            }
            panic!("it does not happen");
        }

        fn way(&self) -> Option<Way> {
            self.world.police.map(|police| police.way)
        }
    }

    #[test]
    fn the_picture_goes_to_see_the_car_and_comes_back() {
        let mut street = called(&[]);
        street.until(|street| street.world.others.iter().flatten().any(|other| other.kind == CAR));
        assert_eq!(street.camera.pixels()[0], FROM - MADE as i16);
        street.until(|street| street.way() == Some(Way::Back));
        assert_eq!(street.camera.pixels()[0], FROM - 0x300);
        assert_eq!(street.heard, [noise::CAR, noise::CAR_STOPS, noise::SHOT]);
        street.until(|street| street.way() == Some(Way::Here));
        assert_eq!(street.camera.pixels()[0], FROM);
        assert!(street.world.others.iter().flatten().all(|other| other.kind != CAR));
    }

    #[test]
    fn the_flames_go_to_both_sides_and_the_scene_ends() {
        let mut street = called(&[]);
        street.until(|street| street.world.police.is_none());
        // The first one, and one more to each side each time, while those before burn.
        assert!(street.most > 2 && street.most.is_multiple_of(2), "{}", street.most);
        assert_eq!(street.heard[3..], [noise::SHOT_FALLS, noise::FIRE]);
        street.step();
        assert_eq!(street.world.others.iter().flatten().count(), 0);
    }

    #[test]
    fn the_fire_knocks_down_those_that_stand() {
        let mut other = enemy(i32::from(FROM) + 150);
        other.visible = true;
        let mut street = called(&[other]);
        let doing = |street: &Street| street.world.others[0].map(|other| other.doing);
        assert_eq!(doing(&street), Some(Doing::Stop));
        street.until(|street| doing(street) == Some(Doing::Down));
        assert!(street.world.police.is_some_and(|police| police.line != 0));
        assert!(street.world.others[0].is_some_and(|other| other.energy < 0));
    }
}
