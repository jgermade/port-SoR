//! The game for a web page. The page asks for a place to leave the ROM, starts a round, and then asks for each step with
//! the buttons that are down; the picture and the sound are read from the memory of this module.

use port_sor_core::{
    game::{Game, Moment, Setup},
    palette::rgb,
    player::Pad,
    rom::{self, Rom},
    sound::Sound,
};

pub mod exports;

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
    held: u8,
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
        self.held = 0;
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

    /// A step with these buttons down. Says for how many pictures it stays, or 0 when it is over.
    pub fn step(&mut self, held: u8) -> u8 {
        let Some(game) = &mut self.game else { return 0 };
        let pressed = held & !self.held;
        self.held = held;
        if let Err(error) = game.step(Pad { held, pressed }) {
            self.fail(error.to_string());
            return 0;
        }
        let pictures = match game.moment {
            Moment::Playing => 2,
            Moment::Coming(_) | Moment::Late(_) | Moment::Leaving(_) => 1,
            Moment::Over | Moment::Finished => 0,
        };
        if let Some(bonuses) = game.bonuses() {
            let score = game.world.player.score;
            let total = score + bonuses.iter().sum::<u32>();
            let [clear, time, level] = bonuses;
            self.message = format!(
                "Round clear!\nScore {score}\nClear bonus {clear}\nTime bonus {time}\nLevel bonus {level}\nTotal {total}"
            );
        }
        self.ask();
        self.draw();
        pictures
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

#[cfg(test)]
mod tests {
    use super::*;

    const SETUP: Setup =
        Setup { round: 0, player: 0, level: 1, lives: 3, random: 0, steps: 0, score: 0, calls: 1 };

    #[test]
    fn says_what_is_wrong_with_a_file() {
        let mut player = Player { file: vec![1; 100], ..Player::default() };
        assert!(!player.load());
        assert!(!player.message.is_empty());
        assert!(!player.start(SETUP));
        assert_eq!(player.step(0), 0);
        player.play();
        assert!(player.samples.is_empty() && player.picture.is_empty());
    }
}
