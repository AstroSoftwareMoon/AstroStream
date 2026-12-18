//! Noise suppression with RNNoise (pure-Rust port `nnnoiseless`), running
//! fully on the local CPU. One 480-sample frame equals one mixer block.

use super::BLOCK;
use nnnoiseless::DenoiseState;

const SCALE: f32 = 32768.0;

pub struct Denoiser {
    states: [Box<DenoiseState<'static>>; 2],
    tmp_in: Vec<f32>,
    tmp_out: Vec<f32>,
    /// Voice activity probability of the last block (0..1).
    pub vad: f32,
}

impl Default for Denoiser {
    fn default() -> Self {
        Self::new()
    }
}

impl Denoiser {
    pub fn new() -> Self {
        debug_assert_eq!(DenoiseState::FRAME_SIZE, BLOCK);
        Self {
            states: [DenoiseState::new(), DenoiseState::new()],
            tmp_in: vec![0.0; BLOCK],
            tmp_out: vec![0.0; BLOCK],
            vad: 0.0,
        }
    }

    fn run(&mut self, idx: usize, buf: &mut [f32]) -> f32 {
        for (d, s) in self.tmp_in.iter_mut().zip(buf.iter()) {
            *d = s * SCALE;
        }
        let vad = self.states[idx].process_frame(&mut self.tmp_out, &self.tmp_in);
        for (d, s) in buf.iter_mut().zip(self.tmp_out.iter()) {
            *d = s / SCALE;
        }
        vad
    }

    /// Denoises one stereo block in place. Mono-in-stereo (the usual case for
    /// microphones) is processed once and copied, halving the CPU cost.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        assert_eq!(l.len(), BLOCK);
        if l == r {
            self.vad = self.run(0, l);
            r.copy_from_slice(l);
        } else {
            let a = self.run(0, l);
            let b = self.run(1, r);
            self.vad = a.max(b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic white noise.
    fn noise(seed: &mut u32, amp: f32) -> f32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        ((*seed as f32 / u32::MAX as f32) * 2.0 - 1.0) * amp
    }

    #[test]
    fn reduces_steady_noise() {
        let mut d = Denoiser::new();
        let mut seed = 12345u32;
        let mut energy_in = 0.0;
        let mut energy_out = 0.0;
        for block in 0..300 {
            let mut l: Vec<f32> = (0..BLOCK).map(|_| noise(&mut seed, 0.05)).collect();
            let mut r = l.clone();
            let e_in: f32 = l.iter().map(|v| v * v).sum();
            d.process(&mut l, &mut r);
            if block > 100 {
                energy_in += e_in;
                energy_out += l.iter().map(|v| v * v).sum::<f32>();
            }
            assert_eq!(l, r);
        }
        let reduction_db = 10.0 * (energy_out / energy_in).log10();
        assert!(
            reduction_db < -3.0,
            "only {reduction_db:.1} dB of reduction"
        );
    }
}
