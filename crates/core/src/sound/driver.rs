//! What the 68000 does with the sound, as the program at `$072914`: it reads the music and the hits from the ROM, and
//! tells the chips what to play. It is one of the drivers that Sega gave to those who made games (SMPS).
//!
//! It runs once per picture, and keeps all that it knows in `$FFF000` to `$FFF36F`. Here it is the same block of memory,
//! because the program reuses some places for other things, and to compare it with the original.

use crate::rom::Rom;

/// Bytes of memory of the driver.
pub const MEMORY: usize = 0x370;
/// Orders that it can take at once.
pub const ORDERS: usize = 3;

/// What the driver writes to.
pub trait Chips {
    /// A register of the YM2612. Those of the second half are from 0x100 on.
    fn fm(&mut self, register: usize, value: u8);
    /// A byte for the PSG.
    fn psg(&mut self, value: u8);
    /// A sample for the Z80 to play.
    fn sample(&mut self, number: u8);
    /// The Z80 plays a sample that the music may not cut.
    fn is_talking(&mut self) -> bool;
}

/// Data of the program.
mod data {
    /// How much each order matters, from `FIRST_ORDER` on. One does not stop another that matters more.
    pub const PRIORITIES: u32 = 0x7_2824;
    pub const MUSIC: u32 = 0x7_288C;
    pub const ENVELOPES: u32 = 0x7_28D0;
    pub const SPECIAL_NOTES: u32 = 0x7_2D04;
    /// How much the voice of each track of a piece of music is after that of the one before.
    pub const VOICES: u32 = 0x7_2F7C;
    pub const NOTES: u32 = 0x7_32D2;
    pub const SIDES: u32 = 0x7_353A;
    pub const VOLUMES: u32 = 0x7_3600;
    /// Which waves are heard, by algorithm.
    pub const HEARD: u32 = 0x7_3728;
    pub const PSG_NOTES: u32 = 0x7_3A64;
    pub const HITS: u32 = 0x7_3B56;
}

/// Places of the memory.
mod at {
    /// How much matters the last order.
    pub const PRIORITY: usize = 0;
    /// It only gets a 0.
    pub const UNUSED: usize = 1;
    /// The music fades: how many steps are left, and how many pictures until the next one.
    pub const FADING: usize = 2;
    pub const FADE_WAIT: usize = 3;
    /// Which tracks go now: 0 for the music, or `HITS`.
    pub const GROUP: usize = 6;
    pub const PAUSED: usize = 7;
    /// The track of the samples goes now.
    pub const IN_SAMPLES: usize = 8;
    pub const ORDER: usize = 9;
    pub const ORDERS: usize = 0xA;
    /// How far are three of the waves of the third voice from its note. The hits have their own.
    pub const SPECIAL: usize = 0x10;
    /// Addresses of the instruments: of the music, of the hits, and of something that this game does not have.
    pub const INSTRUMENTS: usize = 0x14;
    pub const HIT_INSTRUMENTS: usize = 0x18;
    pub const OTHER_INSTRUMENTS: usize = 0x2C;
    pub const OTHER_SPECIAL: usize = 0x30;
    /// Tracks of the music: five of the YM2612, that of the samples, and three of the PSG.
    pub const MUSIC: usize = 0x40;
    pub const SAMPLES: usize = 0x130;
    pub const PSG: usize = 0x160;
    /// Tracks of the hits. The YM2612 has two.
    pub const HITS: usize = 0x1F0;
    /// How much of it goes away when everything stops.
    pub const CLEARED: usize = 0x270;
}

/// Bytes of a track, and its fields.
const TRACK: usize = 0x30;
mod field {
    pub const FLAGS: usize = 0;
    /// Number of the voice in the YM2612, or what goes with every byte for the PSG.
    pub const VOICE: usize = 1;
    pub const LEVEL: usize = 3;
    /// Address of what comes next.
    pub const NEXT: usize = 4;
    pub const HIGHER: usize = 8;
    pub const VOLUME: usize = 9;
    pub const LOUDNESS: usize = 0xA;
    pub const INSTRUMENT: usize = 0xB;
    /// Where the last count of a loop is. They go at the end of the track, and grow down.
    pub const LOOPS: usize = 0xC;
    /// Pictures before the end of a note at which it stops.
    pub const SHORTER: usize = 0xD;
    pub const LEFT: usize = 0xE;
    pub const ADDS: usize = 0xF;
    /// The note, or the sample and the one before it.
    pub const NOTE: usize = 0x10;
    pub const LAST_SAMPLE: usize = 0x11;
    pub const ENVELOPE: usize = 0x12;
    pub const SIDES: usize = 0x14;
    /// Vibrato: pictures until it begins, pictures of each step, how much each step is (a word), and how many there are.
    pub const VIBRATO: usize = 0x16;
    pub const ALGORITHM: usize = 0x1B;
    /// The same four, as they go.
    pub const VIBRATING: usize = 0x1C;
    pub const VIBRATED: usize = 0x22;
    /// How far it is from the note, and what the music changes in that.
    pub const DETUNE_CHANGE: usize = 0x24;
    pub const DETUNE: usize = 0x26;
    /// A register, and the value, that the instrument alone would not have.
    pub const EXTRA: usize = 0x28;
}

/// Bits of the flags of a track.
mod flag {
    /// A hit has its voice.
    pub const COVERED: u8 = 1;
    /// It is silent until the next note.
    pub const RESTS: u8 = 1 << 1;
    /// The waves of the third voice have their own notes. In the PSG, it plays the noise.
    pub const SPECIAL: u8 = 1 << 2;
    pub const VIBRATO: u8 = 1 << 3;
    /// The envelope has ended.
    pub const ENDED: u8 = 1 << 4;
    /// The next note goes with this one.
    pub const TIED: u8 = 1 << 5;
    /// The hit has ended, and the music gets its voice back in the next picture.
    pub const GIVES_BACK: u8 = 1 << 6;
    pub const PLAYS: u8 = 1 << 7;
}

const FIRST_ORDER: u16 = 0x81;
const NO_ORDER: u8 = 0x80;
const FIRST_HIT: u8 = 0xA0;
const FIRST_TALK: u8 = 0xD0;
const FADE: u8 = 0xE0;
/// What the tracks of the hits say in [`at::GROUP`].
const HITS: u8 = 0x80;
/// The sample of silence.
const SILENCE: u8 = 0x85;
/// From here on, a byte of a track is not a note.
const COMMANDS: u8 = 0xF0;
const TIE: u8 = 0xFD;
/// Bytes of an instrument.
const INSTRUMENT: u32 = 25;
const PICTURES_OF_FADE: u8 = 4;
/// The third voice of the YM2612.
const THIRD: u8 = 2;

/// Why a track does not go on.
enum Stop {
    /// It has nothing more to do in this picture.
    Track,
    /// Nor do the ones after it. The program does this, by accident, when the track of the samples ends.
    All,
}

type Step = Result<(), Stop>;

/// The driver.
#[derive(Debug, Clone)]
pub struct Driver {
    /// What it knows, as in `$FFF000`.
    pub memory: [u8; MEMORY],
}

impl Default for Driver {
    fn default() -> Self {
        Self { memory: [0; MEMORY] }
    }
}

/// Everything that a step needs.
struct Playing<'a, C> {
    memory: &'a mut [u8; MEMORY],
    rom: &'a Rom,
    chips: &'a mut C,
    /// Where the track that goes now is.
    track: usize,
    /// Address of what comes next in it.
    next: u32,
}

impl Driver {
    /// Asks for a piece of music, a hit or something else, as `$01069E`: only if it is not there already, and if there
    /// is a place left.
    pub fn order(&mut self, number: u8) {
        let orders = &mut self.memory[at::ORDERS..at::ORDERS + ORDERS];
        if !orders.contains(&number)
            && let Some(free) = orders.iter_mut().find(|order| **order == 0)
        {
            *free = number;
        }
    }

    /// What it does for each picture.
    pub fn advance(&mut self, rom: &Rom, chips: &mut impl Chips) {
        let _ = Playing { memory: &mut self.memory, rom, chips, track: 0, next: 0 }.advance();
    }
}

impl<C: Chips> Playing<'_, C> {
    // What it reads from the ROM. Outside of it there is nothing.
    fn byte(&self, address: u32) -> u8 {
        self.rom.u8(address).unwrap_or(0)
    }

    fn word(&self, address: u32) -> u16 {
        u16::from_be_bytes([self.byte(address), self.byte(address.wrapping_add(1))])
    }

    fn pointer(&self, table: u32, number: u8) -> u32 {
        let at = table + 4 * u32::from(number);
        u32::from(self.word(at)) << 16 | u32::from(self.word(at + 2))
    }

    /// The next byte of the track.
    fn read(&mut self) -> u8 {
        let byte = self.byte(self.next);
        self.next = self.next.wrapping_add(1);
        byte
    }

    // The fields of the track.
    fn get(&self, field: usize) -> u8 {
        self.memory[self.track + field]
    }

    fn put(&mut self, field: usize, value: u8) {
        self.memory[self.track + field] = value;
    }

    fn get_word(&self, field: usize) -> u16 {
        u16::from_be_bytes([self.get(field), self.get(field + 1)])
    }

    fn put_word(&mut self, field: usize, value: u16) {
        self.memory[self.track + field..][..2].copy_from_slice(&value.to_be_bytes());
    }

    fn address(&self, at: usize) -> u32 {
        u32::from_be_bytes(core::array::from_fn(|i| self.memory[at + i]))
    }

    fn put_address(&mut self, at: usize, value: u32) {
        self.memory[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }

    fn has(&self, flag: u8) -> bool {
        self.get(field::FLAGS) & flag != 0
    }

    fn mark(&mut self, flag: u8, on: bool) {
        let flags = self.get(field::FLAGS);
        self.put(field::FLAGS, if on { flags | flag } else { flags & !flag });
    }

    fn is_psg(&self) -> bool {
        self.get(field::VOICE) & 0x80 != 0
    }

    /// Where the track stays until the next note.
    fn keep(&mut self) {
        self.put_address(self.track + field::NEXT, self.next);
    }

    // The chips.
    /// A register of the voice of the track.
    fn own(&mut self, register: u8, value: u8) {
        let voice = self.get(field::VOICE);
        let part = usize::from(voice >> 2 & 1) << 8;
        self.chips.fm(part | usize::from(register.wrapping_add(voice & !4)), value);
    }

    /// The same, unless a hit has the voice.
    fn own_if_free(&mut self, register: u8, value: u8) {
        if !self.has(flag::COVERED) {
            self.own(register, value);
        }
    }

    fn key_off(&mut self) {
        if !self.has(flag::TIED | flag::COVERED) {
            self.chips.fm(0x28, self.get(field::VOICE));
        }
    }

    fn special_mode(&mut self, on: bool) {
        self.chips.fm(0x27, if on { 0x40 } else { 0 });
    }

    /// Stops a voice at once: `$073102`.
    fn silence_voice(&mut self) {
        self.chips.fm(0x28, self.get(field::VOICE));
        (0x40..0x50).step_by(4).for_each(|register| self.own(register, 0x7F));
        (0x80..0x90).step_by(4).for_each(|register| self.own(register, 0x0F));
    }

    fn silence_psg(&mut self) {
        [0x9F, 0xBF, 0xDF, 0xFF].into_iter().for_each(|value| self.chips.psg(value));
    }

    /// `$072F8A`: nothing sounds, and it forgets all but the pause and the like.
    fn stop(&mut self) {
        self.chips.fm(0x2B, 0x80);
        self.special_mode(false);
        for voice in 0..3 {
            self.chips.fm(0xB4 + voice, 0xC0);
            self.chips.fm(0x1B4 + voice, 0xC0);
        }
        self.memory[..at::CLEARED].fill(0);
        for voice in [2, 1, 0] {
            self.chips.fm(0x28, voice);
            self.chips.fm(0x28, voice + 4);
        }
        for (first, value) in [(0x40, 0x7F), (0x80, 0x0F)] {
            for voice in 0..3 {
                for register in (first + voice..first + voice + 16).step_by(4) {
                    self.chips.fm(register, value);
                    self.chips.fm(0x100 + register, value);
                }
            }
        }
        self.silence_psg();
    }

    fn advance(mut self) -> Step {
        let paused = self.memory[at::PAUSED];
        if paused & 0x80 != 0 {
            self.memory[at::PAUSED] = 0;
            return Ok(());
        }
        if paused != 0 {
            for voice in [2, 1, 0] {
                self.chips.fm(0x28, voice);
                self.chips.fm(0x28, voice + 4);
            }
            self.silence_psg();
        }
        if self.memory[at::FADING] == 0 {
            self.take_order();
        }
        self.fade();
        if self.memory[at::PAUSED] == 0 {
            self.memory[at::GROUP] = 0;
            for number in 0..5 {
                self.visit(at::MUSIC + number * TRACK, Self::advance_voice)?;
            }
            self.visit(at::SAMPLES, Self::advance_samples)?;
            for number in 0..3 {
                self.visit(at::PSG + number * TRACK, Self::advance_psg)?;
            }
        }
        self.memory[at::GROUP] = HITS;
        for number in 0..2 {
            self.visit(at::HITS + number * TRACK, Self::advance_voice)?;
        }
        // The program looks at two hits of the PSG and one more track, which nothing starts in this game.
        self.memory[at::GROUP] = 1;
        Ok(())
    }

    fn visit(&mut self, track: usize, advance: fn(&mut Self) -> Step) -> Step {
        self.track = track;
        self.next = self.address(track + field::NEXT);
        if self.has(flag::PLAYS)
            && let Err(Stop::All) = advance(self)
        {
            return Err(Stop::All);
        }
        Ok(())
    }

    // The orders.

    /// `$072D08`: of the orders that wait, only the last one of those that matter as much as what sounds.
    fn take_order(&mut self) {
        let mut broken = false;
        for i in 0..ORDERS {
            let order = core::mem::take(&mut self.memory[at::ORDERS + i]);
            if order & 0x80 == 0 {
                continue;
            }
            // In the program, an 0x80 spoils the ones after it.
            let Some(number) = u16::from(order).checked_sub(FIRST_ORDER).filter(|_| !broken) else {
                broken = true;
                continue;
            };
            let priority = self.byte(data::PRIORITIES + u32::from(number));
            if priority >= self.memory[at::PRIORITY] {
                self.memory[at::PRIORITY] = priority;
                self.memory[at::ORDER] = order;
            }
        }
        if self.memory[at::PRIORITY] & 0x80 != 0 {
            self.memory[at::PRIORITY] = 0;
        }
        match self.memory[at::ORDER] {
            ..NO_ORDER => self.stop(),
            NO_ORDER => {}
            order @ ..FIRST_HIT => {
                self.stop();
                self.start_music(order - FIRST_ORDER as u8);
            }
            order @ ..FIRST_TALK => self.start_hit(order - FIRST_HIT),
            order @ ..FADE => {
                self.chips.sample(order.wrapping_add(0xB6));
                self.memory[at::PRIORITY] = 0;
            }
            // Until it ends, it does not look at the orders again.
            FADE => {
                self.memory[at::FADING] = 0x10;
                self.memory[at::FADE_WAIT] = PICTURES_OF_FADE;
                self.memory[at::SAMPLES] = 0;
                (0..3).for_each(|number| self.memory[at::PSG + number * TRACK] = 0);
                return self.silence_psg();
            }
            // It should stop the hits, but it writes all over the memory. The game never asks for it.
            0xE2 => {}
            0xE1 | 0xE3 => return self.stop(),
            _ => self.stop(),
        }
        self.memory[at::ORDER] = NO_ORDER;
    }

    fn start_music(&mut self, number: u8) {
        let music = self.pointer(data::MUSIC, number);
        self.put_address(at::INSTRUMENTS, music + u32::from(self.word(music)));
        let [voices, psg] = [2, 3].map(|i| self.byte(music + i));
        let mut list = music + 4;
        let mut voice = 0;
        for i in 0..usize::from(voices) {
            self.track = at::MUSIC + i * TRACK;
            voice += self.byte(data::VOICES + i as u32);
            let level = self.byte(list + 2);
            self.memory[self.track..][..4].copy_from_slice(&[flag::PLAYS, voice, 1, level]);
            self.start_track(music + u32::from(self.word(list)));
            self.put(field::SIDES, 0xC0);
            list += 3;
        }
        for i in 0..psg {
            self.track += TRACK;
            let level = self.byte(list + 2);
            self.memory[self.track..][..4].copy_from_slice(&[
                flag::PLAYS,
                0xC0 - 0x20 * i,
                1,
                level,
            ]);
            self.start_track(music + u32::from(self.word(list)));
            self.put(field::INSTRUMENT, self.byte(list + 3));
            list += 4;
        }
    }

    fn start_track(&mut self, address: u32) {
        self.put_address(self.track + field::NEXT, address);
        self.put(field::LEFT, 1);
        self.put(field::LOOPS, TRACK as u8);
    }

    fn start_hit(&mut self, number: u8) {
        self.special_mode(false);
        let hit = self.pointer(data::HITS, number);
        let near = |word: u16| hit.wrapping_add_signed(i32::from(word as i16));
        self.put_address(at::HIT_INSTRUMENTS, near(self.word(hit)));
        let voice = self.byte(hit + 3);
        let Some((music, own)) = tracks_of(voice) else { return };
        self.memory[music] |= flag::COVERED;
        self.track = own;
        self.memory[own..own + TRACK].fill(0);
        let level = self.byte(hit + 2);
        self.memory[own..own + 4].copy_from_slice(&[flag::PLAYS, voice, 1, level]);
        self.start_track(near(self.word(hit + 4)));
        self.put(field::SIDES, 0xC0);
        self.track = music;
        self.silence_voice();
    }

    fn fade(&mut self) {
        if self.memory[at::FADING] == 0 {
            return;
        }
        if self.memory[at::FADE_WAIT] != 0 {
            self.memory[at::FADE_WAIT] -= 1;
            return;
        }
        self.memory[at::FADING] -= 1;
        if self.memory[at::FADING] == 0 {
            return self.stop();
        }
        self.memory[at::FADE_WAIT] = PICTURES_OF_FADE;
        for number in 0..5 {
            self.track = at::MUSIC + number * TRACK;
            self.put(field::VOLUME, self.get(field::VOLUME).wrapping_add(1));
            self.set_volume();
        }
    }

    // The voices of the YM2612.

    fn advance_voice(&mut self) -> Step {
        if self.has(flag::GIVES_BACK) {
            self.give_back();
            return Ok(());
        }
        let left = self.get(field::LEFT).wrapping_sub(1);
        self.put(field::LEFT, left);
        if left == 0 {
            if self.byte(self.next) != TIE && !self.has(flag::TIED) {
                self.mark(flag::RESTS, false);
            }
            self.mark(flag::TIED, false);
            self.memory[at::IN_SAMPLES] = 0;
            self.next_note()?;
            if !self.has(flag::RESTS | flag::TIED | flag::COVERED) {
                self.chips.fm(0x28, self.get(field::VOICE) | 0xF0);
            }
        } else if self.has(flag::RESTS) {
            self.mark(flag::TIED, false);
            self.key_off();
        } else if self.is_cut() {
            self.key_off();
        } else if self.vibrate() {
            self.set_note(self.get_word(field::VIBRATED));
        }
        Ok(())
    }

    /// The note ends before its time.
    fn is_cut(&self) -> bool {
        self.byte(self.next) != TIE && self.get(field::LEFT) == self.get(field::SHORTER)
    }

    fn next_note(&mut self) -> Step {
        let time = self.read_commands()?;
        self.key_off();
        self.begin_time(time)?;
        if time & 0x80 != 0 {
            self.mark(flag::RESTS, true);
            self.end_note();
            return Ok(());
        }
        let note = self.read();
        let frequency =
            self.word(data::NOTES + 2 * u32::from(note & 15)) | u16::from(note & 0x70) << 7;
        if self.has(flag::TIED) && frequency == self.get_word(field::NOTE) {
            self.keep();
            return Ok(());
        }
        self.put_word(field::NOTE, frequency);
        self.keep();
        self.begin_vibrato();
        let tied = self.has(flag::VIBRATO) && self.has(flag::TIED);
        self.set_note(if tied { self.get_word(field::VIBRATED) } else { 0 });
        Ok(())
    }

    /// Does what the track says until a note comes, and returns how long it is.
    fn read_commands(&mut self) -> Result<u8, Stop> {
        loop {
            let byte = self.read();
            if byte < COMMANDS {
                return Ok(byte);
            }
            self.command(byte);
        }
    }

    fn begin_time(&mut self, time: u8) -> Step {
        self.put(field::LEFT, time & 0x7F);
        if time == 0 {
            return Err(self.end());
        }
        Ok(())
    }

    fn end_note(&mut self) {
        self.keep();
        if !self.has(flag::TIED) {
            self.begin_vibrato();
        }
    }

    fn begin_vibrato(&mut self) {
        if self.has(flag::VIBRATO) {
            self.copy_vibrato(4);
            self.put(field::VIBRATING + 4, self.get(field::VIBRATO + 4) >> 1);
            self.put_word(field::VIBRATED, 0);
        }
    }

    fn copy_vibrato(&mut self, count: usize) {
        let from = self.track + field::VIBRATO;
        self.memory.copy_within(from..from + count, self.track + field::VIBRATING);
    }

    /// Moves the vibrato. Says whether the note changes.
    fn vibrate(&mut self) -> bool {
        let [wait, pictures, size, steps] = [0, 1, 2, 4].map(|i| field::VIBRATING + i);
        if !self.has(flag::VIBRATO) {
            return false;
        }
        if self.get(wait) != 0 {
            self.put(wait, self.get(wait) - 1);
            return false;
        }
        self.put(pictures, self.get(pictures).wrapping_sub(1));
        if self.get(pictures) != 0 {
            return false;
        }
        self.put(pictures, self.get(field::VIBRATO + 1));
        if self.get(steps) != 0 {
            self.put(steps, self.get(steps) - 1);
        } else {
            self.put(steps, self.get(field::VIBRATO + 4));
            self.put_word(size, self.get_word(size).wrapping_neg());
        }
        let now = self.get_word(field::VIBRATED).wrapping_add(self.get_word(size));
        self.put_word(field::VIBRATED, now);
        true
    }

    fn set_note(&mut self, change: u16) {
        let note = self
            .get_word(field::NOTE)
            .wrapping_add(change)
            .wrapping_add(self.get_word(field::DETUNE));
        if self.has(flag::COVERED) {
        } else if !self.has(flag::SPECIAL) {
            let [high, low] = note.to_be_bytes();
            self.own(0xA4, high);
            self.own(0xA0, low);
        } else if self.get(field::VOICE) == THIRD {
            for i in 0..4 {
                let own = note.wrapping_add(self.memory[self.special_notes() + i].into());
                let register = usize::from(self.byte(data::SPECIAL_NOTES + i as u32));
                let [high, low] = own.to_be_bytes();
                self.chips.fm(register, high);
                self.chips.fm(register - 4, low);
            }
        }
    }

    fn special_notes(&self) -> usize {
        if self.memory[at::GROUP] == 0 { at::SPECIAL } else { at::OTHER_SPECIAL }
    }

    /// `$073662`: which instruments go with these tracks.
    fn instruments(&self) -> u32 {
        self.address(match self.memory[at::GROUP] {
            0 => at::INSTRUMENTS,
            HITS.. => at::HIT_INSTRUMENTS,
            _ => at::OTHER_INSTRUMENTS,
        })
    }

    /// `$07367E`: gives the voice its instrument, of a list of them.
    fn set_instrument(&mut self, list: u32) {
        let number = (self.get(field::INSTRUMENT) as i8).max(0).unsigned_abs();
        let instrument = list.wrapping_add(INSTRUMENT * u32::from(number));
        if self.has(flag::COVERED) || !self.has(flag::PLAYS) {
            return;
        }
        for i in 0..24 {
            self.own(0x30 + 4 * i, self.byte(instrument.wrapping_add(i.into())));
        }
        let algorithm = self.byte(instrument.wrapping_add(24));
        self.put(field::ALGORITHM, algorithm);
        self.own(0xB0, algorithm);
        self.own(0xB4, self.get(field::SIDES));
        self.set_volume();
    }

    /// `$0736DA`: the volume of the waves that are heard.
    fn set_volume(&mut self) {
        let heard = self.heard();
        let volume = self.get(field::VOLUME).wrapping_add(self.get(field::LEVEL));
        for i in 0..4 {
            if heard >> i & 1 != 0 {
                self.own_if_free(0x40 + 4 * i, volume);
            }
        }
        if self.memory[at::GROUP] == 0 && self.get(field::EXTRA) != 0 {
            self.set_extra(self.get(field::EXTRA), self.get(field::EXTRA + 1));
        }
    }

    /// Which waves of the instrument are heard, a bit for each one.
    fn heard(&self) -> u8 {
        self.byte(data::HEARD + u32::from(self.get(field::ALGORITHM) & 7))
    }

    /// `$07354A`: changes one register. If it is the volume of a wave that is heard, with that of the track.
    fn set_extra(&mut self, register: u8, value: u8) {
        let register = register.wrapping_sub(self.get(field::VOICE) & 3);
        let heard = register & 0xF0 == 0x40 && self.heard() >> (register >> 2 & 3) & 1 != 0;
        self.own_if_free(
            register,
            if heard { value.wrapping_add(self.get(field::LEVEL)) } else { value },
        );
    }

    /// `$073762`: the music gets back the voice that the hit had.
    fn give_back(&mut self) {
        self.mark(flag::GIVES_BACK | flag::PLAYS, false);
        self.memory[at::PRIORITY] = 0;
        self.memory[at::UNUSED] = 0;
        self.memory[at::GROUP] = 0;
        let hit = self.track;
        if let Some((music, _)) = tracks_of(self.get(field::VOICE)) {
            self.track = music;
            self.mark(flag::COVERED, false);
            self.mark(flag::RESTS, true);
            self.set_instrument(self.address(at::INSTRUMENTS));
            if self.get(field::VOICE) == THIRD {
                self.special_mode(self.has(flag::SPECIAL));
            }
        }
        self.track = hit;
    }

    /// The track has ended.
    fn end(&mut self) -> Stop {
        let samples = self.memory[at::IN_SAMPLES] & 0x80 != 0;
        if self.is_psg() {
            self.silence_psg();
        } else if !samples {
            self.silence_voice();
        }
        if self.memory[at::GROUP] == 0 || samples && !self.is_psg() {
            self.mark(flag::PLAYS, false);
        } else {
            self.mark(flag::GIVES_BACK, true);
        }
        if self.track == at::SAMPLES { Stop::All } else { Stop::Track }
    }

    // The samples.

    fn advance_samples(&mut self) -> Step {
        let left = self.get(field::LEFT).wrapping_sub(1);
        self.put(field::LEFT, left);
        if left != 0 {
            if left == self.get(field::SHORTER) {
                self.rest();
                self.play_sample();
            }
            self.keep();
            return Ok(());
        }
        self.memory[at::IN_SAMPLES] = 0x80;
        if self.chips.is_talking() {
            self.mark(flag::COVERED, true);
        }
        if self.has(flag::RESTS) {
            self.put(field::NOTE, self.get(field::LAST_SAMPLE));
            self.mark(flag::RESTS, false);
        }
        let time = self.read_commands()?;
        self.begin_time(time)?;
        if time & 0x80 != 0 {
            self.rest();
        } else {
            // It is there for nothing: the command before it has the number.
            self.read();
        }
        self.play_sample();
        Ok(())
    }

    fn rest(&mut self) {
        self.put(field::LAST_SAMPLE, self.get(field::NOTE));
        self.put(field::NOTE, SILENCE);
        self.mark(flag::RESTS, true);
    }

    fn play_sample(&mut self) {
        if !self.chips.is_talking() {
            self.chips.sample(self.get(field::NOTE));
            self.mark(flag::COVERED, false);
        }
        self.end_note();
    }

    // The PSG.

    fn advance_psg(&mut self) -> Step {
        let left = self.get(field::LEFT).wrapping_sub(1);
        self.put(field::LEFT, left);
        if left == 0 {
            self.mark(flag::TIED, false);
            self.next_psg_note()?;
            self.set_psg_volume();
        } else if self.has(flag::RESTS) {
        } else if self.is_cut() {
            self.silence_own_psg();
        } else {
            if !self.has(flag::ENDED) {
                self.set_psg_volume();
            }
            if self.vibrate() {
                self.set_psg_note(self.get_word(field::VIBRATED));
            }
        }
        Ok(())
    }

    fn next_psg_note(&mut self) -> Step {
        self.mark(flag::RESTS | flag::ENDED, false);
        let time = self.read_commands()?;
        self.begin_time(time)?;
        if time & 0x80 != 0 {
            self.mark(flag::RESTS, true);
            self.silence_own_psg();
            self.end_note();
            return Ok(());
        }
        let note = self.read();
        self.put(field::SIDES, note);
        let note = u32::from(note.wrapping_add(self.get(field::HIGHER)));
        let period = self.word(data::PSG_NOTES + 2 * ((note >> 4) * 12 + (note & 15)));
        self.put(field::ENVELOPE, 0);
        if self.has(flag::TIED) && period == self.get_word(field::NOTE) {
            self.keep();
            return Ok(());
        }
        self.put_word(field::NOTE, period);
        self.end_note();
        if !self.has(flag::SPECIAL | flag::RESTS) {
            let tied = self.has(flag::VIBRATO) && self.has(flag::TIED);
            self.set_psg_note(if tied { self.get_word(field::VIBRATED) } else { 0 });
        }
        Ok(())
    }

    fn set_psg_note(&mut self, change: u16) {
        let sixteenth = |value: u16| (value as i16 >> 4) as u16;
        let period = self
            .get_word(field::NOTE)
            .wrapping_add(sixteenth(change))
            .wrapping_add(sixteenth(self.get_word(field::DETUNE)));
        self.chips.psg(self.get(field::VOICE) | period as u8 & 15);
        self.chips.psg((period >> 4) as u8);
    }

    fn silence_own_psg(&mut self) {
        self.mark(flag::ENDED, true);
        self.chips.psg(self.get(field::VOICE).wrapping_add(0x1F));
        if self.has(flag::SPECIAL) {
            self.chips.psg(0xFF);
        }
    }

    /// `$0739B6`: the volume, with the next step of the envelope.
    fn set_psg_volume(&mut self) {
        const MOST: u8 = 15;
        let mut volume = self.get(field::VOLUME);
        if let Some(number) = self.get(field::INSTRUMENT).checked_sub(1) {
            let envelope = self.pointer(data::ENVELOPES, number);
            let step = loop {
                let at = self.get(field::ENVELOPE);
                self.put(field::ENVELOPE, at.wrapping_add(1));
                match self.byte(envelope + u32::from(at)) {
                    0x80 => self.put(field::ENVELOPE, 0),
                    0x81 => return self.mark(flag::ENDED, true),
                    0x83 => return self.silence_own_psg(),
                    step => break step,
                }
            };
            volume = volume.wrapping_add(step);
            if volume.wrapping_sub(MOST) & 0x80 == 0 {
                volume = MOST;
            }
        }
        if self.has(flag::ENDED) {
        } else if self.has(flag::SPECIAL) {
            self.chips.psg(volume | 0xF0);
        } else {
            self.chips.psg((volume | self.get(field::VOICE)).wrapping_add(0x10));
        }
    }

    // What a track can say besides notes.

    fn command(&mut self, command: u8) {
        match (command, self.is_psg()) {
            (0xF0, false) => {
                let number = self.read();
                if self.memory[at::IN_SAMPLES] & 0x80 != 0 {
                    return self.put(field::NOTE, number | 0x80);
                }
                self.put(field::INSTRUMENT, number);
                if self.has(flag::COVERED) {
                    return;
                }
                self.put_word(field::EXTRA, 0);
                if self.get(field::VOICE) == THIRD && !self.has(flag::SPECIAL) {
                    self.special_mode(false);
                }
                self.set_instrument(self.instruments());
            }
            (0xF0, true) => {
                let loudness = self.read();
                self.put(field::LOUDNESS, loudness);
            }
            (0xF1 | 0xFB, false) => {
                let mut loudness = self.read();
                if self.memory[at::FADING] != 0 || self.memory[at::IN_SAMPLES] & 0x80 != 0 {
                    return;
                }
                if command == 0xFB {
                    loudness = loudness.wrapping_add(self.get(field::LOUDNESS));
                }
                self.put(field::LOUDNESS, loudness);
                let volume = self.byte(data::VOLUMES.wrapping_add_signed((loudness as i8).into()));
                self.put(field::VOLUME, volume);
                self.set_volume();
            }
            (0xF1, true) => {
                let loudness = self.read();
                let volume = (loudness.wrapping_neg() & 15).wrapping_add(self.get(field::LEVEL));
                self.put(field::VOLUME, volume);
            }
            (0xF2, _) => {
                for field in [field::DETUNE_CHANGE + 1, field::DETUNE_CHANGE, field::ADDS] {
                    let value = self.read();
                    self.put(field, value);
                }
                let before =
                    if self.get(field::ADDS) == 0 { 0 } else { self.get_word(field::DETUNE) };
                let change = self.get_word(field::DETUNE_CHANGE);
                self.put_word(field::DETUNE, before.wrapping_add(change));
            }
            (0xF3, _) => {
                let pictures = self.read();
                self.put(field::SHORTER, pictures);
            }
            (0xF4, _) => self.command_vibrato(),
            (0xF5, _) => {
                // The count is somewhere else in the track.
                let at = self.next;
                let far = self.read_offset();
                self.put(field::LOOPS, self.get(field::LOOPS).wrapping_sub(1));
                self.put(self.loop_count(), self.byte(at.wrapping_add(far)));
            }
            (0xF6, _) => {
                let count = self.loop_count();
                self.put(count, self.get(count).wrapping_sub(1));
                self.next = self.next.wrapping_add(2);
                if self.get(count) == 0 {
                    self.put(field::LOOPS, self.get(field::LOOPS).wrapping_add(1));
                    self.next = self.next.wrapping_add(2);
                } else {
                    let at = self.next;
                    self.next = at.wrapping_sub(self.read_offset());
                }
            }
            (0xF7, false) => {
                let notes = core::array::from_fn::<_, 4, _>(|_| self.read());
                let at = self.special_notes();
                self.memory[at..at + 4].copy_from_slice(&notes);
                if notes != [0; 4] && !self.has(flag::COVERED) {
                    self.mark(flag::SPECIAL, true);
                    self.special_mode(true);
                }
            }
            (0xF7, true) => {
                self.read();
                self.mark(flag::SPECIAL, true);
                self.put(field::VOICE, 0xC0);
                // The noise goes at the speed of the third voice, which is silent.
                [0xDF, 0xE7, 0xC0, 0].into_iter().for_each(|value| self.chips.psg(value));
            }
            (0xF8, false) => {
                let sides = self.read();
                let sides =
                    self.byte(data::SIDES + u32::from(sides)) | self.get(field::SIDES) & 0x3F;
                self.put(field::SIDES, sides);
                self.own_if_free(0xB4, sides);
            }
            (0xF8, true) => {
                self.read();
            }
            (0xF9, false) => {
                self.memory[at::PAUSED] = if self.memory[at::PAUSED] == 0 { 1 } else { 0x80 };
            }
            (0xF9 | 0xFA, true) => {
                let number = self.read();
                self.put(field::INSTRUMENT, number);
            }
            (0xFA, false) => {
                let [register, value] = [self.read(), self.read()];
                self.put(field::EXTRA, register);
                self.put(field::EXTRA + 1, value);
                self.set_extra(register, value);
            }
            (0xFB, true) => {
                let change = self.read();
                self.put(field::VOLUME, self.get(field::VOLUME).wrapping_sub(change));
            }
            (0xFC, false) => {
                let speed = self.read();
                self.chips.fm(0x22, speed | 8);
                let depths = self.read() | self.read() << 4;
                let sides = self.get(field::SIDES) & 0xC0 | depths;
                self.put(field::SIDES, sides);
                self.own_if_free(0xB4, sides);
            }
            (0xFD, _) => self.mark(flag::TIED, true),
            (0xFE, _) => {
                if self.get(self.loop_count()) == 1 {
                    self.put(field::LOOPS, self.get(field::LOOPS).wrapping_add(1));
                    let far = self.read_offset();
                    self.next = self.next.wrapping_add(far);
                    self.mark(flag::TIED, false);
                }
                self.next = self.next.wrapping_add(2);
            }
            (0xFF, _) => {
                let high = self.read();
                let far = i16::from_be_bytes([high, self.byte(self.next)]);
                self.next = self.next.wrapping_add_signed(far.into());
                if !self.is_psg() {
                    self.mark(flag::VIBRATO | flag::TIED, false);
                }
                self.put(field::SIDES, 0xC0);
            }
            // The program never comes out of this one, so no track has it.
            _ => {}
        }
    }

    fn command_vibrato(&mut self) {
        let what = self.read();
        let [wait, pictures, high, low, steps] = [0, 1, 2, 3, 4].map(|i| field::VIBRATO + i);
        let begins = |track: &mut Self| track.put(field::VIBRATING + 4, track.get(steps) >> 1);
        let mut read = |fields: &[usize]| {
            for field in fields {
                let value = self.read();
                self.put(*field, value);
            }
        };
        match what {
            0 => {
                read(&[wait, pictures, low, high, steps]);
                self.mark(flag::VIBRATO, true);
                self.begin_vibrato();
            }
            1 | 2 => self.mark(flag::VIBRATO, what == 2),
            3 => {
                read(&[wait]);
                self.put(field::VIBRATING, self.get(wait));
            }
            4 => {
                read(&[pictures]);
                self.put(field::VIBRATING + 1, self.get(pictures));
            }
            5 => {
                read(&[low, high]);
                self.put_word(field::VIBRATING + 2, self.get_word(high));
            }
            6 => {
                read(&[steps]);
                begins(self);
            }
            _ => {}
        }
    }

    /// Where the count of the last loop is. A piece of music (`$89`) ends one more than it begins, and changes the flags of
    /// the next track.
    fn loop_count(&self) -> usize {
        usize::from(self.get(field::LOOPS)).min(MEMORY - 1 - self.track)
    }

    /// A word with the low byte first.
    fn read_offset(&mut self) -> u32 {
        u16::from_le_bytes([self.read(), self.read()]).into()
    }
}

/// The tracks of the music and of the hits for a voice of the YM2612. This game only has hits for these voices.
fn tracks_of(voice: u8) -> Option<(usize, usize)> {
    let track = |number: usize| at::MUSIC + number * TRACK;
    Some(match voice {
        2 => (track(2), at::HITS),
        4 => (track(3), at::HITS + TRACK),
        5 => (track(4), at::HITS + TRACK),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rom::tests::made_up;
    use alloc::{vec, vec::Vec};

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Write {
        Fm(usize, u8),
        Psg(u8),
        Sample(u8),
    }
    use Write::{Fm, Psg, Sample};

    #[derive(Default)]
    struct Made {
        writes: Vec<Write>,
        talks: bool,
    }

    impl Chips for Made {
        fn fm(&mut self, register: usize, value: u8) {
            self.writes.push(Fm(register, value));
        }
        fn psg(&mut self, value: u8) {
            self.writes.push(Psg(value));
        }
        fn sample(&mut self, number: u8) {
            self.writes.push(Sample(number));
        }
        fn is_talking(&mut self) -> bool {
            self.talks
        }
    }

    const MUSIC: u32 = 0x1000;
    const HIT: u32 = 0x2000;
    const MUSIC_ORDER: u8 = 0x81;
    const HIT_ORDER: u8 = 0xA0;
    const NOTE: u16 = 0x0123;

    /// A ROM with one piece of music, with a track in voice 0, that of the samples, and one of the PSG; and one hit, in
    /// voice 2 of the second half.
    fn rom(voice: &[u8], samples: &[u8], psg: &[u8], hit: &[u8]) -> Rom {
        let mut data = vec![0; 0x7_4000];
        let mut put = |at: u32, bytes: &[u8]| {
            data[at as usize..][..bytes.len()].copy_from_slice(bytes);
        };
        put(data::PRIORITIES, &[0x80]);
        put(data::PRIORITIES + 0x1F, &[0x40]);
        put(data::MUSIC, &MUSIC.to_be_bytes());
        put(data::HITS, &HIT.to_be_bytes());
        put(data::NOTES + 2, &NOTE.to_be_bytes());
        put(data::PSG_NOTES + 2, &[0x02, 0x34]);
        put(data::HEARD, &[0b1000]);
        // The voices 1, 2, 4 and 5 rest for a long time, and so does what is not given.
        put(data::VOICES, &[0, 1, 1, 2, 1]);
        for at in [0x100, 0x200, 0x300, 0x3F0] {
            put(MUSIC + at, &[0xEF]);
        }
        put(MUSIC, &[1, 0, 6, 1]);
        for (i, at) in [0x100, 0x3F0, 0x3F0, 0x3F0, 0x3F0, 0x200, 0x300].into_iter().enumerate() {
            put(MUSIC + 4 + 3 * i as u32, &u16::to_be_bytes(at));
        }
        put(MUSIC + 0x100, voice);
        put(MUSIC + 0x200, samples);
        put(MUSIC + 0x300, psg);
        put(HIT, &[1, 0, 5, 5, 0, 0x10]);
        put(HIT + 0x10, hit);
        made_up(&data)
    }

    fn turn(driver: &mut Driver, rom: &Rom) -> Vec<Write> {
        let mut made = Made::default();
        driver.advance(rom, &mut made);
        // Without the voices that rest.
        made.writes.retain(|write| !matches!(write, Fm(0x28, 1..=5)));
        made.writes
    }

    /// Starts something, and returns what each turn writes.
    fn play(rom: &Rom, order: u8, turns: usize) -> Vec<Vec<Write>> {
        let mut driver = Driver::default();
        driver.memory[at::ORDER] = NO_ORDER;
        driver.order(order);
        (0..turns).map(|_| turn(&mut driver, rom)).collect()
    }

    fn of_the_psg(turns: &[Vec<Write>], psg: bool) -> Vec<Vec<Write>> {
        let chosen = |write: &&Write| matches!(write, Psg(_)) == psg && !matches!(write, Sample(_));
        turns.iter().map(|turn| turn.iter().filter(chosen).copied().collect()).collect()
    }

    const KEY_ON: Write = Fm(0x28, 0xF0);
    const KEY_OFF: Write = Fm(0x28, 0);

    #[test]
    fn takes_three_different_orders() {
        let mut driver = Driver::default();
        for order in [0x81, 0x81, 0xA0, 0xA1, 0xA2] {
            driver.order(order);
        }
        assert_eq!(driver.memory[at::ORDERS..][..ORDERS], [0x81, 0xA0, 0xA1]);
    }

    #[test]
    fn a_note_begins_and_ends() {
        // Two pictures of the first note, of the third octave; one of silence; and the end.
        let turns = play(&rom(&[2, 0x31, 0x81, 0], &[], &[], &[]), MUSIC_ORDER, 5);
        let turns = of_the_psg(&turns, false);
        let [high, low] = (NOTE | 3 << 11).to_be_bytes();
        assert!(turns[0].ends_with(&[KEY_OFF, Fm(0xA4, high), Fm(0xA0, low), KEY_ON]), "{turns:?}");
        assert_eq!(turns[1], []);
        assert_eq!(turns[2], [KEY_OFF]);
        assert_eq!(turns[3][0], KEY_OFF);
        assert!(turns[3].contains(&Fm(0x4C, 0x7F)));
        assert_eq!(turns[4], []);
    }

    #[test]
    fn a_tie_does_not_play_the_note_again() {
        let turns = play(&rom(&[1, 0x31, TIE, 1, 0x31, 1, 0x31, 0], &[], &[], &[]), MUSIC_ORDER, 3);
        assert_eq!(turns[1], []);
        assert!(turns[2].starts_with(&[KEY_OFF]) && turns[2].ends_with(&[KEY_ON]));
    }

    #[test]
    fn a_part_is_repeated() {
        // The number of times is 3 bytes after the command. The loop goes back to the note.
        let track = [0xF5, 0, 2, 3, 1, 0x31, 0xF6, 0, 0, 0, 4 + 2, 0];
        let turns = play(&rom(&track, &[], &[], &[]), MUSIC_ORDER, 6);
        let notes = turns.iter().filter(|turn| turn.contains(&KEY_ON)).count();
        assert_eq!(notes, usize::from(track[2]), "{turns:?}");
    }

    #[test]
    fn a_hit_takes_the_voice_and_gives_it_back() {
        // The music is only in voice 0, so what the hit takes there is in another one.
        let rom = rom(&[0x7F, 0x31, 0], &[], &[], &[2, 0x31, 0]);
        let mut driver = Driver::default();
        driver.order(MUSIC_ORDER);
        turn(&mut driver, &rom);
        driver.order(HIT_ORDER);
        let first = turn(&mut driver, &rom);
        let (music, own) = tracks_of(5).unwrap();
        assert!(first.contains(&Fm(0x28, 0xF5)), "{first:?}");
        assert_ne!(driver.memory[music] & flag::COVERED, 0);
        assert_eq!(driver.memory[at::PRIORITY], 0x40);
        turn(&mut driver, &rom);
        turn(&mut driver, &rom);
        assert_ne!(driver.memory[own] & flag::GIVES_BACK, 0);
        turn(&mut driver, &rom);
        assert_eq!(driver.memory[own] & flag::PLAYS, 0);
        assert_eq!(driver.memory[music] & flag::COVERED, 0);
        assert_eq!(driver.memory[at::PRIORITY], 0);
    }

    #[test]
    fn the_music_does_not_cut_a_shout() {
        let rom = rom(&[0x7F, 0x31, 0], &[0xF0, 2, 1, 0, 1, 0, 0x7F, 0, 0], &[], &[]);
        let mut driver = Driver::default();
        driver.order(MUSIC_ORDER);
        assert!(turn(&mut driver, &rom).contains(&Sample(0x82)));
        let mut made = Made { talks: true, ..Default::default() };
        driver.advance(&rom, &mut made);
        assert!(!made.writes.contains(&Sample(0x82)));
        assert_eq!(turn(&mut driver, &rom), [Sample(0x82)]);
    }

    #[test]
    fn the_shouts_go_to_the_z80() {
        let turns = play(&rom(&[], &[], &[], &[]), 0xD0, 2);
        assert_eq!(turns, [vec![Sample(0x86)], vec![]]);
    }

    #[test]
    fn a_note_of_the_psg() {
        let turns = of_the_psg(&play(&rom(&[], &[], &[2, 1, 0], &[]), MUSIC_ORDER, 3), true);
        // The period 0x234 in the third voice, and all the volume.
        assert!(turns[0].ends_with(&[Psg(0xC4), Psg(0x23), Psg(0xD0)]), "{:?}", turns[0]);
        assert_eq!(turns[1], [Psg(0xD0)]);
        assert_eq!(turns[2], [0x9F, 0xBF, 0xDF, 0xFF].map(Psg));
    }

    #[test]
    fn the_music_fades_and_stops() {
        let rom = rom(&[0x7F, 0x31, 0x7F, 0x31, 0], &[], &[], &[]);
        let mut driver = Driver::default();
        driver.order(MUSIC_ORDER);
        turn(&mut driver, &rom);
        driver.order(FADE);
        let turns: Vec<_> = (0..90).map(|_| turn(&mut driver, &rom)).collect();
        let volumes: Vec<u8> = turns
            .iter()
            .flatten()
            .filter_map(|write| if let Fm(0x4C, value) = write { Some(*value) } else { None })
            .collect();
        assert_eq!(volumes[..15], core::array::from_fn::<_, 15, _>(|i| i as u8 + 1));
        // It stops, and it does it again because it forgets that there was no order.
        assert_eq!(volumes[15..], [0x7F; 2]);
        assert_eq!(driver.memory[at::MUSIC], 0);
    }
}
