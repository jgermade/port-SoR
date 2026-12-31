//! What the game asks the sound for in a step.
//!
//! The program keeps the numbers in three bytes until the sound takes them, and does not ask twice for the same one:
//! see [`crate::sound::driver`].

/// The numbers of the sounds that the actions have.
pub mod noise {
    /// Those that jump.
    pub const JUMP: u8 = 0xA0;
    /// Landing on the feet.
    pub const LAND: u8 = 0xA1;
    /// The player is hit.
    pub const HURT: u8 = 0xA2;
    /// Somebody falls on the floor, or the picture shakes.
    pub const CRASH: u8 = 0xA3;
    /// The whip has hit the player.
    pub const WHIPPED: u8 = 0xA4;
    /// The knife has hit the player.
    pub const STABBED: u8 = 0xA5;
    /// A hit goes through the air.
    pub const SWING: u8 = 0xA6;
    /// The same, with something long in the hands.
    pub const SWING_LONG: u8 = 0xA7;
    /// Something is thrown.
    pub const THROW: u8 = 0xA8;
    /// The last knee of the series, by player.
    pub const KNEE: [u8; 3] = [0xAF, 0xB0, 0xB1];
    /// An enemy is hit.
    pub const HIT: u8 = 0xB2;
    /// Sliding along the floor.
    pub const SLIDE: u8 = 0xB3;
    /// Something to eat.
    pub const FOOD: u8 = 0xBB;
    /// Another life.
    pub const LIFE: u8 = 0xBE;
    /// Another answer is chosen, of those of who has no lives left.
    pub const CHOICE: u8 = 0xB9;
    /// The music of the end, when nobody goes on.
    pub const GAME_OVER: u8 = 0x82;
    /// The time is over.
    pub const TIME_OVER: u8 = 0xBF;
    /// A barrel breaks.
    pub const BREAK: u8 = 0xC0;
    /// A cone flies away.
    pub const CONE: u8 = 0xC1;
    /// A cone of the bridge flies away.
    pub const CONE_OF_BRIDGE: u8 = 0xC5;
    /// Points, or another call to the police.
    pub const PRIZE: u8 = 0xC7;
    /// Tyres that are hit, and that touch the floor.
    pub const TYRE: u8 = 0xC4;
    /// A box breaks.
    pub const BOX: u8 = 0xC2;
    /// A press falls.
    pub const PRESS: u8 = 0xC6;
    /// The lift moves.
    pub const LIFT: u8 = 0xC8;
    /// It stops.
    pub const LIFT_STOPS: u8 = 0xC9;
    /// A shutter goes up.
    pub const SHUTTER: u8 = 0xCA;
    /// The arrow that says that the street goes on.
    pub const ARROW: u8 = 0xCF;
    /// An effort, by player.
    pub const SHOUT: [u8; 3] = [0xDB, 0xD0, 0xD2];
    /// A life is lost, by player.
    pub const DIE: [u8; 3] = [0xD6, 0xD7, 0xD4];
    /// The twins at the end of the fifth round make an effort.
    pub const TWIN_SHOUT: u8 = 0xD3;
    /// The enemy of the whip dies, or begs, and the twins die.
    pub const WHIPPER: u8 = 0xD5;
    /// The other enemies die, by the parity of where they are.
    pub const CRY: [u8; 2] = [0xD8, 0xD9];
    /// The enemy of the end of the round dies.
    pub const BOSS_CRY: u8 = 0xDA;
    /// Its boomerang is thrown, or comes back.
    pub const BOOMERANG: u8 = 0xB5;
    /// The one of the fourth round breathes fire.
    pub const BREATH: u8 = 0xB6;
    /// Claws go through the air.
    pub const CLAWS: u8 = 0xB4;
    /// The player hits the boomerang.
    pub const BOOMERANG_FALLS: u8 = 0xB7;
    /// A post flies away.
    pub const POST: u8 = 0xB7;
    /// The car of the police comes, and stops.
    pub const CAR: u8 = 0xCE;
    /// See [`CAR`].
    pub const CAR_STOPS: u8 = 0xAE;
    /// Whoever is in it shoots, and the shot comes down and burns.
    pub const SHOT: u8 = 0xA9;
    /// See [`SHOT`].
    pub const SHOT_FALLS: u8 = 0xAA;
    /// See [`SHOT`].
    pub const FIRE: u8 = 0xAD;
    /// The rockets go.
    pub const ROCKET: u8 = 0xCD;
    /// They come down.
    pub const ROCKETS_COME: u8 = 0xAC;
    /// The music goes away before the end of the round, and then this one comes.
    pub const HUSH: u8 = 0xE0;
    /// See [`HUSH`].
    pub const BOSS_MUSIC: u8 = 0x87;
    /// The points of a round are counted, and the music that there is then.
    pub const COUNT: u8 = 0xBC;
    /// See [`COUNT`].
    pub const COUNT_MUSIC: u8 = 0x8E;
    /// The music goes away.
    pub const FAREWELL: u8 = 0xE1;
    /// The music of each round, from 0 on.
    pub const MUSIC: [u8; 8] = [0x81, 0x8B, 0x84, 0x8C, 0x85, 0x89, 0x86, 0x88];
}

/// As many as anything asks for in a step.
const MOST: usize = 8;

/// What is asked for in a step, in order, without repeating.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Orders {
    // 0 is no sound.
    all: [u8; MOST],
}

impl Orders {
    /// Asks for a sound.
    pub fn ask(&mut self, number: u8) {
        for place in &mut self.all {
            if *place == number {
                return;
            }
            if *place == 0 {
                *place = number;
                return;
            }
        }
    }

    /// Takes back a sound.
    pub(crate) fn forget(&mut self, number: u8) {
        if let Some(at) = self.all.iter().position(|place| *place == number) {
            self.all.copy_within(at + 1.., at);
            self.all[MOST - 1] = 0;
        }
    }

    /// What has been asked for.
    pub fn iter(&self) -> impl Iterator<Item = u8> + '_ {
        self.all.iter().copied().take_while(|number| *number != 0)
    }

    /// Asks for what others have asked for.
    pub(crate) fn add(&mut self, others: Self) {
        for number in others.iter() {
            self.ask(number);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    #[test]
    fn nothing_is_asked_for_twice() {
        let mut orders = Orders::default();
        for number in [3, 1, 3, 2, 1] {
            orders.ask(number);
        }
        let mut more = Orders::default();
        more.add(orders);
        more.ask(9);
        assert_eq!(more.iter().collect::<Vec<_>>(), [3, 1, 2, 9]);
        for number in 20..40 {
            more.ask(number);
        }
        assert_eq!(more.iter().count(), MOST);
    }

    #[test]
    fn an_order_is_taken_back() {
        let mut orders = Orders::default();
        [3, 1, 2].into_iter().for_each(|number| orders.ask(number));
        orders.forget(1);
        orders.forget(7);
        assert_eq!(orders.iter().collect::<Vec<_>>(), [3, 2]);
    }
}
