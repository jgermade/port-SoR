//! Plays what a recording of the original has, and compares every step. See `tools/compare_play.sh`.

use crate::compare::{DONE, MODE, PLAYER, PLAYING, RAM, ROUND, word};
use port_sor_core::{
    ground::Ground,
    player::{Around, Contact, Fighter, Obstacle, Pad, Placed, Rules, State},
    rom::Rom,
};
use std::{
    collections::BTreeMap,
    error::Error,
    fs::File,
    io::{BufReader, Read},
};

/// The value of [`DONE`] when the players have acted, but not the other objects.
const PLAYERS_DONE: u8 = 2;
const COUNT: usize = 0xFB08;
const CAMERA_X: usize = 0xE002;
const GROUND: usize = 0xA000;
const GROUND_WIDTH: usize = 0xE02E;
/// The objects after the two players, of 128 bytes.
const OTHERS: usize = 0xB900;
const OBJECTS: usize = 0x42;
/// Not zero while something that is not ours moves the players: the police, or a scene.
const SCENES: [usize; 3] = [0xFA1A, 0xFA73, 0xFA56];

fn long(data: &[u8], at: usize) -> i32 {
    i32::from(word(data, at)) << 16 | i32::from(word(data, at + 2))
}

/// The player in a step of the original, or why it is not something that we do.
fn read(ram: &[u8]) -> Result<Fighter, &'static str> {
    let object = &ram[PLAYER..PLAYER + 0x80];
    let has = |at: usize, bit: u8| object[at] >> bit & 1 != 0;
    if object[0] != 1 || has(0x59, 4) || SCENES.iter().any(|at| ram[*at] != 0) {
        return Err("a scene, or the police");
    }
    let (state, left) = match (State::from_code(object[0x30]), object[0x30]) {
        (Some(state), _) => state,
        (None, 0..=1) => return Err("the start"),
        (None, 0x28..=0x4F) => return Err("something in the hands"),
        (None, 0x60..=0x74) => return Err("a grab"),
        _ => return Err("a hit received"),
    };
    if object[0x60] != 0 {
        return Err("something in the hands");
    }
    let place = |at: usize| -> Option<Placed> {
        let place = std::array::from_fn(|i| word(object, at + 2 * i) as i16);
        (place != [0; 6]).then_some(place)
    };
    Ok(Fighter {
        state,
        left,
        place: [0x10, 0x14, 0x18].map(|at| long(object, at)),
        speed: [0x1C, 0x20, 0x24].map(|at| long(object, at)),
        frame: object[0x0A],
        list: object[0x0C],
        left_steps: object[0x0D],
        kept: (object[0x5A], object[0x5B]),
        keep: has(0x58, 1),
        walked: has(0x58, 0),
        keep_speed: has(0x58, 2),
        again: has(0x58, 5),
        series: State::from_code(object[0x5D]).map_or(State::Hit4, |(state, _)| state),
        series_steps: object[0x5C],
        landed: has(0x59, 0),
        stopped: has(0x59, 7).then_some(object[0x4F]),
        safe: has(0x4B, 1).then_some(object[0x49]),
        attack: place(0x64),
        body: place(0x70),
    })
}

/// What the player will find in the next step.
fn obstacles(ram: &[u8]) -> Vec<Obstacle> {
    let objects = ram[OTHERS..].chunks_exact(0x80).take(OBJECTS);
    objects
        .filter(|object| object[0x3A] & 1 != 0)
        .map(|object| Obstacle {
            kind: object[0],
            x: word(object, 0x10) as i16,
            depth: word(object, 0x14) as i16,
            moving: long(object, 0x1C) != 0,
        })
        .collect()
}

/// The buttons are those that the original used in each step. All the rest is ours for as long as the player does
/// things that we have; then we wait, and take the player again from the original.
pub fn player(rom: &Rom, path: &str) -> Result<(), Box<dyn Error>> {
    let mut file = BufReader::new(File::open(path)?);
    let (mut ram, mut before) = (vec![0; RAM], vec![0; RAM]);
    let mut known: Option<(Rules, Ground)> = None;
    let mut ours: Option<Fighter> = None;
    let (mut last, mut after): (_, Option<Fighter>) = (None, None);
    let (mut steps, mut wrong, mut run, mut longest) = (0, 0, 0, 0);
    let (mut states, mut waits, mut starts) = (BTreeMap::new(), BTreeMap::new(), 0);
    while file.read_exact(&mut ram).is_ok() {
        if ram[MODE] != PLAYING {
            ours = None;
            continue;
        }
        // Each step waits twice for the picture: when the players have acted, and when the other objects have.
        if ram[DONE] == 1 {
            std::mem::swap(&mut ram, &mut before);
            continue;
        }
        let count = word(&ram, COUNT);
        if ram[DONE] != PLAYERS_DONE || last == Some(count) {
            continue;
        }
        last = Some(count);
        // What the players had done in the step before, by the time that the others acted.
        let left = std::mem::replace(&mut after, read(&ram).ok()).filter(|_| ours.is_some());
        let follows = count == word(&before, COUNT).wrapping_add(1);
        let object = &ram[PLAYER..PLAYER + 0x80];
        let (number, round) = (object[0x50], word(&ram, ROUND));
        if known.as_ref().is_none_or(|(_, ground)| ground.round != round) {
            known = Some((Rules::read(rom, number)?, Ground::read(rom, round)?));
        }
        let Some((rules, ground)) = &known else { continue };
        let theirs = read(&ram);
        let contact = match before[PLAYER + 0x7C] {
            _ if left.is_some_and(|left| left.has_fallen()) => Err("a fall out of the street"),
            _ if left.is_some() && left != read(&before).ok() => Err("moved by another object"),
            0 => Ok(Contact::None),
            2 => Ok(Contact::Landed),
            3 => Err("a grab"),
            _ => Err("a hit received"),
        };
        match (theirs, contact, ours.filter(|_| follows)) {
            (Ok(theirs), Ok(contact), Some(mut fighter)) => {
                let (map, width) = ground.map();
                if ram[GROUND..GROUND + map.len()] != *map
                    || word(&ram, GROUND_WIDTH) as usize != width
                {
                    return Err("the floor is another one".into());
                }
                let obstacles = obstacles(&before);
                let camera = word(&ram, CAMERA_X) as i16;
                let around = Around { ground, obstacles: &obstacles, camera, contact };
                let pad = Pad { held: object[0x54], pressed: object[0x55] };
                fighter.step(rules, pad, &around);
                steps += 1;
                run += 1;
                longest = longest.max(run);
                *states.entry(format!("{:?}", theirs.state)).or_insert(0) += 1;
                // The place of the animation is another way to say the state and the side.
                let place = rules.place(fighter.state, fighter.left).map(u16::from);
                if fighter == theirs && place == Some(word(object, 8)) {
                    ours = Some(fighter);
                } else {
                    wrong += 1;
                    if wrong <= 5 {
                        println!(
                            "step {count}: {pad:x?} {contact:?}\n  ours   {fighter:x?}\n  theirs {theirs:x?}"
                        );
                    }
                    ours = Some(theirs);
                }
            }
            (theirs, contact, _) => {
                let why = contact.err().or(theirs.err());
                *waits.entry(why.unwrap_or("nothing: we begin")).or_insert(0) += 1;
                starts += u32::from(theirs.is_ok() && ours.is_none());
                run = 0;
                ours = theirs.ok();
            }
        }
    }
    println!(
        "{steps} steps played, up to {longest} in a row, begun {starts} times; {wrong} differ"
    );
    println!("  what the player did: {states:?}");
    println!("  steps left out because of: {waits:?}");
    if steps > 0 && wrong == 0 { Ok(()) } else { Err("the player does not do the same".into()) }
}
