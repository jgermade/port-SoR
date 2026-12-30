//! Compares the sound with the original, and writes it to files.

use port_sor_core::{
    rom::Rom,
    sound::{
        SAMPLE_RATE, Sound,
        driver::{Chips, Driver},
        ym2612::Ym2612,
    },
};
use std::{error::Error, fmt::Write as _, fs};

/// Gives a YM2612 the lines of a file, `REGISTER VALUE` or `SAMPLES`, in hexadecimal, and prints its samples.
pub fn chip(path: &str) -> Result<(), Box<dyn Error>> {
    let mut ym = Ym2612::default();
    let mut out = String::new();
    for line in fs::read_to_string(path)?.lines() {
        let numbers = line
            .split_whitespace()
            .map(|word| usize::from_str_radix(word, 16))
            .collect::<Result<Vec<_>, _>>()?;
        match numbers[..] {
            [register, value] => ym.set(register, value as u8),
            [count] => {
                for _ in 0..count {
                    let [left, right] = ym.sample();
                    writeln!(out, "{left} {right}")?;
                }
            }
            _ => return Err(format!("bad line: {line}").into()),
        }
    }
    print!("{out}");
    Ok(())
}

/// What the driver writes, as `tools/mame/sound.lua` does: a letter for each chip and two numbers.
#[derive(Default)]
struct Written {
    lines: Vec<String>,
    /// What the Z80 says each time that the driver looks at it.
    talks: Vec<bool>,
}

impl Chips for Written {
    fn fm(&mut self, register: usize, value: u8) {
        self.lines.push(format!("F {register:x} {value:x}"));
    }

    fn psg(&mut self, value: u8) {
        self.lines.push(format!("P {value:x}"));
    }

    fn sample(&mut self, number: u8) {
        self.lines.push(format!("S {number:x}"));
    }

    fn is_talking(&mut self) -> bool {
        !self.talks.is_empty() && self.talks.remove(0)
    }
}

/// Where the driver keeps its orders.
const ORDERS: std::ops::Range<usize> = 0xA..0xD;

/// Compares what the driver does with a file of `tools/mame/sound.lua`. See there what each line is.
pub fn driver(rom: &Rom, path: &str) -> Result<(), Box<dyn Error>> {
    let text = fs::read_to_string(path)?;
    let mut driver = Driver::default();
    let (mut turns, mut writes, mut different) = (0, 0, 0);
    for turn in text.split("D ").skip(1) {
        let mut lines = turn.lines();
        let first = lines.next().unwrap_or_default();
        let numbers = first
            .split(' ')
            .map(|word| u8::from_str_radix(word, 16))
            .collect::<Result<Vec<_>, _>>()?;
        let [a, b, c] = numbers[..] else { return Err(format!("bad turn: {first}").into()) };
        let talks = turn
            .lines()
            .filter_map(|line| line.strip_prefix("T "))
            .map(|value| value != "0")
            .collect();
        let theirs: Vec<_> = lines.filter(|line| !line.starts_with(['M', 'T'])).collect();
        let memory = turn.lines().find_map(|line| line.strip_prefix("M ")).unwrap_or_default();
        driver.memory[ORDERS].copy_from_slice(&[a, b, c]);
        let mut written = Written { talks, ..Default::default() };
        driver.advance(rom, &mut written);
        turns += 1;
        writes += theirs.len();
        // The game may have asked for something else since then.
        for at in ORDERS {
            driver.memory[at] =
                u8::from_str_radix(memory.get(2 * at..2 * at + 2).unwrap_or_default(), 16)
                    .unwrap_or(0);
        }
        let ours: String =
            driver.memory.iter().fold(String::new(), |text, byte| text + &format!("{byte:02x}"));
        // The last turn may be cut, and the game clears all its memory after the first one.
        let cleared = turns == 1 && memory.bytes().all(|digit| digit == b'0');
        if cleared {
            driver.memory.fill(0);
        }
        if memory.len() == ours.len() && (written.lines != theirs || ours != memory && !cleared) {
            different += 1;
            if different <= 5 {
                eprintln!(
                    "turn {turns}, orders {first}:\n  ours   {:?}\n  theirs {theirs:?}",
                    written.lines
                );
                for (at, (ours, theirs)) in
                    ours.as_bytes().chunks(2).zip(memory.as_bytes().chunks(2)).enumerate()
                {
                    if ours != theirs {
                        let text = String::from_utf8_lossy;
                        eprintln!(
                            "  at {:x}: ours {}, theirs {}",
                            0xF000 + at,
                            text(ours),
                            text(theirs)
                        );
                    }
                }
            }
            driver.memory = std::array::from_fn(|at| {
                u8::from_str_radix(&memory[2 * at..2 * at + 2], 16).unwrap_or(0)
            });
        }
    }
    println!("{turns} turns of the driver, {writes} writes; {different} differ");
    if different > 0 || turns == 0 { Err("it is not the same".into()) } else { Ok(()) }
}

/// Writes a file with the sound of some orders. Each word is `PICTURE:ORDER`, the order in hexadecimal, and the last one the
/// number of pictures.
pub fn record(rom: &Rom, out: &str, orders: &[&str]) -> Result<(), Box<dyn Error>> {
    let (last, orders) = orders.split_last().ok_or("no pictures")?;
    let orders = orders
        .iter()
        .map(|order| {
            let (picture, number) = order.split_once(':').ok_or("bad order")?;
            Ok((picture.parse()?, u8::from_str_radix(number, 16)?))
        })
        .collect::<Result<Vec<(u32, u8)>, Box<dyn Error>>>()?;
    let mut sound = Sound::new(rom)?;
    let mut samples = Vec::new();
    for picture in 0..last.parse()? {
        orders.iter().filter(|(at, _)| *at == picture).for_each(|(_, number)| sound.order(*number));
        samples.extend(sound.picture());
    }
    let data: Vec<u8> = samples.iter().flatten().flat_map(|side| side.to_le_bytes()).collect();
    let mut file = Vec::new();
    file.extend(b"RIFF");
    file.extend((36 + data.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    file.extend(SAMPLE_RATE.to_le_bytes());
    file.extend((SAMPLE_RATE * 4).to_le_bytes());
    file.extend(b"\x04\0\x10\0data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    fs::write(out, file)?;
    Ok(())
}
