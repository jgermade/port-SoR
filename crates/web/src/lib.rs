//! The game for a web page. The page asks for a place to leave the ROM, starts a round, and then asks for each step with
//! the buttons that are down; the picture and the sound are read from the memory of this module.

use port_sor_core::{
    best::Best,
    game::{Game, Moment, Setup},
    last::Left,
    palette::rgb,
    player::{Pad, button},
    rom::{self, Rom},
    sound::Sound,
};

pub mod exports;

/// The rounds that can be played.
pub const ROUNDS: u16 = 5;

/// Everything that the page sees.
#[derive(Default)]
pub struct Player {
    /// Where the page leaves the ROM.
    pub file: Vec<u8>,
    /// What went wrong, or how the round ended, for the person who plays.
    pub message: String,
    /// The last picture: red, green, blue and an opaque byte.
    pub picture: Vec<u8>,
    /// The samples of the last picture, left and right.
    pub samples: Vec<i16>,
    // The sound reads from the ROM all the time, so the ROM stays until the page is closed.
    rom: Option<&'static Rom>,
    game: Option<Game>,
    sound: Option<Sound<'static>>,
    held: [u8; 2],
    /// The table of the best ones, which stays from one game to another.
    pub best: Option<Best>,
}

impl Player {
    /// Takes the ROM, which can be in a zip file. Says whether it is one that can be played.
    pub fn load(&mut self) -> bool {
        let file = std::mem::take(&mut self.file);
        self.rom = None;
        match Rom::load(&file) {
            Ok(rom) if rom.edition().game == rom::Game::One => {
                self.rom = Some(Box::leak(Box::new(rom)));
                self.message.clear();
            }
            Ok(_) => self.message = "Only the first Streets of Rage can be played so far.".into(),
            Err(error) => self.message = error.to_string(),
        }
        self.rom.is_some()
    }

    /// Begins a round.
    pub fn start(&mut self, setup: Setup) -> bool {
        let Some(rom) = self.rom else { return false };
        self.held = [0; 2];
        let game = Game::new(rom.clone(), setup).and_then(|game| Ok((game, Sound::new(rom)?)));
        match game {
            Ok((game, sound)) => {
                (self.game, self.sound) = (Some(game), Some(sound));
                self.message.clear();
                self.ask();
                self.draw()
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    fn fail(&mut self, message: String) -> bool {
        (self.game, self.message) = (None, message);
        false
    }

    /// A step with these buttons of each player down. Says for how many pictures it stays, or 0 when it is over.
    pub fn step(&mut self, held: [u8; 2]) -> u8 {
        let Some(game) = &mut self.game else { return 0 };
        let before = std::mem::replace(&mut self.held, held);
        let mut pads = [0, 1].map(|i| Pad { held: held[i], pressed: held[i] & !before[i] });
        // The page keeps START for the pause, so any other button skips the count of the points.
        for pad in &mut pads {
            if matches!(game.moment, Moment::Counting(_))
                && pad.pressed & (button::A | button::B | button::C) != 0
            {
                pad.held |= button::START;
            }
        }
        if let Err(error) = game.step(pads) {
            self.fail(error.to_string());
            return 0;
        }
        self.best = Some(game.best);
        let pictures = match game.moment {
            Moment::Playing => 2,
            Moment::Coming(_) | Moment::Late(_) | Moment::Leaving(_) | Moment::Counting(_) => 1,
            Moment::Finished => return self.go_on(),
            Moment::Over => {
                self.message = table(&game.best);
                0
            }
        };
        self.ask();
        self.draw();
        pictures
    }

    /// Whether there are two players, or were.
    pub fn has_two(&self) -> bool {
        self.game.as_ref().is_some_and(|game| {
            let mate = &game.world.mate;
            mate.here || mate.gone || mate.counted || game.left[1] != Left::Nothing
        })
    }

    /// Begins the next round. Says for how many pictures its first picture stays.
    fn go_on(&mut self) -> u8 {
        match self.game.take().map(Game::next) {
            Some(Ok(Some(game))) if game.round() < ROUNDS => self.game = Some(game),
            Some(Err(error)) => {
                self.fail(error.to_string());
                return 0;
            }
            _ => {
                self.fail("Well done! The other rounds are not here yet.".into());
                return 0;
            }
        }
        self.ask();
        u8::from(self.draw())
    }

    /// Gives the sound what the game asks for.
    fn ask(&mut self) {
        if let (Some(game), Some(sound)) = (&self.game, &mut self.sound) {
            game.orders.iter().for_each(|number| sound.order(number));
        }
    }

    /// The sound of the next picture. It goes on when the game waits.
    pub fn play(&mut self) {
        self.samples.clear();
        if let Some(sound) = &mut self.sound {
            self.samples.extend(sound.picture().into_iter().flatten());
        }
    }

    fn draw(&mut self) -> bool {
        let Some(game) = &self.game else { return false };
        match game.draw() {
            Ok(colors) => {
                self.picture.clear();
                self.picture.extend(colors.into_iter().flat_map(|color| {
                    let [red, green, blue] = rgb(color);
                    [red, green, blue, 0xFF]
                }));
                true
            }
            Err(error) => self.fail(error.0.to_string()),
        }
    }
}

/// The end of a game, and the best ones, with a mark next to those who have just written their name.
fn table(best: &Best) -> String {
    let mut all = String::from("Game over\n");
    for (i, entry) in best.0.iter().enumerate() {
        let letter =
            |letter: u8| if (1..=26).contains(&letter) { (b'@' + letter) as char } else { ' ' };
        let name: String = entry.name.into_iter().map(letter).collect();
        let marks = [1, 2].map(|bit| if entry.marks & bit != 0 { "◂" } else { "" }).concat();
        let place = i + 1;
        all +=
            &format!("\n{place:2}  {name}  {:06x}  round {} {marks:1}", entry.score, entry.round);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use port_sor_core::{best::Entry, count::Count, game::Start};

    const SETUP: Setup = Setup {
        round: 0,
        level: 1,
        random: 0,
        steps: 0,
        players: [Some(Start { player: 0, lives: 3, score: 0, calls: 1, extra: 0 }), None],
        gone: [None; 2],
        joins: None,
        continues: [0; 2],
        lives_again: 3,
        best: None,
    };

    #[test]
    fn the_best_ones_are_written() {
        let mut best = Best::default();
        best.0[1] = Entry { score: 0x01_2300, marks: 2, round: 5, name: [1, 26, 27], level: 1 };
        let all = table(&best);
        assert_eq!(all.lines().count(), 12);
        assert_eq!(all.lines().nth(3), Some(" 2  AZ   012300  round 5 ◂"));
    }

    #[test]
    fn says_what_is_wrong_with_a_file() {
        let mut player = Player { file: vec![1; 100], ..Player::default() };
        assert!(!player.load());
        assert!(!player.message.is_empty());
        assert!(!player.start(SETUP));
        assert_eq!(player.step([0; 2]), 0);
        player.play();
        assert!(player.samples.is_empty() && player.picture.is_empty());
    }

    #[test]
    #[cfg_attr(not(has_sor1), ignore = "needs the user's ROM in roms/sor1.zip")]
    fn goes_from_a_round_to_the_next_until_there_are_no_more() {
        let file = std::fs::read(env!("PORT_SOR_ROM_1_PATH")).unwrap();
        let mut player = Player { file, ..Player::default() };
        assert!(player.load() && player.start(SETUP));
        for round in 1..=ROUNDS {
            let game = player.game.as_mut().unwrap();
            assert_eq!(game.round() + 1, round);
            // The points are counted, and a button that is held skips it only when it goes down.
            game.moment = Moment::Counting(Count::new(1, 0x30, 1));
            let score = game.world.player.score;
            let mut pictures = 0;
            while player
                .game
                .as_ref()
                .is_some_and(|game| matches!(game.moment, Moment::Counting(_)))
            {
                pictures += 1;
                let held = if pictures > 200 && round != 1 { button::B } else { 0 };
                let stays = player.step([held, 0]);
                assert_eq!(stays, u8::from(player.game.is_some()));
            }
            assert_eq!(pictures > 600, round == 1, "{pictures}");
            if round < ROUNDS {
                assert!(player.game.as_ref().unwrap().world.player.score > score);
            }
        }
        assert!(player.game.is_none() && !player.message.is_empty());
        assert_eq!(player.step([0; 2]), 0);
    }

    #[test]
    #[cfg_attr(not(has_sor1), ignore = "needs the user's ROM in roms/sor1.zip")]
    fn the_second_one_comes_in_and_who_ends_writes_their_name() {
        let file = std::fs::read(env!("PORT_SOR_ROM_1_PATH")).unwrap();
        let mut player = Player { file, ..Player::default() };
        let mut setup = Setup { joins: Some(0), ..SETUP };
        setup.players[0].as_mut().unwrap().lives = 0;
        assert!(player.load() && player.start(setup));
        (0..100).for_each(|_| assert_ne!(player.step([0; 2]), 0));
        assert!(!player.has_two());
        (0..9).for_each(|_| assert_ne!(player.step([0, button::START]), 0));
        assert!(player.has_two());
        let game = player.game.as_mut().unwrap();
        // The time ends for both, and only the first one has enough points.
        (game.time, game.world.player.score) = ((1, 1), 90_500);
        let mut steps = 0;
        while player.step([if steps % 8 == 0 { button::C } else { 0 }, 0]) != 0 {
            steps += 1;
            assert!(steps < 3000);
        }
        assert!(player.message.contains(" AAA  090500  round 1 ◂"), "{}", player.message);
        // It stays for the next game.
        assert!(player.start(Setup { best: player.best, ..SETUP }));
        assert!(player.game.unwrap().best.0.iter().any(|entry| entry.score == 0x09_0500));
    }
}
