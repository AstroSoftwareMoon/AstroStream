//! Level meters (peak with ballistics, RMS and peak-hold) for the mixer UI.

use super::{lin_to_db, BLOCK, SAMPLE_RATE};

/// Values shown by one channel of a meter, in dBFS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeterReading {
    pub peak_db: f32,
    pub rms_db: f32,
    pub hold_db: f32,
}

impl Default for MeterReading {
    fn default() -> Self {
        Self {
            peak_db: -100.0,
            rms_db: -100.0,
            hold_db: -100.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Meter {
    peak: f32,
    ms: f32,
    hold: f32,
    hold_blocks: u32,
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            peak: 0.0,
            ms: 0.0,
            hold: 0.0,
            hold_blocks: 0,
        }
    }
}

/// Peak falls at this many dB per second.
const FALL_DB_PER_S: f32 = 24.0;
/// Peak hold time.
const HOLD_S: f32 = 1.5;
/// RMS integration time.
const RMS_S: f32 = 0.3;

impl Meter {
    pub fn process(&mut self, samples: &[f32]) -> MeterReading {
        let block_s = samples.len().max(1) as f32 / SAMPLE_RATE as f32;
        let block_peak = samples.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let block_ms = samples.iter().map(|v| v * v).sum::<f32>() / samples.len().max(1) as f32;

        let fall = 10f32.powf(-FALL_DB_PER_S * block_s / 20.0);
        self.peak = block_peak.max(self.peak * fall);

        let a = (-block_s / RMS_S).exp();
        self.ms = block_ms + a * (self.ms - block_ms);

        let hold_len = (HOLD_S * SAMPLE_RATE as f32 / BLOCK as f32) as u32;
        if block_peak >= self.hold {
            self.hold = block_peak;
            self.hold_blocks = hold_len;
        } else if self.hold_blocks > 0 {
            self.hold_blocks -= 1;
        } else {
            self.hold = self.peak;
        }
        self.reading()
    }

    pub fn reading(&self) -> MeterReading {
        MeterReading {
            peak_db: lin_to_db(self.peak),
            rms_db: lin_to_db(self.ms.sqrt()),
            hold_db: lin_to_db(self.hold),
        }
    }
}

/// Maps dBFS to a 0..=1 bar position using a perceptual scale
/// (−60 dB at the bottom, more resolution near 0 dB).
pub fn meter_position(db: f32) -> f32 {
    const FLOOR: f32 = -60.0;
    if db <= FLOOR {
        0.0
    } else if db >= 0.0 {
        1.0
    } else {
        let x = 1.0 - db / FLOOR;
        x.powf(1.6)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_scale_sine_reads_minus_3_rms() {
        let mut m = Meter::default();
        let sine: Vec<f32> = (0..BLOCK)
            .map(|i| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / SAMPLE_RATE as f32).sin())
            .collect();
        let mut r = MeterReading::default();
        for _ in 0..200 {
            r = m.process(&sine);
        }
        assert!(r.peak_db > -0.1);
        assert!((r.rms_db + 3.01).abs() < 0.1, "rms {}", r.rms_db);
    }

    #[test]
    fn peak_falls_and_hold_releases() {
        let mut m = Meter::default();
        m.process(&[1.0; BLOCK]);
        let silent = [0.0; BLOCK];
        let mut r = m.process(&silent);
        assert!(r.hold_db > -0.1);
        for _ in 0..100 {
            r = m.process(&silent); // 1 s
        }
        assert!(r.peak_db < -20.0 && r.peak_db > -30.0, "{}", r.peak_db);
        assert!(r.hold_db > -0.1, "still held after 1 s");
        for _ in 0..100 {
            r = m.process(&silent);
        }
        assert!(r.hold_db < -20.0, "hold released after 2 s");
    }

    #[test]
    fn positions() {
        assert_eq!(meter_position(-100.0), 0.0);
        assert_eq!(meter_position(0.0), 1.0);
        assert!(meter_position(-6.0) > meter_position(-20.0));
    }
}
