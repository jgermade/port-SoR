//! The other sound chip of the console, the PSG, which is inside the video chip: three square waves and noise.
//! It is an SN76489 with the noise of Sega.

/// Clocks of the console for each step of the counters.
pub const STEP_CLOCKS: u32 = 240;
/// Volume of a wave, by its attenuation: 2 dB each, and the last one is silent. A sine wave of the YM2612 with all its
/// volume is some three times louder.
const VOLUMES: [i32; 16] =
    [1200, 953, 757, 601, 478, 379, 301, 239, 190, 151, 120, 95, 76, 60, 48, 0];
/// The voice of the noise.
const NOISE: usize = 3;

/// The chip.
#[derive(Debug, Clone)]
pub struct Psg {
    /// Steps between two changes of each voice; for the noise, its register.
    periods: [u16; 4],
    attenuations: [u8; 4],
    left: [u16; 4],
    high: [bool; 4],
    /// The one that moves the noise.
    noise_clock: bool,
    noise: u16,
    /// The voice that the next byte without a number changes, and whether it is its volume.
    chosen: (usize, bool),
}

impl Default for Psg {
    fn default() -> Self {
        Self {
            periods: [0; 4],
            attenuations: [15; 4],
            left: [0; 4],
            high: [true; 4],
            noise_clock: false,
            noise: 0x8000,
            chosen: (0, false),
        }
    }
}

impl Psg {
    /// Sends it a byte.
    pub fn write(&mut self, value: u8) {
        let first = value & 0x80 != 0;
        if first {
            self.chosen = (usize::from(value >> 5 & 3), value & 0x10 != 0);
        }
        let (voice, volume) = self.chosen;
        if volume {
            self.attenuations[voice] = value & 15;
        } else if voice == NOISE {
            self.periods[NOISE] = u16::from(value & 7);
            self.noise = 0x8000;
        } else if first {
            self.periods[voice] = self.periods[voice] & 0x3F0 | u16::from(value & 15);
        } else {
            self.periods[voice] = self.periods[voice] & 15 | u16::from(value & 0x3F) << 4;
        }
    }

    /// Lets [`STEP_CLOCKS`] go by, and returns the sum of the voices.
    pub fn step(&mut self) -> i32 {
        for voice in 0..4 {
            self.left[voice] = self.left[voice].saturating_sub(1);
            if self.left[voice] > 0 {
                continue;
            }
            let period = self.periods[voice];
            if voice < NOISE {
                self.left[voice] = period;
                // Too fast to be heard: it stays high.
                self.high[voice] = period <= 1 || !self.high[voice];
                continue;
            }
            self.left[NOISE] =
                if period & 3 == 3 { self.periods[2].max(1) } else { 16 << (period & 3) };
            self.noise_clock = !self.noise_clock;
            if self.noise_clock {
                let next = if period & 4 != 0 { self.noise ^ self.noise >> 3 } else { self.noise };
                self.noise = self.noise >> 1 | next << 15;
                self.high[NOISE] = self.noise & 1 != 0;
            }
        }
        (0..4)
            .map(|voice| {
                let volume = VOLUMES[usize::from(self.attenuations[voice])];
                if self.high[voice] { volume } else { -volume }
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wave_has_its_period_and_volume() {
        let mut psg = Psg::default();
        assert_eq!((0..100).map(|_| psg.step().abs()).max(), Some(0));
        // The second voice, with a period of 0x123, and 2 dB less than the most.
        for value in [0xA3, 0x12, 0xB1] {
            psg.write(value);
        }
        let mut rises = 0;
        let mut last = 0;
        for _ in 0..0x123 * 2 * 100 {
            let value = psg.step();
            assert_eq!(value.abs(), 953);
            rises += u32::from(last < 0 && value > 0);
            last = value;
        }
        assert!((99..=100).contains(&rises), "{rises}");
    }

    #[test]
    fn the_noise_repeats_or_does_not() {
        let changes = |kind: u8| {
            let mut psg = Psg::default();
            psg.write(kind);
            psg.write(0xF0);
            let mut high = 0;
            for _ in 0..32 * 16000 {
                high += u32::from(psg.step() > 0);
            }
            high / 32
        };
        // One of every 16 steps, or some half of them.
        assert!((998..=1002).contains(&changes(0xE0)));
        assert!((7500..=8500).contains(&changes(0xE4)));
    }
}
