//! Plays a whole game with only the buttons of a recording, and says where it is no longer the same.

use crate::{
    compare::{DONE, MODE, PLAYER, PLAYING, RAM, ROUND, Scene, word},
    simulate::{read, read_other},
};
use port_sor_core::{
    enemy::Doing,
    game::{Game, Setup},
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

const COUNT: usize = 0xFB08;
const RANDOM: usize = 0xFF40;
const LEVEL: usize = 0xFFC6;
const LIVES: usize = 0xFF20;
const CAMERA: [usize; 2] = [0xE002, 0xE00E];
const TIME: [usize; 2] = [0xFB01, 0xFB59];
/// Where the buttons of this step are.
const PAD: usize = PLAYER + 0x54;
/// The value of [`DONE`] when the players have acted, but not the other objects.
const PLAYERS_DONE: u8 = 2;
/// How many differences are told.
const TOLD: u32 = 12;

fn begin(rom: &Rom, ram: &[u8]) -> Result<Game, Box<dyn Error>> {
    let setup = Setup {
        round: word(ram, ROUND),
        player: ram[PLAYER + 0x50],
        level: ram[LEVEL + 1],
        lives: ram[LIVES],
        random: u32::from(word(ram, RANDOM)) << 16 | u32::from(word(ram, RANDOM + 2)),
        steps: word(ram, COUNT),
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
    if let Ok(player) = read(ram) {
        tell("the player".into(), format!("{:x?}", game.world.player), format!("{player:x?}"));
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

/// The moments with a picture, by the step that the program has counted.
struct Pictures {
    all: BTreeMap<u16, Vec<Scene>>,
    seen: u32,
    different: u32,
}

impl Pictures {
    fn read(path: Option<&str>) -> Result<Self, Box<dyn Error>> {
        let mut all: BTreeMap<u16, Vec<Scene>> = BTreeMap::new();
        if let Some(path) = path {
            let mut file = BufReader::new(File::open(path)?);
            while let Some(scene) = Scene::read(&mut file)? {
                if scene.ram[MODE] == PLAYING {
                    // What a step leaves is seen just after it.
                    let shown = word(&scene.ram, COUNT).wrapping_sub(1);
                    all.entry(shown).or_default().push(scene);
                }
            }
        }
        Ok(Self { all, seen: 0, different: 0 })
    }

    fn compare(&mut self, game: &Game) -> Result<(), Box<dyn Error>> {
        for scene in self.all.get(&game.steps).into_iter().flatten() {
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

/// Follows a recording from the start of each round. It never takes anything else from it. With scenes of the same
/// game, the pictures are compared too.
pub fn follow(rom: Rom, path: &str, scenes: Option<&str>) -> Result<(), Box<dyn Error>> {
    let mut pictures = Pictures::read(scenes)?;
    let mut file = BufReader::new(File::open(path)?);
    let mut ram = vec![0; RAM];
    let mut game: Option<Game> = None;
    let mut pad = Pad::default();
    let mut missing = BTreeMap::new();
    let (mut same, mut told, mut last) = (0, 0, None);
    while file.read_exact(&mut ram).is_ok() {
        if ram[MODE] != PLAYING {
            game = None;
            continue;
        }
        let count = word(&ram, COUNT);
        if ram[DONE] == PLAYERS_DONE {
            pad = Pad { held: ram[PAD], pressed: ram[PAD + 1] };
            continue;
        }
        if last == Some(count) || ram[DONE] != 1 {
            continue;
        }
        last = Some(count);
        let Some(ours) = &mut game else {
            game = Some(begin(&rom, &ram)?);
            continue;
        };
        while ours.steps != count {
            ours.step(pad)?;
        }
        pictures.compare(ours)?;
        let all = differences(ours, &ram, &mut missing);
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
    println!("{} pictures; {} differ", pictures.seen, pictures.different);
    if told == 0 && same > 0 && missing.is_empty() && pictures.different == 0 {
        Ok(())
    } else {
        Err("it is not the same".into())
    }
}
