//! The sound: what the 68000 does ([`driver`]), the Z80 with its own program, which plays the samples, and the two
//! chips. The game only asks for numbers.

pub mod driver;
pub mod psg;
pub mod ym2612;
pub mod z80;

use crate::{DataError, pack, rom::Rom};
use alloc::vec::Vec;
use driver::{Chips, Driver};
use psg::Psg;
use ym2612::Ym2612;
use z80::{Bus, Z80};

/// Clocks of the console in a second (NTSC), in a picture, and in a sample of the YM2612.
pub const CLOCKS: u32 = 53_693_175;
/// See [`CLOCKS`].
pub const PICTURE_CLOCKS: u32 = 262 * 3420;
/// See [`CLOCKS`].
pub const SAMPLE_CLOCKS: u32 = 1008;
/// Samples in a second, rounded.
pub const SAMPLE_RATE: u32 = CLOCKS / SAMPLE_CLOCKS;

/// See [`Output::level`]. With fewer, something of the level would stay in the silence.
const FINE: i32 = 12;

const Z80_CLOCKS: u32 = 15;
/// How long the Z80 waits, in clocks of the console, each time that it reads the ROM: the 68000 has to leave it the
/// bus. It is some 3.3 of its own clocks, and the samples sound 1 % higher without it.
const ROM_WAIT: u32 = 50;
/// How long the YM2612 says that it is busy after each value, in clocks of the console. The program of the Z80 waits for it,
/// so it sets how fast the samples go.
const BUSY: u32 = 32 * 42;
/// What the 68000 takes to write a value there: it waits too.
const FM_WRITE: u32 = BUSY + 150;
/// How long the game stops the Z80 in each picture, while it copies its graphics. It depends on how many it copies: this is
/// what was measured in the titles, 0.75 % of the speed of the samples.
const COPIES: u32 = 6700;
/// How long the Z80 sees each interrupt, in its clocks: a line of the picture.
const INTERRUPT: u32 = 3420 / Z80_CLOCKS;
/// The program of the Z80 in the ROM, and its memory.
const PROGRAM: u32 = 0x7_95A2;
const MEMORY: usize = 0x2000;
/// What the 68000 puts at the end of that memory at the start, as in `$01065E`.
const START: (usize, [u8; 4]) = (0x1FF8, [0, 0x80, 7, 0x80]);
/// Where the 68000 looks if the Z80 plays a sample that the music may not cut, and where it writes the number of the
/// next one.
const TALKING: usize = 0x1FF6;
const SAMPLE: usize = 0x1FFF;

/// What the Z80 sees.
struct Board<'a> {
    rom: &'a Rom,
    memory: Vec<u8>,
    /// Which 32 KiB of the ROM the Z80 sees. It is written bit by bit.
    bank: u32,
    /// Clocks that it has to wait for what it has read.
    wait: u32,
    /// Clocks that the YM2612 will still be busy.
    busy: u32,
    /// Whether this instruction has begun that.
    wrote: bool,
    ym: Ym2612,
    psg: Psg,
}

impl Bus for Board<'_> {
    fn read(&mut self, address: u16) -> u8 {
        match address {
            0..0x4000 => self.memory[usize::from(address) % MEMORY],
            0x4000..0x6000 => self.ym.status() | u8::from(self.busy > 0) << 7,
            0x8000.. => {
                self.wait += ROM_WAIT;
                self.rom.u8(self.bank << 15 | u32::from(address & 0x7FFF)).unwrap_or(0xFF)
            }
            _ => 0xFF,
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        match address {
            0..0x4000 => self.memory[usize::from(address) % MEMORY] = value,
            0x4000..0x6000 => {
                self.ym.write(address as u8 & 3, value);
                if address & 1 != 0 {
                    // It begins when the instruction ends.
                    self.busy = BUSY;
                    self.wrote = true;
                }
            }
            0x6000..0x6100 => self.bank = self.bank >> 1 | u32::from(value & 1) << 8,
            0x7F11 => self.psg.write(value),
            _ => {}
        }
    }
}

/// All the sound of the console, with a game.
pub struct Sound<'a> {
    driver: Driver,
    output: Output<'a>,
}

struct Output<'a> {
    board: Board<'a>,
    z80: Z80,
    /// Clocks since the picture began, and how far the Z80 has gone.
    clock: u32,
    z80_clock: u32,
    /// How far the program of the 68000 has gone.
    program: u32,
    psg_clock: u32,
    /// What the output lets through of the high frequencies, and the part of it that does not change, which is taken away.
    /// With [`FINE`] more bits.
    low: [i32; 2],
    level: [i32; 2],
    samples: Vec<[i16; 2]>,
}

impl Chips for Output<'_> {
    fn fm(&mut self, register: usize, value: u8) {
        self.board.ym.set(register, value);
        // The Z80 is stopped.
        self.z80_clock += FM_WRITE;
        self.program += FM_WRITE;
        while self.clock < self.program {
            self.sample();
        }
    }

    fn psg(&mut self, value: u8) {
        self.board.psg.write(value);
    }

    fn sample(&mut self, number: u8) {
        self.board.memory[SAMPLE] = number;
    }

    fn is_talking(&mut self) -> bool {
        self.board.memory[TALKING] != 0
    }
}

impl Output<'_> {
    /// Lets the Z80 go on until now, and takes a sample.
    fn sample(&mut self) {
        /// How much of the level goes away with each sample: 1/2^10, which is some 8 Hz.
        const DECAY: i32 = 10;
        /// The console has a filter at its output (the first model), a resistor and a capacitor: 3390 Hz. How much of the
        /// difference goes through in a sample, of 256.
        const FILTER: i32 = 73;
        self.clock += SAMPLE_CLOCKS;
        while self.z80_clock < self.clock {
            let interrupt = self.z80_clock < INTERRUPT * Z80_CLOCKS;
            let mut clocks = Z80_CLOCKS * self.z80.step(&mut self.board, interrupt);
            clocks += core::mem::take(&mut self.board.wait);
            if !core::mem::take(&mut self.board.wrote) {
                self.board.busy = self.board.busy.saturating_sub(clocks);
            }
            self.z80_clock += clocks;
        }
        self.psg_clock += SAMPLE_CLOCKS;
        let steps = self.psg_clock / psg::STEP_CLOCKS;
        self.psg_clock %= psg::STEP_CLOCKS;
        let psg = (0..steps).map(|_| self.board.psg.step()).sum::<i32>() / steps as i32;
        let fm = self.board.ym.sample();
        let mut sides = [0; 2];
        for i in 0..2 {
            self.low[i] += ((((fm[i] + psg) << FINE) - self.low[i]) >> 8) * FILTER;
            self.level[i] += (self.low[i] - self.level[i]) >> DECAY;
            sides[i] = ((self.low[i] - self.level[i]) >> FINE)
                .clamp(i16::MIN.into(), i16::MAX.into()) as i16;
        }
        self.samples.push(sides);
    }
}

impl<'a> Sound<'a> {
    /// The console just after it is turned on.
    pub fn new(rom: &'a Rom) -> Result<Self, DataError> {
        let mut memory = pack::bytes(rom, PROGRAM)?;
        memory.resize(MEMORY, 0);
        memory[START.0..][..START.1.len()].copy_from_slice(&START.1);
        let board = Board {
            rom,
            memory,
            bank: 0,
            wait: 0,
            busy: 0,
            wrote: false,
            ym: Ym2612::default(),
            psg: Psg::default(),
        };
        Ok(Self {
            driver: Driver::default(),
            output: Output {
                board,
                z80: Z80::default(),
                clock: 0,
                z80_clock: 0,
                program: 0,
                psg_clock: 0,
                low: [0; 2],
                level: [0; 2],
                samples: Vec::new(),
            },
        })
    }

    /// Asks for a piece of music, a hit, or something else.
    pub fn order(&mut self, number: u8) {
        self.driver.order(number);
    }

    /// The samples of the next picture, left and right, [`SAMPLE_RATE`] in a second.
    pub fn picture(&mut self) -> Vec<[i16; 2]> {
        let output = &mut self.output;
        output.z80_clock += COPIES;
        output.program = output.clock;
        self.driver.advance(output.board.rom, output);
        while output.clock < PICTURE_CLOCKS {
            output.sample();
        }
        output.clock -= PICTURE_CLOCKS;
        output.z80_clock = output.z80_clock.saturating_sub(PICTURE_CLOCKS);
        core::mem::take(&mut output.samples)
    }
}
