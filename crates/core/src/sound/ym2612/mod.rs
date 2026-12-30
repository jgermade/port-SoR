// BSD 3-Clause License
//
// Copyright (c) 2021, Aaron Giles
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
// 1. Redistributions of source code must retain the above copyright notice, this
//    list of conditions and the following disclaimer.
//
// 2. Redistributions in binary form must reproduce the above copyright notice,
//    this list of conditions and the following disclaimer in the documentation
//    and/or other materials provided with the distribution.
//
// 3. Neither the name of the copyright holder nor the names of its
//    contributors may be used to endorse or promote products derived from
//    this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE

//! The YM2612, which makes most of the music and of the hits. It has six voices, and each one joins four sine waves that
//! change the phase of each other (FM). The last voice can give samples instead.
//!
//! It is a translation to Rust of the part of [ymfm](https://github.com/aaronsgiles/ymfm) that this chip needs, and
//! gives the same samples. Its license is above.

mod tables;

use tables::{DETUNE, INCREMENTS, POWER, SINE};

/// Voices of the chip.
const VOICES: usize = 6;
/// The register with the timers, and with how the third voice gets its notes.
const MODE: usize = 0x27;
/// The register of the keys.
const KEYS: usize = 0x28;

/// The highest attenuation, and the one from which nothing is heard.
const SILENT: u32 = 0x3FF;
const QUIET: u32 = 0x380;
/// Rates of attack from here on have no attack.
const NO_ATTACK: u32 = 62;
/// Half of the attenuation. Envelopes that repeat (SSG-EG) turn there.
const HALF: u32 = 0x200;
/// Every so many samples, the chip looks for voices that have ended.
const CHECK_SAMPLES: u32 = 4096;
/// Samples until the LFO moves, by its rate.
const LFO_SAMPLES: [u32; 8] = [109, 78, 72, 68, 63, 45, 9, 6];

/// What a voice does with its four waves: which ones change the phase of the second, third and
/// fourth ones, and if the first three are heard. The fourth one always is.
/// The numbers are places in the array of `Ym2612::output`.
const ALGORITHMS: [([usize; 3], [bool; 3]); 8] = [
    ([1, 2, 3], [false, false, false]),
    ([0, 5, 3], [false, false, false]),
    ([0, 2, 6], [false, false, false]),
    ([1, 0, 7], [false, false, false]),
    ([1, 0, 3], [false, true, false]),
    ([1, 1, 1], [false, true, true]),
    ([1, 0, 0], [false, true, true]),
    ([0, 0, 0], [true, true, true]),
];

/// How the LFO changes the frequency: two shifts of the number of the note, by sensitivity and by the LFO.
const VIBRATO: [[u8; 8]; 8] = [
    [0x77, 0x77, 0x77, 0x77, 0x77, 0x77, 0x77, 0x77],
    [0x77, 0x77, 0x77, 0x77, 0x72, 0x72, 0x72, 0x72],
    [0x77, 0x77, 0x77, 0x72, 0x72, 0x72, 0x17, 0x17],
    [0x77, 0x77, 0x72, 0x72, 0x17, 0x17, 0x12, 0x12],
    [0x77, 0x77, 0x72, 0x17, 0x17, 0x17, 0x12, 0x07],
    [0x77, 0x77, 0x17, 0x12, 0x07, 0x07, 0x02, 0x01],
    [0x77, 0x77, 0x17, 0x12, 0x07, 0x07, 0x02, 0x01],
    [0x77, 0x77, 0x17, 0x12, 0x07, 0x07, 0x02, 0x01],
];

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Phase {
    Attack,
    Decay,
    Sustain,
    #[default]
    Release,
}

/// What the registers say about a wave.
#[derive(Debug, Clone, Copy, Default)]
struct Settings {
    /// Unless the LFO changes it all the time.
    step: Option<u32>,
    /// Octave (3 bits) and frequency (11 bits).
    note: u32,
    detune: i32,
    /// In halves.
    multiple: u32,
    level: u32,
    sustain: u32,
    /// By [`Phase`].
    rates: [u32; 4],
    /// The LFO changes the volume too.
    tremolo: bool,
    /// How the envelope repeats, if it does (SSG-EG).
    repeats: Option<u8>,
}

/// One of the 24 sine waves, with its envelope.
#[derive(Debug, Clone)]
struct Wave {
    phase: u32,
    attenuation: u32,
    envelope: Phase,
    inverted: bool,
    key: bool,
    /// From the last write or, only for a sample, from the timer A.
    pressed: bool,
    pressed_by_timer: bool,
    settings: Settings,
}

impl Default for Wave {
    fn default() -> Self {
        Self {
            phase: 0,
            attenuation: SILENT,
            envelope: Phase::Release,
            inverted: false,
            key: false,
            pressed: false,
            pressed_by_timer: false,
            settings: Settings::default(),
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Voice {
    feedback: [i32; 2],
    /// What the first wave gave in the last sample.
    last: i32,
    active: bool,
    waves: [Wave; 4],
}

#[derive(Debug, Clone, Copy, Default)]
struct Timer {
    running: bool,
    /// Samples until it ends.
    left: u32,
}

/// The chip.
#[derive(Debug, Clone)]
pub struct Ym2612 {
    /// The second half is that of the last three voices.
    registers: [u8; 0x200],
    address: usize,
    /// High bits of the notes, which wait for the low ones.
    high: [u8; 2],
    /// The sample that replaces the last voice, with 9 bits, and whether it does.
    dac: u16,
    dac_on: bool,
    status: u8,
    timers: [Timer; 2],
    clock: u32,
    changed: bool,
    since_check: u32,
    envelope_counter: u32,
    lfo: u32,
    /// The LFO as a volume.
    tremolo: u32,
    voices: [Voice; VOICES],
}

impl Default for Ym2612 {
    fn default() -> Self {
        let mut registers = [0; 0x200];
        for part in [0, 0x100] {
            registers[part + 0xB4..part + 0xB7].fill(0xC0);
        }
        Self {
            registers,
            address: 0,
            high: [0; 2],
            dac: 0,
            dac_on: false,
            status: 0,
            timers: [Timer::default(); 2],
            clock: 0,
            changed: true,
            since_check: 0,
            envelope_counter: 0,
            lfo: 0,
            tremolo: 0,
            voices: core::array::from_fn(|_| Voice::default()),
        }
    }
}

const fn bits(value: u32, first: u32, count: u32) -> u32 {
    value >> first & ((1 << count) - 1)
}

/// Where the registers of a voice begin.
const fn part_of(voice: usize) -> usize {
    voice % 3 + 0x100 * (voice / 3)
}

impl Ym2612 {
    /// Which timers have ended, in the two lowest bits. Whether it is busy is not here: it depends on the clock.
    pub fn status(&self) -> u8 {
        self.status
    }

    /// A write to one of its four places: the number of a register and its value, for each half.
    pub fn write(&mut self, place: u8, value: u8) {
        let part = usize::from(place >> 1 & 1) << 8;
        if place & 1 == 0 {
            self.address = part | usize::from(value);
        } else if self.address & 0x100 == part {
            self.set(self.address, value);
        }
    }

    /// Changes a register. Those of the second half are from 0x100 on.
    pub fn set(&mut self, register: usize, value: u8) {
        match register {
            0x2A => self.dac = self.dac & !0x1FE | u16::from(value ^ 0x80) << 1,
            0x2B => self.dac_on = value & 0x80 != 0,
            0x2C => self.dac = self.dac & !1 | u16::from(value >> 3 & 1),
            _ => {
                self.changed = true;
                self.set_wave(register, value);
            }
        }
    }

    fn set_wave(&mut self, register: usize, value: u8) {
        match register & 0xFF {
            // The high bits of a note only count when the low ones come.
            low @ 0xA0..=0xAF => {
                let high = &mut self.high[low >> 3 & 1];
                if low & 3 == 3 {
                } else if low & 4 != 0 {
                    *high = value & 0x3F;
                } else {
                    self.registers[register | 4] = *high;
                    self.registers[register] = value;
                }
            }
            0xB8..=0xBF => {}
            _ => self.registers[register] = value,
        }
        if register == KEYS && value & 3 != 3 {
            let voice = usize::from(value & 3) + if value & 4 != 0 { 3 } else { 0 };
            for (i, wave) in self.voices[voice].waves.iter_mut().enumerate() {
                wave.pressed = value >> (4 + i) & 1 != 0;
            }
        } else if register == MODE {
            self.status &= !(value >> 4 & 3);
            // The clock of the timer B never stops, so its first turn is shorter.
            self.load(1, value & 2 != 0, self.clock & 15);
            self.load(0, value & 1 != 0, 0);
        }
    }

    fn load(&mut self, number: usize, runs: bool, early: u32) {
        let timer = &mut self.timers[number];
        if runs && !timer.running {
            let register = |at: usize| u32::from(self.registers[at]);
            timer.left = if number == 0 {
                1024 - (register(0x24) << 2 | register(0x25) & 3)
            } else {
                16 * (256 - register(0x26)) - early
            };
        }
        timer.running = runs;
    }

    fn advance_timers(&mut self) {
        for number in 0..2 {
            let timer = &mut self.timers[number];
            if !timer.running {
                continue;
            }
            timer.left -= 1;
            if timer.left > 0 {
                continue;
            }
            timer.running = false;
            self.load(number, true, 0);
            let mode = self.registers[MODE];
            if mode & 4 << number != 0 {
                self.status |= 1 << number;
            }
            if number == 0 && mode >> 6 == 2 {
                self.voices[2].waves.iter_mut().for_each(|wave| wave.pressed_by_timer = true);
                self.changed = true;
            }
        }
    }

    /// The next sample: left and right, with 16 bits.
    pub fn sample(&mut self) -> [i32; 2] {
        self.clock = self.clock.wrapping_add(1);
        if self.changed || self.since_check >= CHECK_SAMPLES {
            (self.changed, self.since_check) = (false, 0);
            for number in 0..VOICES {
                self.prepare(number);
            }
        } else {
            self.since_check += 1;
        }
        // Envelopes move once every three samples.
        self.envelope_counter = self.envelope_counter.wrapping_add(1);
        if self.envelope_counter & 3 == 3 {
            self.envelope_counter = self.envelope_counter.wrapping_add(1);
        }
        let moves = self.envelope_counter & 3 == 0;
        let vibrato = self.advance_lfo();
        for (number, voice) in self.voices.iter_mut().enumerate() {
            voice.feedback = [voice.feedback[1], voice.last];
            let sensitivity = self.registers[part_of(number) + 0xB4] & 7;
            for wave in &mut voice.waves {
                wave.repeat();
                if moves {
                    wave.move_envelope(self.envelope_counter >> 2);
                }
                let settings = &wave.settings;
                let step = settings.step.unwrap_or_else(|| settings.step(sensitivity, vibrato));
                wave.phase = wave.phase.wrapping_add(step);
            }
        }
        let mut sum = [0; 2];
        for number in 0..VOICES {
            let sides = self.registers[part_of(number) + 0xB4];
            let value = if number == VOICES - 1 && self.dac_on {
                i32::from((self.dac << 7) as i16 >> 7)
            } else if self.voices[number].active {
                self.output(number)
            } else {
                0
            };
            for (sum, side) in sum.iter_mut().zip([0x80, 0x40]) {
                *sum += through_converter(if sides & side != 0 { value } else { 0 });
            }
        }
        self.advance_timers();
        // The voices go out one after another. The rest makes up for the converter.
        sum.map(|sum| sum * 128 * 64 / (6 * 65))
    }

    /// Reads the registers of a voice after a change.
    fn prepare(&mut self, number: usize) {
        let part = part_of(number);
        let read = |at: usize| u32::from(self.registers[at]);
        let own_notes = number == 2 && read(MODE) >> 6 != 0;
        let lfo = read(0x22) & 8 != 0;
        let vibrato = lfo && read(part + 0xB4) & 7 != 0;
        let voice = &mut self.voices[number];
        voice.active = false;
        for (i, wave) in voice.waves.iter_mut().enumerate() {
            let read = |at: usize| u32::from(self.registers[at + part + [0, 8, 4, 12][i]]);
            // In that mode, three of the waves of the third voice have other notes.
            let low = part
                + match i {
                    0 if own_notes => 0xA9 - 2,
                    1 if own_notes => 0xAA - 2,
                    2 if own_notes => 0xA8 - 2,
                    _ => 0xA0,
                };
            let note =
                bits(self.registers[low + 4].into(), 0, 6) << 8 | u32::from(self.registers[low]);
            let key_code = bits(note, 10, 4) << 1 | bits(0xFE80, bits(note, 7, 4), 1);
            let faster = key_code >> (3 - bits(read(0x50), 6, 2));
            let rate = |rate: u32| if rate == 0 { 0 } else { (rate + faster).min(63) };
            let sustain = read(0x80) >> 4;
            let detune = i32::from(DETUNE[key_code as usize][bits(read(0x30), 4, 2) as usize]);
            let mut settings = Settings {
                step: None,
                note,
                detune: if read(0x30) & 0x40 == 0 { detune } else { -detune },
                multiple: (2 * bits(read(0x30), 0, 4)).max(1),
                level: bits(read(0x40), 0, 7) << 3,
                sustain: (sustain | (sustain + 1) & 0x10) << 5,
                rates: [
                    rate(2 * bits(read(0x50), 0, 5)),
                    rate(2 * bits(read(0x60), 0, 5)),
                    rate(2 * bits(read(0x70), 0, 5)),
                    rate(4 * bits(read(0x80), 0, 4) + 2),
                ],
                tremolo: read(0x60) & 0x80 != 0,
                repeats: (read(0x90) & 8 != 0).then_some((read(0x90) & 7) as u8),
            };
            if !vibrato {
                // Even without the LFO, the sensitivity makes no difference with 0.
                settings.step = Some(settings.step(0, 0));
            }
            wave.settings = settings;
            wave.press();
            voice.active |= wave.envelope != Phase::Release || wave.attenuation < QUIET;
        }
    }

    /// Moves the slow wave that changes the others. Returns how much it changes the frequency now.
    fn advance_lfo(&mut self) -> i32 {
        let settings = self.registers[0x22];
        if settings & 8 == 0 {
            (self.lfo, self.tremolo) = (0, 0x3F);
            return 0;
        }
        let since = self.lfo & 0xFF;
        self.lfo = self.lfo.wrapping_add(1);
        if since >= LFO_SAMPLES[usize::from(settings & 7)] {
            // The chip goes on one too many.
            self.lfo = self.lfo.wrapping_add(0x101 - since);
        }
        self.tremolo = bits(self.lfo, 8, 6) ^ if bits(self.lfo, 14, 1) == 0 { 0x3F } else { 0 };
        let vibrato = bits(self.lfo, 10, 3) ^ if bits(self.lfo, 13, 1) != 0 { 7 } else { 0 };
        if bits(self.lfo, 14, 1) != 0 { -(vibrato as i32) } else { vibrato as i32 }
    }

    /// Joins the four waves of a voice.
    fn output(&mut self, number: usize) -> i32 {
        let part = part_of(number);
        let (settings, sides) = (self.registers[part + 0xB0], self.registers[part + 0xB4]);
        let tremolo = self.tremolo << 1 >> ((1 << (sides >> 4 & 3 ^ 3)) - 1);
        let voice = &mut self.voices[number];

        let [before, last] = voice.feedback;
        let feedback = settings >> 3 & 7;
        let change = if feedback == 0 { 0 } else { (before + last) >> (10 - feedback) };
        let first = voice.waves[0].value(change, tremolo);
        voice.last = first;
        if sides >> 6 == 0 {
            return 0;
        }

        let (inputs, heard) = ALGORITHMS[usize::from(settings & 7)];
        // Nothing, each of the first three waves, nothing again, and their sums.
        let mut outputs = [0, first, 0, 0, 0, 0, 0, 0];
        outputs[2] = voice.waves[1].value(outputs[inputs[0]] >> 1, tremolo);
        outputs[5] = first + outputs[2];
        outputs[3] = voice.waves[2].value(outputs[inputs[1]] >> 1, tremolo);
        outputs[6] = first + outputs[3];
        outputs[7] = outputs[2] + outputs[3];
        // The converter has 9 bits.
        let mut result = voice.waves[3].value(outputs[inputs[2]] >> 1, tremolo) >> 5;
        for (i, heard) in heard.into_iter().enumerate() {
            if heard {
                result = (result + (outputs[i + 1] >> 5)).clamp(-257, 256);
            }
        }
        result
    }
}

/// The converter jumps between the negative values and the others.
fn through_converter(value: i32) -> i32 {
    if value < 0 { value - 3 } else { value + 4 }
}

impl Settings {
    /// How much the phase moves in a sample.
    fn step(&self, sensitivity: u8, vibrato: i32) -> u32 {
        let mut frequency = bits(self.note, 0, 11) << 1;
        if sensitivity != 0 {
            let high = bits(self.note, 4, 7);
            let size = vibrato.unsigned_abs() as usize & 7;
            let shifts = VIBRATO[usize::from(sensitivity)][size];
            let change = (high >> (shifts & 15)) + (high >> (shifts >> 4));
            let change = (change << sensitivity.saturating_sub(5) >> 2) as i32;
            let change = if vibrato < 0 { -change } else { change };
            frequency = frequency.wrapping_add_signed(change) & 0xFFF;
        }
        let step = frequency << bits(self.note, 11, 3) >> 2;
        ((step.wrapping_add_signed(self.detune) & 0x1_FFFF) * self.multiple) >> 1
    }
}

impl Wave {
    /// Follows its key.
    fn press(&mut self) {
        let pressed = self.pressed | core::mem::take(&mut self.pressed_by_timer);
        if pressed == self.key {
            return;
        }
        self.key = pressed;
        if pressed {
            self.attack(false);
        } else if self.envelope != Phase::Release {
            self.envelope = Phase::Release;
            if core::mem::take(&mut self.inverted) {
                self.attenuation = HALF.wrapping_sub(self.attenuation) & SILENT;
            }
        }
    }

    fn attack(&mut self, again: bool) {
        if self.envelope == Phase::Attack {
            return;
        }
        self.envelope = Phase::Attack;
        if !again {
            self.inverted = self.settings.repeats.is_some_and(|mode| mode & 4 != 0);
            self.phase = 0;
        }
        if self.settings.rates[Phase::Attack as usize] >= NO_ATTACK {
            self.attenuation = 0;
        }
    }

    /// What an envelope that repeats does at the end of each turn.
    fn repeat(&mut self) {
        let Some(mode) = self.settings.repeats else {
            self.inverted = false;
            return;
        };
        if self.attenuation & HALF == 0 {
            return;
        }
        if mode & 1 != 0 {
            // It stays high or low.
            self.inverted = (mode >> 2 ^ mode >> 1) & 1 != 0;
            if self.envelope != Phase::Attack {
                self.attenuation = if self.inverted { HALF } else { SILENT };
            }
        } else {
            self.inverted ^= mode & 2 != 0;
            if matches!(self.envelope, Phase::Decay | Phase::Sustain) {
                self.attack(true);
            }
            if mode & 2 == 0 {
                self.phase = 0;
            }
        }
        if self.envelope == Phase::Release {
            self.attenuation = SILENT;
        }
    }

    fn move_envelope(&mut self, counter: u32) {
        if self.envelope == Phase::Attack && self.attenuation == 0 {
            self.envelope = Phase::Decay;
        }
        if self.envelope == Phase::Decay && self.attenuation >= self.settings.sustain {
            self.envelope = Phase::Sustain;
        }
        let rate = self.settings.rates[self.envelope as usize];
        let shift = rate >> 2;
        let counter = counter << shift;
        if bits(counter, 0, 11) != 0 {
            return;
        }
        let digit = bits(counter, shift.max(11), 3);
        let increment = bits(INCREMENTS[rate as usize], 4 * digit, 4);
        if self.envelope != Phase::Attack {
            if self.settings.repeats.is_none() {
                self.attenuation += increment;
            } else if self.attenuation < HALF {
                self.attenuation += 4 * increment;
            }
            self.attenuation = self.attenuation.min(SILENT);
        } else if rate < NO_ATTACK {
            // In 16 bits, as if it were negative.
            let change = (!(self.attenuation as i32) * increment as i32) >> 4;
            self.attenuation = self.attenuation.wrapping_add_signed(change);
        }
    }

    fn attenuation(&self, tremolo: u32) -> u32 {
        let own = if self.inverted {
            HALF.wrapping_sub(self.attenuation) & SILENT
        } else {
            self.attenuation
        };
        let tremolo = if self.settings.tremolo { tremolo } else { 0 };
        (own + tremolo + self.settings.level).min(SILENT)
    }

    /// Its value, with 14 bits, if something else moves its phase.
    fn value(&self, change: i32, tremolo: u32) -> i32 {
        if self.attenuation > QUIET {
            return 0;
        }
        let phase = (self.phase >> 10).wrapping_add_signed(change);
        let place = if phase & 0x100 == 0 { phase } else { !phase };
        let sine = u32::from(SINE[place as usize & 0xFF]);
        let attenuation = sine + (self.attenuation(tremolo) << 2);
        let volume = (u32::from(POWER[attenuation as usize & 0xFF]) | 0x400) << 2;
        let volume = (volume >> (attenuation >> 8)) as i32;
        if phase & 0x200 == 0 { volume } else { -volume }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    /// A sine wave alone in the first voice, of A4.
    fn sine() -> Ym2612 {
        let mut ym = Ym2612::default();
        for (register, value) in [
            (0xB0, 7),
            (0xB4, 0xC0),
            (0x30, 1),
            (0x40, 0),
            (0x44, 0x7F),
            (0x48, 0x7F),
            (0x4C, 0x7F),
            (0x50, 0x1F),
            (0x80, 0x0F),
            (0xA4, 0x24),
            (0xA0, 0x3B),
            (0x28, 0x10),
        ] {
            ym.set(register, value);
        }
        ym
    }

    #[test]
    fn a_note_has_its_frequency() {
        let mut ym = sine();
        let samples: Vec<i32> = (0..53267).map(|_| ym.sample()[0]).collect();
        let most = *samples.iter().max().unwrap();
        // With a margin, because of the noise of its converter around the zero.
        let mut high = false;
        let mut rises = 0;
        for sample in &samples {
            if !high && *sample > most / 2 {
                rises += 1;
                high = true;
            } else if *sample < -most / 2 {
                high = false;
            }
        }
        assert!((438..=442).contains(&rises), "{rises}");
    }

    #[test]
    fn a_note_ends() {
        let mut ym = sine();
        (0..100).for_each(|_| _ = ym.sample());
        ym.set(0x28, 0);
        (0..5000).for_each(|_| _ = ym.sample());
        let silence = ym.sample();
        assert!((0..100).all(|_| ym.sample() == silence));
    }

    #[test]
    fn the_sides_are_chosen() {
        let mut ym = sine();
        ym.set(0xB4, 0x80);
        let silence = Ym2612::default().sample()[1];
        let samples: Vec<_> = (0..200).map(|_| ym.sample()).collect();
        assert!(samples.iter().any(|sample| sample[0] > 1000));
        // The converter leaves a little of the voices that are off.
        assert!(samples.iter().all(|sample| (sample[1] - silence).abs() < 1000));
    }

    #[test]
    fn the_timer_ends() {
        let mut ym = Ym2612::default();
        // 1024 - 4 * 250 samples.
        ym.set(0x24, 250);
        ym.set(0x25, 0);
        ym.set(0x27, 0x05);
        let ends = (1..100).find(|_| {
            ym.sample();
            ym.status() & 1 != 0
        });
        assert!(matches!(ends, Some(23..=25)), "{ends:?}");
        ym.set(0x27, 0x15);
        assert_eq!(ym.status() & 1, 0);
    }
}
