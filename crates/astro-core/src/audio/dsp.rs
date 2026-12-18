//! Classic DSP building blocks: biquad EQ, noise gate, compressor, limiter.

use super::{db_to_lin, lin_to_db, CompressorSettings, EqSettings, GateSettings, SAMPLE_RATE};

/// Time constant → per-sample smoothing coefficient.
fn coeff(ms: f32) -> f32 {
    if ms <= 0.0 {
        0.0
    } else {
        (-1.0 / (ms * 0.001 * SAMPLE_RATE as f32)).exp()
    }
}

/// Transposed direct form II biquad (RBJ audio EQ cookbook).
#[derive(Clone, Copy, Debug, Default)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn from_coeffs(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Self {
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn peaking(freq: f32, q: f32, gain_db: f32) -> Self {
        let a = 10f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * freq / SAMPLE_RATE as f32;
        let alpha = w0.sin() / (2.0 * q);
        let cos = w0.cos();
        Self::from_coeffs(
            1.0 + alpha * a,
            -2.0 * cos,
            1.0 - alpha * a,
            1.0 + alpha / a,
            -2.0 * cos,
            1.0 - alpha / a,
        )
    }

    pub fn low_shelf(freq: f32, gain_db: f32) -> Self {
        Self::shelf(freq, gain_db, false)
    }

    pub fn high_shelf(freq: f32, gain_db: f32) -> Self {
        Self::shelf(freq, gain_db, true)
    }

    fn shelf(freq: f32, gain_db: f32, high: bool) -> Self {
        let a = 10f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * freq / SAMPLE_RATE as f32;
        let cos = w0.cos();
        // Shelf slope S = 1 → alpha = sin(w0)/2 · √2.
        let alpha = w0.sin() / 2.0 * std::f32::consts::SQRT_2;
        let sq = 2.0 * a.sqrt() * alpha;
        if high {
            Self::from_coeffs(
                a * ((a + 1.0) + (a - 1.0) * cos + sq),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                a * ((a + 1.0) + (a - 1.0) * cos - sq),
                (a + 1.0) - (a - 1.0) * cos + sq,
                2.0 * ((a - 1.0) - (a + 1.0) * cos),
                (a + 1.0) - (a - 1.0) * cos - sq,
            )
        } else {
            Self::from_coeffs(
                a * ((a + 1.0) - (a - 1.0) * cos + sq),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                a * ((a + 1.0) - (a - 1.0) * cos - sq),
                (a + 1.0) + (a - 1.0) * cos + sq,
                -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                (a + 1.0) + (a - 1.0) * cos - sq,
            )
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    /// Magnitude response in dB at `freq` (used by tests and the EQ UI curve).
    pub fn response_db(&self, freq: f32) -> f32 {
        let w = 2.0 * std::f32::consts::PI * freq / SAMPLE_RATE as f32;
        let (c1, s1) = (w.cos(), -w.sin());
        let (c2, s2) = ((2.0 * w).cos(), -(2.0 * w).sin());
        let nr = self.b0 + self.b1 * c1 + self.b2 * c2;
        let ni = self.b1 * s1 + self.b2 * s2;
        let dr = 1.0 + self.a1 * c1 + self.a2 * c2;
        let di = self.a1 * s1 + self.a2 * s2;
        let mag = ((nr * nr + ni * ni) / (dr * dr + di * di)).sqrt();
        lin_to_db(mag)
    }
}

/// Three-band EQ for one channel.
#[derive(Clone, Debug)]
pub struct Eq3 {
    bands: [Biquad; 3],
    settings: EqSettings,
}

impl Eq3 {
    pub fn new(s: EqSettings) -> Self {
        Self {
            bands: [
                Biquad::low_shelf(120.0, s.low_db),
                Biquad::peaking(1000.0, 0.9, s.mid_db),
                Biquad::high_shelf(8000.0, s.high_db),
            ],
            settings: s,
        }
    }
    /// Updates gains, keeping filter state when unchanged.
    pub fn set(&mut self, s: EqSettings) {
        if s != self.settings {
            *self = Self::new(s);
        }
    }
    pub fn process(&mut self, buf: &mut [f32]) {
        for x in buf.iter_mut() {
            let mut v = *x;
            for b in &mut self.bands {
                v = b.process(v);
            }
            *x = v;
        }
    }
}

/// Noise gate with hysteresis, hold and smoothed gain (one per stereo pair).
#[derive(Clone, Debug)]
pub struct Gate {
    pub settings: GateSettings,
    env: f32,
    gain: f32,
    open: bool,
    hold_left: u32,
}

impl Gate {
    pub fn new(settings: GateSettings) -> Self {
        Self {
            settings,
            env: 0.0,
            gain: 0.0,
            open: false,
            hold_left: 0,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Processes a stereo block in place (detector is linked across channels).
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let s = self.settings;
        let open_lin = db_to_lin(s.open_db);
        let close_lin = db_to_lin(s.close_db);
        let env_rel = coeff(20.0);
        let att = coeff(s.attack_ms);
        let rel = coeff(s.release_ms);
        let hold = (s.hold_ms * 0.001 * SAMPLE_RATE as f32) as u32;
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let peak = a.abs().max(b.abs());
            self.env = if peak > self.env {
                peak
            } else {
                peak + env_rel * (self.env - peak)
            };
            if self.env >= open_lin {
                self.open = true;
                self.hold_left = hold;
            } else if self.env < close_lin {
                if self.hold_left > 0 {
                    self.hold_left -= 1;
                } else {
                    self.open = false;
                }
            }
            let target = if self.open { 1.0 } else { 0.0 };
            let c = if target > self.gain { att } else { rel };
            self.gain = target + c * (self.gain - target);
            *a *= self.gain;
            *b *= self.gain;
        }
    }
}

/// Feed-forward compressor with soft knee and make-up gain (stereo linked).
#[derive(Clone, Debug)]
pub struct Compressor {
    pub settings: CompressorSettings,
    env_db: f32,
    /// Last gain reduction in dB (≤ 0), for the UI.
    pub reduction_db: f32,
}

impl Compressor {
    pub fn new(settings: CompressorSettings) -> Self {
        Self {
            settings,
            env_db: -100.0,
            reduction_db: 0.0,
        }
    }

    /// Static gain curve: output level change in dB for an input level.
    pub fn gain_for(settings: &CompressorSettings, level_db: f32) -> f32 {
        let knee = 6.0;
        let t = settings.threshold_db;
        let ratio = settings.ratio.max(1.0);
        let over = level_db - t;
        if over <= -knee / 2.0 {
            0.0
        } else if over >= knee / 2.0 {
            (t + over / ratio) - level_db
        } else {
            let x = over + knee / 2.0;
            (1.0 / ratio - 1.0) * x * x / (2.0 * knee)
        }
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let s = self.settings;
        let att = coeff(s.attack_ms);
        let rel = coeff(s.release_ms);
        let makeup = s.makeup_db;
        let mut max_red = 0.0f32;
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let level = lin_to_db(a.abs().max(b.abs()));
            let c = if level > self.env_db { att } else { rel };
            self.env_db = level + c * (self.env_db - level);
            let red = Self::gain_for(&s, self.env_db);
            max_red = max_red.min(red);
            let g = db_to_lin(red + makeup);
            *a *= g;
            *b *= g;
        }
        self.reduction_db = max_red;
    }
}

/// Brick-wall-ish peak limiter used on every output track so clipping never
/// reaches the encoder.
#[derive(Clone, Debug)]
pub struct Limiter {
    ceiling: f32,
    gain: f32,
}

impl Default for Limiter {
    fn default() -> Self {
        Self {
            ceiling: db_to_lin(-1.0),
            gain: 1.0,
        }
    }
}

impl Limiter {
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let rel = coeff(80.0);
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            let peak = a.abs().max(b.abs());
            // Release towards unity, but never above what keeps this sample
            // under the ceiling (instant attack).
            let released = 1.0 + rel * (self.gain - 1.0);
            let limit = if peak > 0.0 {
                self.ceiling / peak
            } else {
                f32::INFINITY
            };
            self.gain = released.min(limit);
            *a = (*a * self.gain).clamp(-1.0, 1.0);
            *b = (*b * self.gain).clamp(-1.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, amp: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| {
                amp * (2.0 * std::f32::consts::PI * freq * i as f32 / SAMPLE_RATE as f32).sin()
            })
            .collect()
    }

    #[test]
    fn eq_curve_has_expected_gains() {
        let low = Biquad::low_shelf(120.0, 6.0);
        assert!((low.response_db(20.0) - 6.0).abs() < 0.5);
        assert!(low.response_db(10_000.0).abs() < 0.3);
        let peak = Biquad::peaking(1000.0, 0.9, -6.0);
        assert!((peak.response_db(1000.0) + 6.0).abs() < 0.2);
        let high = Biquad::high_shelf(8000.0, 4.0);
        assert!((high.response_db(20_000.0) - 4.0).abs() < 0.6);
        assert!(high.response_db(100.0).abs() < 0.2);
    }

    #[test]
    fn flat_eq_is_transparent() {
        let mut eq = Eq3::new(EqSettings::default());
        let mut s = sine(440.0, 0.5, 4800);
        let orig = s.clone();
        eq.process(&mut s);
        let err: f32 = s
            .iter()
            .zip(&orig)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(err < 1e-4, "max error {err}");
    }

    #[test]
    fn gate_closes_on_noise_and_opens_on_voice() {
        let mut g = Gate::new(GateSettings::default());
        let mut l = sine(200.0, db_to_lin(-55.0), 48_000);
        let mut r = l.clone();
        g.process(&mut l, &mut r);
        assert!(!g.is_open());
        let tail_peak = l[40_000..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(tail_peak < db_to_lin(-80.0));

        let mut l = sine(200.0, db_to_lin(-12.0), 4_800);
        let mut r = l.clone();
        g.process(&mut l, &mut r);
        assert!(g.is_open());
        let peak = l[2_400..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > db_to_lin(-13.0));
    }

    #[test]
    fn compressor_static_curve() {
        let s = CompressorSettings {
            threshold_db: -20.0,
            ratio: 4.0,
            ..Default::default()
        };
        assert_eq!(Compressor::gain_for(&s, -40.0), 0.0);
        // 20 dB over threshold at 4:1 → 15 dB reduction.
        assert!((Compressor::gain_for(&s, 0.0) + 15.0).abs() < 1e-4);
        // Knee is continuous.
        let a = Compressor::gain_for(&s, -23.0001);
        let b = Compressor::gain_for(&s, -22.9999);
        assert!((a - b).abs() < 1e-3);
    }

    #[test]
    fn compressor_reduces_loud_signal() {
        let mut c = Compressor::new(CompressorSettings {
            makeup_db: 0.0,
            ..Default::default()
        });
        let mut l = sine(500.0, 1.0, 9_600);
        let mut r = l.clone();
        c.process(&mut l, &mut r);
        let peak = l[4_800..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak < db_to_lin(-8.0), "peak {}", lin_to_db(peak));
        assert!(c.reduction_db < -10.0);
    }

    #[test]
    fn limiter_never_exceeds_ceiling() {
        let mut lim = Limiter::default();
        let mut l = sine(100.0, 3.0, 4_800);
        let mut r = sine(150.0, 2.0, 4_800);
        lim.process(&mut l, &mut r);
        let ceiling = db_to_lin(-1.0) + 1e-6;
        assert!(l.iter().chain(r.iter()).all(|v| v.abs() <= ceiling));
    }
}
