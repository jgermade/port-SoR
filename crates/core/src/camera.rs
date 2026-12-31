//! Which part of a round is in the picture. The program does it at `$018AF8`.

use crate::{
    player::{ONE, set_whole, whole},
    rom::Rom,
    round::ROUNDS,
    stage::Stage,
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
}

impl Camera {
    /// At the start of a round, where the picture can go until some place.
    pub(crate) fn at_start(round: u16, start: [i16; 2], stop: i16) -> Self {
        let long = |at: i16| i32::from(at) << 16;
        Self {
            place: start.map(long),
            limits: [start[0], stop].map(long),
            shakes: 0,
            ship: (round == SHIP).then(|| Ship::new(start[0])),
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

    /// A step of that.
    pub(crate) fn shake(&mut self) {
        if self.shakes > 0 {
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
        Camera { place: [x * ONE, 0], limits: [0, 100 * ONE], shakes: 0, ship: None }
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
}
