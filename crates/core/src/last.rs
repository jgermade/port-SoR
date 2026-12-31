//! What the program does with a player who has no lives left: it asks them whether they go on, in their part of the bar.
//!
//! In the original the player's object becomes another one, of kind `$0F`, whose code is at `$005218`.

use crate::{
    best::Writing,
    player::{Pad, button},
};

/// Steps that the end of the game takes since nobody goes on.
const END: u8 = 250;
/// Steps that the mark next to what is chosen is seen, and not seen.
const MARK_STEPS: u8 = 8;

/// What each player without lives waits for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Left {
    /// They play, or have nothing to do with the game any more.
    #[default]
    Nothing,
    /// They have lost the last life with enough points for the table of the best ones.
    Signs,
    /// They write their name.
    Writes(Writing),
    /// They have just lost the last life, or have just said that they do not go on and nobody else plays.
    Begins,
    /// They are asked.
    Asked(Question),
    /// They have answered.
    Answered(Question),
    /// They do not go on, but the other one still may.
    Waits,
    /// Nobody goes on, and the game ends in so many steps. 0 stands for 256.
    Ends(u8),
    /// The game is over.
    Done,
}

/// A player who is asked whether they go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Question {
    /// The other one was not playing, nor asked, when this began.
    pub alone: bool,
    /// What is chosen is not to go on.
    pub no: bool,
    /// Steps until the mark changes, and whether it is hidden.
    pub mark: (u8, bool),
}

/// What comes from a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    /// Nothing has changed.
    Nothing,
    /// The choice is another one.
    Changes,
    /// The game is ending.
    Ends,
}

impl Question {
    /// The start of the question.
    pub fn new(alone: bool) -> Self {
        Self { alone, no: false, mark: (MARK_STEPS, false) }
    }
}

impl Left {
    /// The end of the game, from its start.
    pub fn end() -> Self {
        Self::Ends(END)
    }

    /// Whether the player plays again after this step, or has written their name.
    pub fn counts_again(&self, pad: Pad) -> bool {
        match *self {
            Self::Writes(mut writing) => writing.step(pad, |_, _| {}),
            Self::Answered(question) => !question.no,
            _ => false,
        }
    }

    /// A step of those that only wait. `all_gone` says that nobody goes on.
    pub fn step(&mut self, pad: Pad, all_gone: bool) -> Said {
        const ANSWERS: u8 = button::A | button::B | button::C | button::START;
        match *self {
            Self::Asked(mut question) => {
                let changes = pad.pressed & (button::UP | button::DOWN) != 0;
                question.no ^= changes;
                question.mark.0 -= 1;
                if question.mark.0 == 0 {
                    question.mark = (MARK_STEPS, !question.mark.1);
                }
                let answers = pad.pressed & ANSWERS != 0;
                *self = if answers { Self::Answered(question) } else { Self::Asked(question) };
                if changes { Said::Changes } else { Said::Nothing }
            }
            Self::Waits if all_gone => {
                *self = Self::end();
                Said::Nothing
            }
            Self::Ends(left) => {
                *self = if left == 1 { Self::Done } else { Self::Ends(left.wrapping_sub(1)) };
                Said::Ends
            }
            _ => Said::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(pressed: u8) -> Pad {
        Pad { held: pressed, pressed }
    }

    #[test]
    fn a_player_chooses_and_answers() {
        let mut left = Left::Asked(Question::new(true));
        assert_eq!(left.step(press(button::DOWN), false), Said::Changes);
        assert_eq!(left, Left::Asked(Question { alone: true, no: true, mark: (7, false) }));
        assert_eq!(
            left.step(Pad { held: button::UP | button::A, pressed: 0 }, false),
            Said::Nothing
        );
        for _ in 0..6 {
            left.step(Pad::default(), false);
        }
        assert_eq!(left, Left::Asked(Question { alone: true, no: true, mark: (8, true) }));
        // The choice changes in the same step as the answer.
        assert_eq!(left.step(press(button::UP | button::START), false), Said::Changes);
        assert_eq!(left, Left::Answered(Question { alone: true, no: false, mark: (7, true) }));
    }

    #[test]
    fn it_is_known_before_the_step_who_plays_again() {
        let yes = Question::new(true);
        let none = Pad::default();
        assert!(Left::Answered(yes).counts_again(none));
        assert!(!Left::Answered(Question { no: true, ..yes }).counts_again(none));
        assert!(!Left::Asked(yes).counts_again(press(button::START)));
        let writes = Left::Writes(Writing::default());
        assert!(writes.counts_again(press(button::START)));
        assert!(!writes.counts_again(press(button::A)));
    }

    #[test]
    fn the_game_ends_when_nobody_goes_on() {
        let mut left = Left::Waits;
        left.step(press(button::A), false);
        assert_eq!(left, Left::Waits);
        left.step(Pad::default(), true);
        assert_eq!(left, Left::Ends(END));
        assert_eq!(left.step(Pad::default(), true), Said::Ends);
        for _ in 1..END {
            assert_ne!(left, Left::Done);
            assert_eq!(left.step(Pad::default(), true), Said::Ends);
        }
        assert_eq!(left, Left::Done);
        assert_eq!(left.step(Pad::default(), true), Said::Nothing);
        let mut left = Left::Ends(0);
        assert_eq!(left.step(Pad::default(), true), Said::Ends);
        assert_eq!(left, Left::Ends(255));
    }
}
