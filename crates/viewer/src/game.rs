//! Plays a whole game with only the buttons of a recording, and says where it is no longer the same.

use crate::{
    compare::{DONE, MODE, PLAYER, PLAYING, RAM, ROUND, Scene, word},
    progress::TWO,
    simulate::{HERE, decimal, read, read_other, score},
};
use port_sor_core::{
    best::{Best, ENTRIES, Entry, Writing},
    enemy::Doing,
    game::{Game, Moment, Setup, Start},
    last::{Left, Question},
    orders::{Orders, noise},
    palette::rgb,
    player::Pad,
    rom::Rom,
    video::{HEIGHT, WIDTH},
    world::OBJECTS,
};
use std::{
    collections::BTreeMap,
    env,
    error::Error,
    fs::{self, File},
    io::{BufReader, Read},
};

/// The value of [`DONE`] when the players have acted, but not the other objects.
const PLAYERS_DONE: u8 = 2;
const COUNT: usize = 0xFB08;
const RANDOM: usize = 0xFF40;
const LEVEL: usize = 0xFFC6;
const LIVES: usize = 0xFF20;
/// Extra lives that the points have given.
const EXTRA: usize = 0xFF26;
/// The low bytes of how many times each player may go on without lives, and of the option that says with how many.
const CONTINUES: [usize; 2] = [0xFF1B, 0xFF1D];
const OPTION: usize = 0xFFCB;
const WAVE: usize = 0xFB1B;
const CAMERA: [usize; 2] = [0xE002, 0xE00E];
const TIME: [usize; 2] = [0xFB01, 0xFB59];
/// Where the buttons of this step are, for each player.
const PADS: [usize; 2] = [PLAYER + 0x54, PLAYER + 0xD4];
/// Sounds that `play.py` has noted, if it was asked to: how many, and the last ones, with the number, who asked and from
/// where.
const ORDERS: usize = 0xFD00;
const NOTES: usize = 0xFD10;
/// Those of the streets of other rounds, which we do not have.
const OF_STREETS: [u8; 2] = [0xC3, 0xCC];
/// The scene that counts the points of a round, and the pictures that are black before it.
const COUNTING: u8 = 0x1A;
const BLACK: u8 = 0x18;
/// The buttons of each player that are down in any scene.
const HELD: [usize; 2] = [0xFC04, 0xFC08];
/// The points that the round gives.
const POINTS: usize = 0xFC3C;
/// How many differences are told.
const TOLD: u32 = 12;

fn begin(rom: &Rom, ram: &[u8]) -> Result<Game, Box<dyn Error>> {
    let setup = Setup {
        round: word(ram, ROUND),
        level: ram[LEVEL + 1],
        random: u32::from(word(ram, RANDOM)) << 16 | u32::from(word(ram, RANDOM + 2)),
        steps: word(ram, COUNT),
        players: [0, 1].map(|seat| {
            (ram[HERE] >> seat & 1 != 0).then(|| Start {
                player: ram[PLAYER + 0x80 * seat + 0x50],
                lives: ram[LIVES + 3 * seat],
                score: score(ram, seat),
                calls: ram[LIVES + 3 * seat + 1],
                extra: ram[EXTRA + seat],
            })
        }),
        gone: [0, 1]
            .map(|seat| (ram[TWO] == 3 && ram[HERE] >> seat & 1 == 0).then(|| score(ram, seat))),
        joins: Some(ram[LIVES + 3]),
        continues: CONTINUES.map(|at| ram[at]),
        lives_again: 2 * ram[OPTION] + 1,
        best: Some(read_best(ram)),
    };
    println!("{setup:x?}");
    Ok(Game::new(rom.clone(), setup)?)
}

/// The fields that are not the same in two values as they are printed.
fn fields(ours: &str, theirs: &str) -> String {
    let split = |text: &str| -> Vec<String> {
        let mut all = vec![String::new()];
        let mut inside = 0;
        for (i, letter) in text.char_indices() {
            match letter {
                '[' | '(' => inside += 1,
                ']' | ')' => inside -= 1,
                _ => {}
            }
            // `Some(` holds everything.
            let depth = inside - i32::from(text.starts_with("Some("));
            if depth <= 0 && text[i..].starts_with(", ") {
                all.push(String::new());
            } else if let Some(last) = all.last_mut() {
                last.push(letter);
            }
        }
        all
    };
    let (ours, theirs) = (split(ours), split(theirs));
    if ours.len() != theirs.len() {
        return [("ours", ours), ("theirs", theirs)]
            .map(|(whose, all)| format!("{whose} {}", all[..all.len().min(12)].join(",")))
            .join(" | ");
    }
    let wrong = ours.iter().zip(&theirs).filter(|(ours, theirs)| ours != theirs);
    wrong.map(|(ours, theirs)| format!("{ours} |{theirs}")).collect::<Vec<_>>().join("; ")
}

fn read_best(ram: &[u8]) -> Best {
    const BEST: usize = 0xFF4A;
    const SIZE: usize = 12;
    let mut best = Best([Entry::default(); ENTRIES]);
    for (entry, bytes) in best.0.iter_mut().zip(ram[BEST..].as_chunks::<SIZE>().0) {
        *entry = Entry::read(bytes);
    }
    best
}

/// What a player without lives left waits for.
fn read_left(ram: &[u8], seat: usize) -> Left {
    const WITHOUT_LIVES: u8 = 0xF;
    let object = &ram[PLAYER + 0x80 * seat..][..0x80];
    if object[0] != WITHOUT_LIVES {
        return Left::Nothing;
    }
    let state = object[0x30];
    if object[0x4B] & 0x80 != 0 {
        if state == 0 {
            return Left::Signs;
        }
        let name = [0xFF0D, 0xFF15][seat];
        return Left::Writes(Writing {
            at: object[0x61] / 2,
            letter: object[0x63],
            letters: [0x6B, 0x6D, 0x6F].map(|at| object[at]),
            name: [0, 1, 2].map(|i| ram[name + i]),
            blink: (object[0x67], object[0x69] & 1 != 0),
        });
    }
    let question = Question {
        alone: state < 6,
        no: object[0x63] != 0,
        mark: (object[0x60], object[0x62] != 0),
    };
    match state {
        0 => Left::Begins,
        4 | 8 | 13 => Left::Asked(question),
        5 | 9 | 14 => Left::Answered(question),
        10 | 15 => Left::Waits,
        2 | 6 => Left::Done,
        _ => Left::Ends(object[0x60]),
    }
}

/// What is not the same, in a few lines.
fn differences(game: &Game, ram: &[u8], missing: &mut BTreeMap<u8, u32>) -> Vec<String> {
    let mut all = Vec::new();
    let mut tell = |what: String, ours: String, theirs: String| {
        if ours != theirs {
            all.push(format!("{what}: {}", fields(&ours, &theirs)));
        }
    };
    let camera = CAMERA.map(|at| word(ram, at) as i16);
    tell("the picture".into(), format!("{:?}", game.camera.pixels()), format!("{camera:?}"));
    let time = (ram[TIME[0]], ram[TIME[1]]);
    tell("the time".into(), format!("{:x?}", game.time), format!("{time:x?}"));
    if game.best != read_best(ram) {
        let (ours, theirs) = (game.best.0, read_best(ram).0);
        tell("the best ones".into(), format!("{ours:x?}"), format!("{theirs:x?}"));
    }
    if game.round() == 2 {
        tell("the waves".into(), game.world.stage.wave.to_string(), ram[WAVE].to_string());
    }
    for seat in 0..2 {
        let ours = game.world.fighter(seat);
        if let Ok(player) = read(ram, seat) {
            tell(format!("player {seat}"), format!("{ours:x?}"), format!("{player:x?}"));
        } else if ram[PLAYER + 0x80 * seat] != 1 {
            tell(format!("player {seat} is here"), ours.here.to_string(), false.to_string());
            let theirs = read_left(ram, seat);
            tell(format!("player {seat}"), format!("{:?}", game.left[seat]), format!("{theirs:?}"));
            let continues = ram[CONTINUES[seat]].to_string();
            tell(format!("continues {seat}"), game.continues[seat].to_string(), continues);
        }
    }
    for index in 0..OBJECTS {
        let theirs = read_other(ram, index);
        let ours = game.world.others[index];
        // Those that we do not have yet.
        if let Some(theirs) = theirs.filter(|theirs| theirs.doing == Doing::Foreign) {
            *missing.entry(theirs.kind).or_default() += 1;
            continue;
        }
        tell(format!("object {index}"), format!("{ours:x?}"), format!("{theirs:x?}"));
    }
    all
}

/// The sounds that the original has asked for since it had asked for `before`, without those of what we do not have.
fn orders(ram: &[u8], before: u16) -> Orders {
    const KEPT: u16 = 16;
    const FIRST: usize = 0xB900;
    let mut all = Orders::default();
    let count = word(ram, ORDERS);
    for number in before..count {
        let note = &ram[NOTES + usize::from(number % KEPT) * 8..][..8];
        let index = usize::from(word(note, 2)).checked_sub(FIRST).map(|at| at / 0x80);
        let who = index.filter(|index| *index < OBJECTS).and_then(|index| read_other(ram, index));
        if who.is_none_or(|who| who.doing != Doing::Foreign) && !OF_STREETS.contains(&note[0]) {
            all.ask(note[0]);
        }
    }
    all
}

/// Ours, without those that the original does not note: it writes the music and the end of the time by itself.
fn noted(ours: &Orders) -> Orders {
    let mut all = Orders::default();
    let written = |number: &u8| {
        (0x81..0xA0).contains(number) && ![noise::COUNT_MUSIC, noise::GAME_OVER].contains(number)
            || [noise::TIME_OVER, noise::HUSH].contains(number)
    };
    ours.iter().filter(|number| !written(number)).for_each(|number| all.ask(number));
    all
}

/// The moments with a picture, by how many times a round has begun, and the step that the program has counted.
struct Pictures {
    all: BTreeMap<(usize, u16), Vec<Scene>>,
    seen: u32,
    different: u32,
}

impl Pictures {
    fn read(path: Option<&str>) -> Result<Self, Box<dyn Error>> {
        let mut all: BTreeMap<_, Vec<Scene>> = BTreeMap::new();
        let (mut played, mut last) = (0, 0);
        if let Some(path) = path {
            let mut file = BufReader::new(File::open(path)?);
            while let Some(scene) = Scene::read(&mut file)? {
                if [PLAYING, COUNTING].contains(&scene.ram[MODE]) {
                    // What a step leaves is seen just after it.
                    let shown = word(&scene.ram, COUNT).wrapping_sub(1);
                    played += usize::from(shown < last);
                    last = shown;
                    all.entry((played, shown)).or_default().push(scene);
                }
            }
        }
        Ok(Self { all, seen: 0, different: 0 })
    }

    fn compare(&mut self, played: usize, game: &Game) -> Result<(), Box<dyn Error>> {
        for scene in self.all.get(&(played, game.steps)).into_iter().flatten() {
            let picture = game.draw().map_err(|error| error.0)?;
            let ours: Vec<u8> = picture.into_iter().flat_map(rgb).collect();
            let theirs = scene.picture.chunks(3);
            let wrong: Vec<usize> = ours
                .chunks(3)
                .zip(theirs)
                .enumerate()
                .filter_map(|(at, (a, b))| (a != b).then_some(at))
                .collect();
            self.seen += 1;
            if let (Some(first), Some(last)) = (wrong.first(), wrong.last()) {
                self.different += 1;
                println!(
                    "step {}, frame {}: {} pixels differ, in lines {} to {}",
                    game.steps,
                    scene.number,
                    wrong.len(),
                    first / WIDTH,
                    last / WIDTH
                );
                if let Ok(place) = env::var("PICTURES") {
                    fs::write(
                        format!("{place}/{}-ours.vram", game.steps),
                        &game.screen().video.memory,
                    )?;
                    fs::write(format!("{place}/{}-theirs.vram", game.steps), &scene.video.memory)?;
                    let both = [&ours, &scene.picture];
                    for (name, pixels) in ["ours", "theirs"].into_iter().zip(both) {
                        let mut file = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
                        file.extend_from_slice(pixels);
                        fs::write(format!("{place}/{}-{name}.ppm", game.steps), file)?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// Goes on in the scene that counts the points, where each step is a picture, and tells what is not the same.
fn follow_count(
    ours: &mut Game,
    ram: &[u8],
    asked: u16,
    told: &mut u32,
) -> Result<(), Box<dyn Error>> {
    let count = word(ram, COUNT);
    let mut heard = Orders::default();
    for _ in 0..200 {
        if ours.steps == count && !matches!(ours.moment, Moment::Counting(all) if all.is_black()) {
            break;
        }
        ours.step(HELD.map(|at| Pad { held: ram[at], pressed: 0 }))?;
        noted(&ours.orders).iter().for_each(|number| heard.ask(number));
    }
    let left = match ours.moment {
        Moment::Counting(count) => count.left,
        _ => [0; 3],
    };
    let mine = ([0, 1].map(|seat| ours.world.fighter(seat).score), ours.time.0, left);
    let theirs = (
        [0, 1].map(|seat| score(ram, seat)),
        ram[TIME[0]],
        std::array::from_fn(|i| decimal(&ram[POINTS + 4 * i..POINTS + 4 * i + 4])),
    );
    if (count, mine) != (ours.steps, theirs) {
        *told += 1;
        if *told <= TOLD {
            println!("count, step {count}: {:?} {mine:x?} | {theirs:x?}", ours.moment);
        }
    }
    if word(ram, ORDERS) != 0 && heard != orders(ram, asked) {
        *told += 1;
        if *told <= TOLD {
            println!("count, step {count}, the sounds: {heard:x?} | {:x?}", orders(ram, asked));
        }
    }
    Ok(())
}

/// Follows a recording from the start of each round. It never takes anything else from it. With scenes of the same
/// game, the pictures are compared too.
pub fn follow(rom: Rom, path: &str, scenes: Option<&str>) -> Result<(), Box<dyn Error>> {
    let mut pictures = Pictures::read(scenes)?;
    let mut file = BufReader::new(File::open(path)?);
    let mut ram = vec![0; RAM];
    let mut game: Option<Game> = None;
    // The buttons of the last steps. Sometimes the recording does not see the end of a step.
    let mut pads: BTreeMap<u16, [Pad; 2]> = BTreeMap::new();
    // The step in which the players have acted.
    let mut acted = None;
    let mut played = 0;
    let mut missing = BTreeMap::new();
    let (mut same, mut told, mut last) = (0, 0, None);
    let mut counted = 0;
    let (mut asked, mut sounds) = (0, 0);
    while file.read_exact(&mut ram).is_ok() {
        let count = word(&ram, COUNT);
        if ram[MODE] == COUNTING
            && let Some(ours) = &mut game
        {
            if last != Some(count) {
                last = Some(count);
                let told_before = told;
                follow_count(ours, &ram, asked, &mut told)?;
                asked = word(&ram, ORDERS);
                counted += u32::from(told == told_before);
                pictures.compare(played - 1, ours)?;
            }
            continue;
        }
        if ram[MODE] == BLACK {
            continue;
        }
        if ram[MODE] != PLAYING {
            game = None;
            continue;
        }
        if ram[DONE] != 1 {
            // Sometimes the recording has a step before the players act, and not after that.
            if acted != Some(count) {
                let now = [0, 1].map(|seat| {
                    // Who has no lives left does not keep them.
                    let playing = ram[PLAYER + 0x80 * seat] == 1;
                    let at = if playing { PADS[seat] } else { HELD[seat] };
                    Pad { held: ram[at], pressed: ram[at + 1] }
                });
                pads.insert(count, now);
            }
            if ram[DONE] == PLAYERS_DONE {
                acted = Some(count);
            }
            continue;
        }
        if last == Some(count) {
            continue;
        }
        last = Some(count);
        let Some(ours) = &mut game else {
            game = Some(begin(&rom, &ram)?);
            pads.clear();
            played += 1;
            asked = word(&ram, ORDERS);
            continue;
        };
        let mut heard = Orders::default();
        while ours.steps != count && ours.moment != Moment::Over {
            let next = ours.steps.wrapping_add(1);
            let now = pads.range(..=next).next_back().map(|(_, pads)| *pads);
            ours.step(now.unwrap_or_default())?;
            noted(&ours.orders).iter().for_each(|number| heard.ask(number));
        }
        if ours.moment == Moment::Over {
            println!("the game is over at step {count}");
            break;
        }
        pads = pads.split_off(&count);
        pictures.compare(played - 1, ours)?;
        let mut all = differences(ours, &ram, &mut missing);
        // Without notes there is nothing to compare.
        if word(&ram, ORDERS) != 0 {
            let theirs = orders(&ram, asked);
            asked = word(&ram, ORDERS);
            sounds += theirs.iter().count();
            if heard != theirs {
                all.push(format!("the sounds: {heard:x?} | {theirs:x?}"));
            }
        }
        if all.is_empty() {
            same += 1;
            continue;
        }
        for one in &all {
            told += 1;
            if told <= TOLD {
                println!("step {count}, {one}");
            }
        }
        if told > TOLD {
            break;
        }
    }
    if !missing.is_empty() {
        println!("steps with objects that we do not have, by kind: {missing:x?}");
    }
    println!("{same} steps the same with only the buttons");
    println!("{counted} pictures of the count of points the same");
    println!("{sounds} sounds");
    println!("{} pictures; {} differ", pictures.seen, pictures.different);
    if told == 0 && same > 0 && missing.is_empty() && pictures.different == 0 {
        Ok(())
    } else {
        Err("it is not the same".into())
    }
}
