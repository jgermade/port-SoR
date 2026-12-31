//! Which part of a round is in the picture. The program does it at `$018AF8`.

use crate::{
    player::{ONE, set_whole, whole},
    rom::Rom,
    round::ROUNDS,
    stage::{LIFT, Stage},
};

/// Offsets from here to where the picture stops in each segment. The last round goes to the left, and has its own.
const STOPS: u32 = 0x1_95D8;
const STOPS_BACK: u32 = STOPS + 14;
/// Segments with a stop, at most.
const COUNT: usize = 7;
/// The last round goes to the left.
const LAST: u16 = ROUNDS - 1;
/// Between these places of the screen, plus 128, the player moves without the picture.
const MIDDLE: [i32; 2] = [0x110 * ONE, 0x130 * ONE];
/// The most that it advances in a step.
const FASTEST: i32 = 3 * ONE;

/// The fifth round is on a ship.
pub(crate) const SHIP: u16 = 4;
/// How the far plane of that round moves: the first line of each strip, its part of what the picture moves, and what it
/// moves on its own before that.
pub(crate) const STRIPS: [(usize, [i32; 2], i32); 4] =
    [(0, [1, 8], 8), (80, [1, 4], 8), (112, [1, 2], 6), (128, [3, 4], 6)];

/// Where the picture stops in a round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stops([u16; COUNT]);

impl Stops {
    /// Reads those of a round, from 0 on.
    pub fn read(rom: &Rom, round: u16) -> Result<Self, crate::DataError> {
        let start = if round == LAST { STOPS_BACK } else { STOPS };
        let mut all = [0; COUNT];
        for (address, stop) in (start..).step_by(2).zip(&mut all) {
            *stop = rom.u16(address).ok_or(crate::DataError { address })?;
        }
        Ok(Self(all))
    }

    /// Where the picture stops in a segment.
    pub(crate) fn of(&self, segment: u16) -> u16 {
        self.0.get(usize::from(segment)).copied().unwrap_or(u16::MAX)
    }
}

/// What moves on its own in the ship.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ship {
    /// Steps until it is pushed the other way.
    left: u8,
    /// How much its speed changes in each step, and its speed, with 16 bits of fraction.
    push: i32,
    speed: i32,
    /// Where the picture was in the step before.
    before: i16,
    /// How far each strip of the far plane is.
    pub(crate) far: [i16; STRIPS.len()],
}

impl Ship {
    fn new(from: i16) -> Self {
        // It begins in the middle of a push.
        Self { left: 20, push: -0x800, speed: 0, before: from, far: [0; STRIPS.len()] }
    }
}

/// The lift of the seventh round. The picture stays with it, and what is far goes by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rise {
    /// The left and upper sides of what is seen of the far plane, and those of the step before.
    pub(crate) far: [i16; 2],
    before: [i16; 2],
    /// Where it stops.
    to: i16,
    /// Steps until the next push, those that it has had, and whether it is being pushed.
    left: u8,
    pushes: u8,
    pushed: bool,
    /// It has already moved in this segment.
    moved: bool,
    /// In the scene of the police the near plane goes behind the far one, and then it comes down.
    follows: bool,
    sinks: bool,
}

impl Rise {
    /// Steps between pushes.
    const EACH: u8 = 2;

    fn new(far: [i16; 2]) -> Self {
        Self {
            far,
            before: far,
            to: far[1],
            left: 0,
            pushes: 0,
            pushed: false,
            moved: false,
            follows: false,
            sinks: false,
        }
    }

    /// A push when it begins to move, or stops. Says how much the picture moves.
    fn push(&mut self, stage: &mut Stage) -> i16 {
        /// Between two of the places where it stops.
        const FLOOR: i16 = 0x100;
        if !self.pushed {
            return 0;
        }
        self.left = self.left.wrapping_sub(1);
        if self.left != 0 {
            return 0;
        }
        (self.left, self.pushes) = (Self::EACH, self.pushes + 1);
        if self.pushes < 3 {
            stage.lift.shook = true;
            return if self.pushes == 1 { -3 } else { 3 };
        }
        self.pushed = false;
        if !core::mem::replace(&mut self.moved, true) {
            stage.lift.moves = true;
            self.to = FIRST - FLOOR * stage.segment as i16;
        }
        0
    }

    /// The far plane goes down until the lift stops.
    fn go_by(&mut self, stage: &mut Stage) {
        self.before = self.far;
        if stage.lift.moves {
            if self.far[1] == self.to {
                stage.lift.moves = false;
                (self.pushes, self.pushed) = (0, true);
            } else {
                self.far[1] -= 1;
            }
        }
    }
}

/// Where the far plane is before the lift moves, and where the scene of the police is.
const FIRST: i16 = 0x500;

/// The part of the street that is in the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Camera {
    /// Its left and upper sides, with 16 bits of fraction.
    pub place: [i32; 2],
    /// Between these places along the street.
    pub limits: [i32; 2],
    /// Steps that the picture shakes.
    pub shakes: u8,
    /// Only in the round that has it.
    pub ship: Option<Ship>,
    /// Only in the round that has it.
    pub lift: Option<Rise>,
}

impl Camera {
    /// At the start of a round, where the picture can go until some place.
    pub(crate) fn at_start(round: u16, start: [i16; 2], stop: i16) -> Self {
        let long = |at: i16| i32::from(at) << 16;
        let stop = if round == LIFT { start[0] } else { stop };
        Self {
            place: start.map(long),
            limits: [start[0], stop].map(long),
            shakes: 0,
            ship: (round == SHIP).then(|| Ship::new(start[0])),
            lift: (round == LIFT).then(|| Rise::new([start[0], FIRST])),
        }
    }

    /// The ship begins to go up and down again, from its place.
    pub(crate) fn calm(&mut self) {
        if let Some(ship) = &mut self.ship {
            *ship = Ship { before: ship.before, far: ship.far, ..Ship::new(0) };
        }
    }

    /// The ship goes up and down, and the sea and the clouds go by.
    pub(crate) fn sail(&mut self) {
        const STEPS: u8 = 40;
        let now = self.pixels()[0];
        let Some(ship) = &mut self.ship else { return };
        let moved = i32::from(now.wrapping_sub(core::mem::replace(&mut ship.before, now)));
        for (far, (_, [part, of], own)) in ship.far.iter_mut().zip(STRIPS) {
            *far = far.wrapping_add(((moved + own) * part / of) as i16);
        }
        ship.speed += ship.push;
        ship.left -= 1;
        if ship.left == 0 {
            (ship.left, ship.push) = (STEPS, -ship.push);
        }
        self.place[1] = self.place[1].wrapping_add(ship.speed);
    }

    /// Whether the police cannot come, because the lift is going to move, or moves.
    pub(crate) fn is_busy(&self, stage: &Stage) -> bool {
        self.lift.is_some_and(|lift| stage.goes_on || lift.pushed || stage.lift.moves)
    }

    /// What the near plane does in the lift. Says whether it begins to move.
    fn ride(&mut self, stage: &mut Stage) -> bool {
        self.follow_far();
        let Some(lift) = self.lift.as_mut().filter(|lift| !lift.follows) else { return false };
        let y = whole(self.place[1]).wrapping_add(lift.push(stage));
        set_whole(&mut self.place[1], y);
        let begins = core::mem::take(&mut stage.goes_on);
        if begins {
            stage.segment += 1;
            (lift.left, lift.pushes, lift.pushed, lift.moved) = (Rise::EACH, 0, true, false);
        }
        lift.go_by(stage);
        begins
    }

    /// The police come to the lift: how much higher the street is where they are.
    pub(crate) fn rise_of_scene(&self) -> i16 {
        self.lift.map_or(0, |lift| FIRST - lift.to)
    }

    /// What is far goes up or down in the scene of the police. Says whether it gets there.
    pub(crate) fn climb(&mut self, up: bool) -> bool {
        const FAST: i16 = 16;
        self.follow_far();
        let Some(lift) = &mut self.lift else { return true };
        (lift.before, lift.follows) = (lift.far, true);
        let goal = if up { FIRST } else { lift.to };
        lift.far[1] =
            if up { (lift.far[1] + FAST).min(goal) } else { (lift.far[1] - FAST).max(goal) };
        if lift.far[1] == goal && !up {
            self.place[1] = 0;
        }
        lift.far[1] == goal
    }

    /// The same along the street. Says where it is.
    pub(crate) fn slide(&mut self, speed: i16) -> i16 {
        self.follow_far();
        let most = whole(self.limits[1]);
        let Some(lift) = &mut self.lift else { return 0 };
        lift.before = lift.far;
        lift.far[0] = (lift.far[0] + speed).min(most).max(0);
        lift.far[0]
    }

    /// It is again where it was along the street, and only has to go down.
    pub(crate) fn come_down(&mut self, x: i16) {
        set_whole(&mut self.place[0], x);
        if let Some(lift) = &mut self.lift {
            lift.sinks = true;
        }
    }

    /// In the scene of the police, the near plane does what the far one has done in the step before.
    fn follow_far(&mut self) {
        const NEAR: i16 = 8;
        let Some(lift) = self.lift.as_mut().filter(|lift| lift.follows) else { return };
        let most = [whole(self.limits[1]), i16::MAX];
        for (i, most) in most.into_iter().enumerate() {
            let moved = lift.far[i].wrapping_sub(lift.before[i]);
            let at = whole(self.place[i]).wrapping_add(moved);
            set_whole(&mut self.place[i], at.min(most).max(0));
        }
        if lift.sinks && whole(self.place[1]) < NEAR {
            (self.place[1], lift.follows, lift.sinks) = (0, false, false);
        }
        lift.before = lift.far;
    }

    /// Its left and upper sides, in pixels.
    pub fn pixels(&self) -> [i16; 2] {
        self.place.map(whole)
    }

    /// How far it can still go. The program compares words.
    pub fn ahead(&self) -> u16 {
        (whole(self.limits[1]) as u16).wrapping_sub(whole(self.limits[0]) as u16)
    }

    /// Begins to shake, if something asks for it and it does not do it already. Says whether it begins.
    pub(crate) fn start_shaking(&mut self, asked: bool) -> bool {
        const STEPS: u8 = 8;
        let begins = asked && self.shakes == 0;
        if begins {
            self.shakes = STEPS;
        }
        begins
    }

    /// A step of that. The lift does not do it, so there it never ends.
    pub(crate) fn shake(&mut self) {
        if self.shakes > 0 && self.lift.is_none() {
            self.shakes -= 1;
            let moved = if self.shakes % 2 == 1 { 3 } else { -3 };
            let y = whole(self.place[1]).wrapping_add(moved);
            set_whole(&mut self.place[1], y);
        }
    }

    /// Follows the player, who was drawn at some place of the screen, plus 128. Says whether the picture can begin to
    /// go on, which is when the arrow appears.
    pub fn follow(&mut self, stops: &Stops, stage: &mut Stage, seen: u16) -> bool {
        self.look(stops, stage, [Some(seen), None], false)
    }

    /// The same with those who are here: with two of them, both have to pull. If one calls the police in this step, the
    /// picture can already go back.
    pub(crate) fn look(
        &mut self,
        stops: &Stops,
        stage: &mut Stage,
        seen: [Option<u16>; 2],
        calls: bool,
    ) -> bool {
        if self.lift.is_some() {
            return self.ride(stage);
        }
        let goes_on = core::mem::take(&mut stage.goes_on);
        if goes_on {
            stage.segment += 1;
            set_whole(&mut self.limits[1], stops.of(stage.segment) as i16);
        }
        // It never goes back.
        self.limits[0] = self.place[0];
        let least = if calls { 0 } else { self.limits[0] };
        self.shake();
        let seen = || seen.into_iter().flatten().map(|seen| i32::from(seen) << 16);
        let far = match (seen().min(), seen().max()) {
            (Some(first), Some(last)) if last >= MIDDLE[1] => {
                (last - MIDDLE[1]).min(first - MIDDLE[0]).max(0)
            }
            (Some(first), Some(last)) => (last - MIDDLE[1]).max(first - MIDDLE[0]).min(0),
            _ => 0,
        };
        let moved = self.place[0] + far.clamp(-FASTEST, FASTEST);
        self.place[0] = moved.min(self.limits[1]).max(least);
        goes_on
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOPS: Stops = Stops([100, 900, 0xFFFF, 0, 0, 0, 0]);

    fn camera(x: i32) -> Camera {
        Camera { place: [x * ONE, 0], limits: [0, 100 * ONE], shakes: 0, ship: None, lift: None }
    }

    #[test]
    fn follows_the_player_who_leaves_the_middle() {
        let moved = |seen| {
            let mut camera = camera(50);
            camera.follow(&STOPS, &mut Stage::default(), seen);
            camera.pixels()[0]
        };
        assert_eq!([0x110, 0x12F, 0x130, 0x132, 0x150].map(moved), [50, 50, 50, 52, 53]);
        // It never goes back.
        assert_eq!(moved(0x80), 50);
    }

    #[test]
    fn stops_until_the_street_goes_on() {
        let (mut camera, mut stage) = (camera(99), Stage::default());
        for _ in 0..2 {
            assert!(!camera.follow(&STOPS, &mut stage, 0x180));
            assert_eq!(camera.pixels()[0], 100);
        }
        assert_eq!(camera.ahead(), 0);
        stage.goes_on = true;
        assert!(camera.follow(&STOPS, &mut stage, 0x180));
        assert_eq!((camera.pixels()[0], stage.segment, stage.goes_on), (103, 1, false));
        assert_eq!(camera.ahead(), 800);
    }

    #[test]
    fn shakes_and_comes_back() {
        let (mut camera, mut stage) = (Camera { shakes: 4, ..camera(0) }, Stage::default());
        let ys = [0; 5].map(|_| {
            camera.follow(&STOPS, &mut stage, 0x110);
            camera.pixels()[1]
        });
        assert_eq!(ys, [3, 0, 3, 0, 0]);
    }

    #[test]
    fn the_ship_goes_up_and_down() {
        let mut camera = Camera::at_start(SHIP, [0x300, 0], 0x4C0);
        let mut ys = alloc::vec![];
        for _ in 0..80 {
            camera.sail();
            ys.push(camera.pixels()[1]);
        }
        assert_eq!((ys[0], ys.iter().min(), camera.place[1]), (-1, Some(&-13), 0));
        assert_eq!(camera.ship.unwrap().far, [80, 160, 240, 320]);
        set_whole(&mut camera.place[0], 0x303);
        camera.sail();
        assert_eq!(camera.ship.unwrap().far, [81, 162, 244, 326]);
        assert_eq!(Camera::at_start(3, [0, 0], 0).ship, None);
        // The scene of the police begins the movement again, but the sea stays where it was.
        (0..30).for_each(|_| camera.sail());
        let far = camera.ship.unwrap().far;
        camera.calm();
        camera.place[1] = 0;
        assert_eq!(camera.ship.unwrap().far, far);
        camera.sail();
        assert_eq!(camera.pixels()[1], -1);
    }

    #[test]
    fn two_players_have_to_pull_together() {
        let moved = |seen: [Option<u16>; 2]| {
            let mut camera = camera(50);
            camera.look(&STOPS, &mut Stage::default(), seen, false);
            camera.pixels()[0]
        };
        assert_eq!(moved([Some(0x150), Some(0x140)]), 53);
        // One at the left side keeps it, or lets it go only as far as they are from there.
        assert_eq!(moved([Some(0x150), Some(0xA0)]), 50);
        assert_eq!(moved([Some(0x112), Some(0x150)]), 52);
        // Who is not here does not count.
        assert_eq!(moved([None, Some(0x150)]), 53);
        assert_eq!(moved([None, None]), 50);
        // It goes back only when one of them calls the police.
        let mut camera = Camera { limits: [0, 100 * ONE], ..camera(50) };
        camera.look(&STOPS, &mut Stage::default(), [Some(0x100), None], true);
        assert_eq!(camera.pixels()[0], 47);
    }

    /// The lift has just begun to move in the first segment.
    fn lift() -> (Camera, Stage) {
        let camera = Camera::at_start(LIFT, [0x300, 0], 0x4C0);
        let mut stage = Stage::default();
        stage.goes_on = true;
        (camera, stage)
    }

    fn far(camera: &Camera) -> [i16; 2] {
        camera.lift.unwrap().far
    }

    #[test]
    fn the_lift_goes_up_with_a_push_at_each_end() {
        let (mut camera, mut stage) = lift();
        assert!(camera.is_busy(&stage));
        assert!(camera.follow(&STOPS, &mut stage, 0x180));
        let mut ys = alloc::vec![];
        while !stage.lift.moves && ys.len() < 100 {
            assert!(!camera.follow(&STOPS, &mut stage, 0x180));
            assert!(camera.is_busy(&stage));
            ys.push(camera.pixels()[1]);
        }
        assert_eq!(ys, [0, -3, -3, 0, 0, 0]);
        assert_eq!((stage.segment, core::mem::take(&mut stage.lift.shook)), (1, true));
        let mut steps = 0;
        while stage.lift.moves && steps < 1000 {
            camera.follow(&STOPS, &mut stage, 0x180);
            steps += 1;
        }
        // The first one was in the step before.
        assert_eq!((steps, far(&camera)), (0x100, [0x300, 0x400]));
        assert!(!stage.lift.shook && camera.is_busy(&stage));
        let pushes = [0; 7].map(|_| {
            camera.follow(&STOPS, &mut stage, 0x180);
            camera.pixels()
        });
        assert_eq!(pushes.map(|[_, y]| y), [0, -3, -3, 0, 0, 0, 0]);
        // The picture does not follow anybody, nor shakes with what falls.
        assert!(pushes.iter().all(|[x, _]| *x == 0x300));
        assert!(stage.lift.shook && !stage.lift.moves && !camera.is_busy(&stage));
        assert!(camera.start_shaking(true) && !camera.start_shaking(true));
        camera.follow(&STOPS, &mut stage, 0x180);
        assert_eq!(camera.pixels(), [0x300, 0]);
        assert!(!camera.start_shaking(true));
    }

    #[test]
    fn what_is_near_goes_behind_what_is_far_when_the_police_come_to_the_lift() {
        let (mut camera, mut stage) = lift();
        let stops = (0..1000).any(|_| {
            camera.follow(&STOPS, &mut stage, 0x180);
            stage.segment > 0 && !camera.is_busy(&stage)
        });
        assert!(stops);
        assert_eq!(camera.rise_of_scene(), 0x100);
        assert!(!camera.climb(true));
        assert_eq!((far(&camera), camera.pixels()), ([0x300, 0x410], [0x300, 0]));
        assert!(!camera.climb(true));
        assert_eq!((far(&camera), camera.pixels()), ([0x300, 0x420], [0x300, 0x10]));
        assert_eq!((3..100).find(|_| camera.climb(true)), Some(16));
        assert!((0..100).any(|_| camera.slide(-16) <= 0));
        camera.slide(0);
        assert_eq!((far(&camera), camera.pixels()), ([0, 0x500], [0, 0x100]));
        assert!((0..100).any(|_| camera.slide(16) >= 0x300));
        camera.come_down(0x300);
        assert_eq!((1..100).find(|_| camera.climb(false)), Some(16));
        // Only the last step of what is near is left.
        assert_eq!((far(&camera), camera.pixels()), ([0x300, 0x400], [0x300, 0]));
        assert!(camera.lift.unwrap().follows);
        camera.follow(&STOPS, &mut stage, 0x180);
        assert!(!camera.lift.unwrap().follows);
        assert_eq!((camera.pixels(), stage.segment), ([0x300, 0], 1));
    }
}
