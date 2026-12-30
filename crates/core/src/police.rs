//! The police car of the first game, which burns all the enemies.
//!
//! The car, its fire and what the picture does are a scene of the program, and depend on how fast it loads its
//! pictures. Here is what they do to the others: whoever calls, the enemies that stand and wait, and the fire that
//! knocks them down.

use crate::{
    enemy::{Doing, Enemy, Who},
    player::whole,
};

/// The object that waits for the fire.
pub const KIND: u8 = 0x29;
/// The enemies are the first objects, and the one that waits for the fire goes after them.
const ENEMIES: usize = 32;
const LAST: usize = 56;
/// Those who are already in the air, but not on the floor.
const FALLING: u8 = 4;
const LYING: u8 = 3;

/// How the scene goes, while there is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Police {
    /// Depth of the fire, which begins near and goes away. It is 0 before the fire.
    pub line: i16,
    /// The fire has ended, and nobody stands.
    pub ends: bool,
    /// The left side of the picture when the step begins. It goes to look at the car, and comes back.
    pub view: i16,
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
pub(crate) fn act(this: &mut Enemy, police: Option<Police>, others: &mut [Option<Enemy>]) -> bool {
    this.done |= 1;
    this.visible = false;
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
            (enemy.doing, enemy.done, enemy.toucher) = (Doing::Down, 0, Some(Who::Player));
        }
    }
    !police.ends
}
