//! Compares what we draw with the original in an emulator. See `tools/compare_graphics.sh`.

use crate::html::Picture;
use port_sor_core::{
    boxes::{Owner, Range},
    cast::{self, PLAYERS, Player},
    palette::rgb,
    rom::Rom,
    round::{Plane, Round},
    sprite::{Animation, Frame},
    video::{HEIGHT, Video, WIDTH},
};
use std::{
    collections::BTreeSet,
    error::Error,
    fs::File,
    io::{BufReader, Read},
};

pub const RAM: usize = 0x1_0000;
/// Player 1.
pub const PLAYER: usize = 0xB800;
/// The list of sprites that the program prepares.
const LIST: usize = 0xDA00;
/// 1 when a step has ended.
pub const DONE: usize = 0xFA00;
pub const MODE: usize = 0xFF01;
pub const PLAYING: u8 = 0x16;
/// From this state on, an enemy has the player, or has hit them.
const HELD: u8 = 0x50;
/// The waves of the third round are drawn by another part of the program, from this row of cells of plane B on.
const WAVES: (u16, usize, i32) = (2, 1, 23 * 8);
/// The colors that the picture comes to when it stops being dark.
const GOAL: usize = 0xF480;
/// No round changes more colors than these as time passes.
const ANIMATED: usize = 9;
pub const ROUND: usize = 0xFF02;
const COUNT: usize = 0xFB08;
/// The most that a player walks in a step, in pixels.
const STEP: i16 = 4;
const CAMERA_X: usize = 0xE002;
const CAMERA_Y: usize = 0xE00E;

pub fn word(data: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([data[at], data[at + 1]])
}

/// What the program had to do with player 1 in a step.
struct Drawn {
    who: &'static Player,
    /// The frame that it drew.
    frame: Frame,
    /// The sprites that the frame has to give.
    sprites: Vec<[u16; 4]>,
    /// The steps that the frame lasts.
    duration: u8,
    /// Which list has that duration.
    list: u8,
}

fn player(rom: &Rom, ram: &[u8]) -> Result<Option<Drawn>, Box<dyn Error>> {
    let object = &ram[PLAYER..PLAYER + 0x80];
    let table = u32::from(word(object, 4)) << 16 | u32::from(word(object, 6));
    let Some(who) = PLAYERS.iter().find(|player| player.animations == table && object[0] != 0)
    else {
        return Ok(None);
    };
    let flags = object[1];
    let mut animation = Animation::read(rom, table, word(object, 8), true)?;
    let count = animation.frames.len();
    let mut number = usize::from(object[0x0A]);
    // With this flag the program counts the steps of the frame after drawing it, and may have gone to the next one.
    if flags & 4 != 0 && object[0x0D] == object[0x0C] {
        number = (number + count - 1) % count;
    }
    if number >= count {
        return Err(format!("frame {number} of an animation of {count}").into());
    }
    let mut x = word(object, 0x10) as i16;
    let mut y = (word(object, 0x14) as i16 >> 1) + word(object, 0x18) as i16;
    if flags & 2 == 0 {
        x -= word(ram, CAMERA_X) as i16;
        y -= word(ram, CAMERA_Y) as i16;
    }
    let duration = cast::durations(rom, &animation)?[number];
    let frame = animation.frames.swap_remove(number);
    let sprites = frame.sprites(x + 128, y + 128, word(object, 0x0E), flags & 0x10 != 0);
    Ok(Some(Drawn { who, frame, sprites, duration, list: animation.duration }))
}

/// Whether the sprites are one after another in a list of the video chip, without looking at the links.
fn has(list: &[u8], sprites: &[[u16; 4]]) -> bool {
    let entries: Vec<_> = list
        .chunks_exact(8)
        .map(|entry| [word(entry, 0), word(entry, 2) & 0xFF00, word(entry, 4), word(entry, 6)])
        .collect();
    sprites.is_empty() || entries.windows(sprites.len()).any(|window| window == sprites)
}

/// Checks the sprites of player 1 at the end of every step.
pub fn sprites(rom: &Rom, path: &str) -> Result<(), Box<dyn Error>> {
    let mut file = BufReader::new(File::open(path)?);
    let mut ram = vec![0; RAM];
    let (mut steps, mut wrong, mut pieces, mut frames) = (0, 0, 0, BTreeSet::new());
    let mut name = "nobody";
    let (mut before, mut last, mut old, mut boxes, mut other) = (None, None, None, 0, 0);
    let (mut lists, mut pushed, mut held) = (0, 0, 0);
    while file.read_exact(&mut ram).is_ok() {
        let count = word(&ram, COUNT);
        if ram[DONE] != 1 || ram[MODE] != PLAYING || before == Some(count) {
            continue;
        }
        before = Some(count);
        let mut print = |what| {
            other += 1;
            if other <= 10 {
                println!("step {count}: {what}");
            }
        };
        let Some(Drawn { who, frame, sprites, duration, list }) = player(rom, &ram)? else {
            continue;
        };
        name = who.name;
        let object = &ram[PLAYER..PLAYER + 0x80];
        // When an action begins in the same step in which it is drawn, the count has not been set yet.
        let key = (word(object, 8), object[0x0A]);
        if object[0x0C] != list {
            lists += 1;
        } else if last == Some(key) && object[0x0D] > duration {
            if object[0x30] >= HELD {
                held += 1;
            } else {
                print("lasts another time");
            }
        }
        last = Some(key);
        let numbers = [frame.attack, frame.body];
        if [object[2], object[3]] != numbers.map(|number| number.0) {
            print("has other boxes");
        }
        // The program places the boxes before drawing, so with the numbers of the step before if the frame changed.
        for (i, at) in [0x64, 0x70].into_iter().enumerate() {
            let placed: [i16; 6] = std::array::from_fn(|n| word(object, at + 2 * n) as i16);
            if placed == [0; 6] {
                continue;
            }
            boxes += 1;
            let mut far = None;
            for number in [Some(numbers[i]), old.map(|old: [_; 2]| old[i])].into_iter().flatten() {
                let Some(volume) = number.read(rom, Owner::Player)? else { continue };
                let from = |at, range: Range| {
                    let start = word(object, at) as i16 + range.start;
                    [start, start + range.length]
                };
                let ours =
                    [from(0x10, volume.x), from(0x14, volume.depth), from(0x18, volume.height)];
                let ours = ours.as_flattened();
                let moved: [i16; 6] = std::array::from_fn(|n| placed[n] - ours[n]);
                // Both sides of each range have to be equally far.
                if moved.chunks(2).all(|sides| sides[0] == sides[1]) && moved[4] == 0 {
                    let distance = moved[0].abs().max(moved[2].abs());
                    far = Some(far.map_or(distance, |far: i16| far.min(distance)));
                }
            }
            match far {
                Some(0) => {}
                // It then keeps the player inside the picture, and the box stays where it was.
                Some(1..=STEP) => pushed += 1,
                // The enemy moves the player, or chooses the frame.
                _ if object[0x30] >= HELD => held += 1,
                _ => print("has a box in another place"),
            }
        }
        old = Some(numbers);
        steps += 1;
        pieces += sprites.len();
        frames.insert(frame.address);
        if !has(&ram[LIST..LIST + 0x280], &sprites) {
            wrong += 1;
            if wrong <= 5 {
                println!(
                    "step {count}: frame {:06x} is not in the list: {sprites:04x?}",
                    frame.address
                );
            }
        }
    }
    println!(
        "{steps} steps, {pieces} sprites and {} frames of {name}; {wrong} steps differ",
        frames.len()
    );
    println!(
        "{lists} steps with another list of durations, {pushed} boxes of before a push, {held} things that an enemy sets"
    );
    println!("{boxes} boxes; {other} times the boxes or the durations differ");
    if wrong + other == 0 && steps > 0 && boxes > 0 {
        Ok(())
    } else {
        Err("the sprites are not the same".into())
    }
}

/// A moment written by `tools/refemu/play.py`.
pub struct Scene {
    pub number: u32,
    pub ram: Vec<u8>,
    pub video: Video,
    pub picture: Vec<u8>,
}

impl Scene {
    /// Reads the next one.
    pub fn read(file: &mut impl Read) -> Result<Option<Self>, Box<dyn Error>> {
        let mut take = |size: usize| -> std::io::Result<Vec<u8>> {
            let mut data = vec![0; size];
            file.read_exact(&mut data)?;
            Ok(data)
        };
        let Ok(head) = take(8) else { return Ok(None) };
        if !head.starts_with(b"SCNE") {
            return Err("this is not a file of scenes".into());
        }
        let number = u32::from(word(&head, 4)) << 16 | u32::from(word(&head, 6));
        let (ram, memory) = (take(RAM)?, take(RAM)?);
        let (colors, columns, registers) = (take(128)?, take(128)?, take(24)?);
        let video = Video {
            memory,
            colors: std::array::from_fn(|i| word(&colors, 2 * i)),
            columns: std::array::from_fn(|i| word(&columns, 2 * i)),
            registers: registers.try_into().expect("24 bytes were asked for"),
        };
        let size = take(4)?;
        let picture = take(3 * usize::from(word(&size, 0)) * usize::from(word(&size, 2)))?;
        Ok(Some(Self { number, ram, video, picture }))
    }
}

/// Checks, in some moments, the whole picture that we draw from the memory of the video chip, and that what the chip
/// has of the player is what we read from the ROM.
pub fn pictures(rom: &Rom, path: &str) -> Result<(), Box<dyn Error>> {
    let mut file = BufReader::new(File::open(path)?);
    let colors = cast::common_colors(rom)?;
    let (mut scenes, mut different, mut times, mut cells, mut wrong) = (0, 0, 0, 0, 0);
    let mut before: Option<Scene> = None;
    while let Some(scene) = Scene::read(&mut file)? {
        let ours = scene.video.draw().map_err(|error| error.0)?;
        let ours: Vec<u8> = ours.into_iter().flat_map(rgb).collect();
        if ours.len() != scene.picture.len() {
            return Err("the picture has another size".into());
        }
        scenes += 1;
        let pixels = ours.chunks(3).zip(scene.picture.chunks(3)).filter(|(a, b)| a != b).count();
        if pixels > 0 {
            different += 1;
            if different <= 5 {
                println!("frame {}: {pixels} pixels differ", scene.number);
            }
        }
        // What a step leaves goes to the chip just after it.
        if let Some(step) =
            before.filter(|step| step.number + 1 == scene.number && step.ram[DONE] == 1)
            && step.ram[MODE] == PLAYING
            && let Some(Drawn { frame, sprites, .. }) = player(rom, &step.ram)?
        {
            times += 1;
            let table = usize::from(scene.video.registers[5] & 0x7E) << 9;
            let mut right = has(&scene.video.memory[table..table + 0x280], &sprites);
            right &= scene.video.colors[1..16] == colors[1..16];
            for piece in &frame.pieces {
                let (across, down) = piece.cells();
                for number in 0..(across * down) as u16 {
                    let number = (piece.attributes & 0x7FF) + number;
                    cells += 1;
                    right &= cast::cell(rom, &frame, number)? == Some(scene.video.cell_at(number));
                }
            }
            if !right {
                wrong += 1;
                if wrong <= 5 {
                    println!("frame {}: the player is not the same in the chip", scene.number);
                }
            }
        }
        before = Some(scene);
    }
    println!("{scenes} pictures; {different} differ");
    println!("{times} times the player, with {cells} cells in the chip; {wrong} differ");
    if scenes > 0 && different == 0 && times > 0 && wrong == 0 {
        Ok(())
    } else {
        Err("the pictures are not the same".into())
    }
}

/// Checks that the viewer draws every frame of the players as the video chip would, including those that no recording has.
pub fn drawings(rom: &Rom) -> Result<(), Box<dyn Error>> {
    const LEFT: i16 = 160;
    const TOP: i16 = 112;
    let mut registers = [0; 24];
    // The picture is on, the list of sprites is in `$F000`, and it is 320 pixels wide.
    (registers[1], registers[5], registers[0x0C]) = (0x40, 0x78, 0x81);
    let (mut frames, mut wrong) = (0, 0);
    for (who, action) in
        PLAYERS.iter().flat_map(|who| (0..who.actions).map(move |action| (who, action)))
    {
        for left in [false, true] {
            let Some(animation) = who.animation(rom, action, left)? else { continue };
            for frame in &animation.frames {
                let mut memory = vec![0; RAM];
                for piece in &frame.pieces {
                    let (across, down) = piece.cells();
                    for number in (piece.attributes & 0x7FF..).take((across * down) as usize) {
                        let cell = cast::cell(rom, frame, number)?.ok_or("a cell is missing")?;
                        memory[usize::from(number) * 32..][..32].copy_from_slice(&cell.0);
                    }
                }
                let sprites = frame.sprites(LEFT + 128, TOP + 128, 0, false);
                for (i, sprite) in sprites.iter().enumerate() {
                    let mut words = *sprite;
                    words[1] |= if i + 1 < sprites.len() { i as u16 + 1 } else { 0 };
                    for (n, word) in words.into_iter().enumerate() {
                        memory[0xF000 + 8 * i + 2 * n..][..2].copy_from_slice(&word.to_be_bytes());
                    }
                }
                let video = Video {
                    memory,
                    colors: std::array::from_fn(|i| i as u16),
                    columns: [0; 40],
                    registers,
                };
                let picture = Picture::draw(rom, frame)?;
                let mut ours = vec![0; WIDTH * HEIGHT];
                for (i, pen) in picture.pens.iter().enumerate() {
                    let x = (LEFT + picture.left) as usize + i % picture.width;
                    let y = (TOP + picture.top) as usize + i / picture.width;
                    ours[y * WIDTH + x] = u16::from(*pen);
                }
                frames += 1;
                wrong += usize::from(video.draw().map_err(|error| error.0)? != ours);
            }
        }
    }
    println!("{frames} frames drawn in both ways; {wrong} differ");
    if wrong == 0 { Ok(()) } else { Err("the viewer does not draw as the chip".into()) }
}

/// Puts the part of a plane that is seen in its table of the memory of the chip. The program only keeps there what is near.
fn put_plane(video: &mut Video, ram: &[u8], number: usize, plane: &Plane, end: i32) {
    let (table, camera) = [(0xC000, 0xE000), (0xE000, 0xE100)][number];
    let scroll = usize::from(video.registers[0x0D] & 0x3F) << 10;
    let mode = video.registers[0x0B] & 3;
    // The chip only looks at the low bits, but the program writes the whole place across. Some rounds have strips that move
    // at a quarter, a half or three quarters of the camera. The program may be one step ahead of the picture.
    let up = i32::from(word(ram, camera + 0x0E));
    let far = (i32::from(video.columns[number]) - up + 128).rem_euclid(256) - 128;
    for line in 0..HEIGHT {
        let entry = scroll + 2 * number + 4 * [0, line & 7, line & !7, line][usize::from(mode)];
        let left = -i32::from(word(&video.memory, entry) as i16);
        let y = up + far + line as i32;
        if y >= end {
            break;
        }
        for x in (left.div_euclid(8)..=(left + WIDTH as i32 - 1).div_euclid(8))
            .filter(|x| *x >= 0 && y >= 0)
        {
            let (x, y) = (x as usize, y as usize / 8);
            // What is out of the map is not ours.
            if let Some(cell) = plane.cell(x, y) {
                let at = table + 2 * (y % 32 * 64 + x % 64);
                video.memory[at..at + 2].copy_from_slice(&cell.to_be_bytes());
            }
        }
    }
}

/// Checks the backgrounds: what we read of a round from the ROM against what the program has unpacked, and then the
/// picture that the chip draws when the cells, the colors and the visible part of the planes are ours.
pub fn backgrounds(rom: &Rom, path: &str) -> Result<(), Box<dyn Error>> {
    let mut file = BufReader::new(File::open(path)?);
    let mut round: Option<(u16, Round)> = None;
    let (mut scenes, mut different, mut changed) = (0, 0, BTreeSet::new());
    let (mut colors, mut cells, mut fading) = (BTreeSet::new(), BTreeSet::new(), 0);
    while let Some(scene) = Scene::read(&mut file)? {
        let number = word(&scene.ram, ROUND);
        if scene.ram[MODE] != PLAYING || scene.ram[PLAYER] == 0 {
            continue;
        }
        let goal: [u16; 64] = std::array::from_fn(|i| word(&scene.ram, GOAL + 2 * i));
        let moving = (0..64).filter(|i| scene.video.colors[*i] != goal[*i]).count();
        // The picture comes from black at the start.
        if moving > ANIMATED {
            fading += 1;
            continue;
        }
        if round.as_ref().is_none_or(|round| round.0 != number) {
            round = Some((number, Round::read(rom, number)?));
        }
        let Some((_, round)) = &round else { continue };
        scenes += 1;
        let mut ours = scene.video.clone();
        for (i, color) in round.color_places(rom)? {
            if goal[i] != color {
                return Err(format!("color {i} is another one").into());
            }
            // The program gives some of them other values as time passes, and that is not ours yet.
            if ours.colors[i] == color {
                continue;
            }
            colors.insert(i);
        }
        // After the cells of the round comes what was left in memory, and other things may have taken its place since.
        let words = round.planes.iter().flat_map(|plane| plane.blocks.iter().flatten());
        let used: BTreeSet<_> = words.map(|word| usize::from(word & 0x7FF)).collect();
        for (place, data) in &round.cells {
            for (i, cell) in data.chunks(32).enumerate() {
                let at = place + 32 * i;
                if !used.contains(&(at / 32)) {
                    continue;
                }
                if ours.memory[at..at + cell.len()] != *cell {
                    cells.insert(at / 32);
                }
                ours.memory[at..at + cell.len()].copy_from_slice(cell);
            }
        }
        for (i, plane) in round.planes.iter().enumerate() {
            for (at, block) in plane.map.iter().enumerate() {
                if scene.ram[0x2000 * i + at] != *block {
                    changed.insert((i, at % plane.width, at / plane.width));
                }
            }
            for (at, block) in plane.blocks.iter().enumerate() {
                let theirs = &scene.ram[0x4000 + 0x800 * i + 8 * at..][..8];
                if *block != std::array::from_fn(|n| word(theirs, 2 * n)) {
                    return Err(format!("block {at} of plane {i} is another one").into());
                }
            }
            let end = if (number, i) == (WAVES.0, WAVES.1) { WAVES.2 } else { i32::MAX };
            put_plane(&mut ours, &scene.ram, i, plane, end);
        }
        let picture: Vec<u8> =
            ours.draw().map_err(|error| error.0)?.into_iter().flat_map(rgb).collect();
        let pixels = picture.chunks(3).zip(scene.picture.chunks(3)).filter(|(a, b)| a != b).count();
        if pixels > 0 {
            different += 1;
            if different <= 3 {
                println!("frame {}: {pixels} pixels differ", scene.number);
            }
        }
    }
    let Some((number, _)) = round else { return Err("nobody plays in these scenes".into()) };
    println!(
        "round {}: {scenes} pictures with our background; {different} differ; {fading} dark ones left out",
        number + 1
    );
    println!("  changed by the program: blocks {changed:?}, cells {cells:x?}, colors {colors:?}");
    if different == 0 { Ok(()) } else { Err("the backgrounds are not the same".into()) }
}
