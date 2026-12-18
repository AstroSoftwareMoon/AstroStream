//! Clock-locked resampling.
//!
//! Every capture device runs on its own clock, so "48 kHz" from a USB mic and
//! "48 kHz" from the sound card are never exactly the same rate. If samples
//! are simply queued, the buffer slowly grows or drains and audio drifts out
//! of sync with video — the classic OBS "audio slowly lags" complaint.
//!
//! `ResyncBuffer` converts any input rate/channel layout to 48 kHz stereo and
//! continuously nudges the resampling ratio (a small PI controller on the
//! buffer level) so the source stays locked to the mixer clock, which in turn
//! is locked to the video clock.

use super::{Block, BLOCK, SAMPLE_RATE};

use std::collections::VecDeque;

pub struct ResyncBuffer {
    in_rate: u32,
    out_rate: u32,
    buf: [VecDeque<f32>; 2],
    /// Fractional read position into `buf`.
    pos: f64,
    /// Ratio correction (+ = consume faster).
    adj: f64,
    integral: f64,
    level_avg: f64,
    target: f64,
    delay_samples: f64,
    primed: bool,
    /// Blocks that had to be padded with silence after priming.
    pub underruns: u64,
    /// Times the buffer was too far ahead and was skipped forward.
    pub overruns: u64,
}

/// Default buffering in milliseconds. Large enough to absorb device jitter.
pub const TARGET_LATENCY_MS: f64 = 40.0;
const MAX_ADJ: f64 = 0.01;

impl ResyncBuffer {
    /// Converts `in_rate` to the 48 kHz mixer rate.
    pub fn new(in_rate: u32) -> Self {
        Self::with_rates(in_rate, SAMPLE_RATE)
    }

    /// Converts between arbitrary rates (e.g. mixer → monitoring device).
    pub fn with_rates(in_rate: u32, out_rate: u32) -> Self {
        let mut s = Self {
            in_rate: in_rate.max(1),
            out_rate: out_rate.max(1),
            buf: [VecDeque::new(), VecDeque::new()],
            pos: 0.0,
            adj: 0.0,
            integral: 0.0,
            level_avg: 0.0,
            target: 0.0,
            delay_samples: 0.0,
            primed: false,
            underruns: 0,
            overruns: 0,
        };
        s.update_target();
        s
    }

    fn update_target(&mut self) {
        self.target = (TARGET_LATENCY_MS / 1000.0) * self.in_rate as f64 + self.delay_samples;
    }

    /// Extra delay for lip-sync correction (only positive delays are possible
    /// in real time).
    pub fn set_delay_ms(&mut self, ms: i32) {
        self.delay_samples = (ms.max(0) as f64 / 1000.0) * self.in_rate as f64;
        self.update_target();
    }

    pub fn in_rate(&self) -> u32 {
        self.in_rate
    }

    /// Current correction in parts per million (for diagnostics).
    pub fn correction_ppm(&self) -> f64 {
        self.adj * 1e6
    }

    /// Buffered input samples not yet consumed.
    pub fn buffered(&self) -> f64 {
        (self.buf[0].len() as f64 - self.pos).max(0.0)
    }

    /// Appends interleaved samples with `channels` channels. Mono is
    /// duplicated; extra channels beyond two are dropped.
    pub fn push_interleaved(&mut self, data: &[f32], channels: usize) {
        let channels = channels.max(1);
        for frame in data.chunks_exact(channels) {
            let l = frame[0];
            let r = if channels > 1 { frame[1] } else { l };
            self.buf[0].push_back(l);
            self.buf[1].push_back(r);
        }
        // Safety valve: never hold more than 2 s.
        let max = self.in_rate as usize * 2;
        if self.buf[0].len() > max {
            let drop = self.buf[0].len() - max;
            for c in &mut self.buf {
                c.drain(..drop);
            }
            self.pos = (self.pos - drop as f64).max(0.0);
            self.overruns += 1;
        }
    }

    fn sample(c: &VecDeque<f32>, i: isize) -> f32 {
        if i < 0 {
            c.front().copied().unwrap_or(0.0)
        } else {
            c.get(i as usize).copied().unwrap_or(0.0)
        }
    }

    /// 4-point, 3rd-order Hermite interpolation.
    fn hermite(c: &VecDeque<f32>, i: isize, f: f32) -> f32 {
        let xm1 = Self::sample(c, i - 1);
        let x0 = Self::sample(c, i);
        let x1 = Self::sample(c, i + 1);
        let x2 = Self::sample(c, i + 2);
        let c0 = x0;
        let c1 = 0.5 * (x1 - xm1);
        let c2 = xm1 - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
        let c3 = 0.5 * (x2 - xm1) + 1.5 * (x0 - x1);
        ((c3 * f + c2) * f + c1) * f + c0
    }

    /// Produces exactly one 48 kHz block. Returns false when the block is
    /// silence because the source had no data (not started or starved).
    pub fn pull(&mut self, out: &mut Block) -> bool {
        let [l, r] = &mut out.ch;
        self.pull_into(&mut l[..BLOCK], &mut r[..BLOCK])
    }

    /// Fills `l`/`r` (same length) with resampled audio at the output rate.
    pub fn pull_into(&mut self, l: &mut [f32], r: &mut [f32]) -> bool {
        let n_out = l.len().min(r.len());
        let level = self.buffered();
        if !self.primed {
            if level >= self.target {
                self.primed = true;
                self.level_avg = level;
            } else {
                l.iter_mut().chain(r.iter_mut()).for_each(|s| *s = 0.0);
                return false;
            }
        }

        // Large backlog (e.g. device burst after a stall): jump forward.
        if level > self.target * 3.0 + self.in_rate as f64 * 0.05 {
            let skip = (level - self.target).floor();
            self.pos += skip;
            self.overruns += 1;
            self.integral = 0.0;
        }

        // PI controller on the smoothed buffer level (gains are per 10 ms).
        let blocks = (n_out as f64 / (self.out_rate as f64 / 100.0)).max(0.01);
        let a = 1.0 - (0.95f64).powf(blocks);
        self.level_avg += a * (self.buffered() - self.level_avg);
        let err = (self.level_avg - self.target) / self.target.max(1.0);
        self.integral = (self.integral + err * 0.01 * blocks).clamp(-1.0, 1.0);
        self.adj = (err * 0.004 + self.integral * 0.002).clamp(-MAX_ADJ, MAX_ADJ);

        let step = self.in_rate as f64 / self.out_rate as f64 * (1.0 + self.adj);
        let mut real = true;
        for n in 0..n_out {
            let i = self.pos.floor();
            let f = (self.pos - i) as f32;
            let i = i as isize;
            if (i + 2) as usize >= self.buf[0].len() {
                // Starved: pad the rest with silence and re-prime.
                l[n..].iter_mut().for_each(|s| *s = 0.0);
                r[n..].iter_mut().for_each(|s| *s = 0.0);
                self.primed = false;
                self.underruns += 1;
                real = n > 0;
                break;
            }
            l[n] = Self::hermite(&self.buf[0], i, f);
            r[n] = Self::hermite(&self.buf[1], i, f);
            self.pos += step;
        }

        // Drop consumed samples, keeping one for interpolation history.
        let consumed = (self.pos.floor() as usize)
            .saturating_sub(1)
            .min(self.buf[0].len());
        if consumed > 0 {
            for c in &mut self.buf {
                c.drain(..consumed);
            }
            self.pos -= consumed as f64;
        }
        real
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Simulates a device whose clock runs `skew` times the nominal rate and
    /// checks that the buffer stays bounded with no underruns.
    fn run_skew(in_rate: u32, skew: f64, seconds: usize) -> ResyncBuffer {
        let mut rb = ResyncBuffer::new(in_rate);
        let mut out = Block::silent();
        let real_rate = in_rate as f64 * skew;
        let mut produced = 0.0f64;
        let mut phase = 0.0f64;
        for tick in 0..seconds * 100 {
            // Device delivers ~10 ms chunks on its own clock.
            let due = real_rate * (tick + 1) as f64 / 100.0;
            let n = (due - produced).floor() as usize;
            produced += n as f64;
            let mut chunk = Vec::with_capacity(n);
            for _ in 0..n {
                chunk.push((phase * 2.0 * std::f64::consts::PI).sin() as f32 * 0.5);
                phase += 440.0 / in_rate as f64;
            }
            rb.push_interleaved(&chunk, 1);
            rb.pull(&mut out);
        }
        rb
    }

    #[test]
    fn locks_to_fast_device() {
        let rb = run_skew(48_000, 1.002, 120);
        assert_eq!(rb.underruns, 0);
        let target = TARGET_LATENCY_MS / 1000.0 * 48_000.0;
        assert!(
            (rb.buffered() - target).abs() < target * 0.5,
            "level {}",
            rb.buffered()
        );
        assert!(
            rb.correction_ppm() > 1000.0,
            "should consume faster: {}",
            rb.correction_ppm()
        );
    }

    #[test]
    fn locks_to_slow_device_with_resampling() {
        let rb = run_skew(44_100, 0.998, 120);
        assert!(rb.underruns <= 1, "underruns {}", rb.underruns);
        let target = TARGET_LATENCY_MS / 1000.0 * 44_100.0;
        assert!(
            (rb.buffered() - target).abs() < target * 0.5,
            "level {}",
            rb.buffered()
        );
        assert!(rb.correction_ppm() < -1000.0);
    }

    #[test]
    fn resampled_sine_keeps_its_frequency() {
        let mut rb = ResyncBuffer::new(44_100);
        let input: Vec<f32> = (0..44_100)
            .map(|i| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 44_100.0).sin())
            .collect();
        let mut out = Block::silent();
        let mut samples = Vec::new();
        for chunk in input.chunks(441).take(54) {
            rb.push_interleaved(chunk, 1);
            if !rb.pull(&mut out) {
                continue; // still priming
            }
            samples.extend_from_slice(&out.ch[0]);
        }
        // Zero crossings per second ≈ 1000 Hz.
        let crossings = samples
            .windows(2)
            .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
            .count();
        let freq = crossings as f32 / (samples.len() as f32 / SAMPLE_RATE as f32);
        assert!((freq - 1000.0).abs() < 15.0, "{freq} Hz");
    }

    #[test]
    fn silence_until_primed_then_starvation_is_counted() {
        let mut rb = ResyncBuffer::new(48_000);
        let mut out = Block::silent();
        assert!(!rb.pull(&mut out));
        rb.push_interleaved(&vec![0.1; 48_000 / 10], 1); // 100 ms
        let mut blocks = 0;
        while rb.pull(&mut out) {
            blocks += 1;
            assert!(blocks < 20);
        }
        assert!(blocks >= 9);
        assert_eq!(rb.underruns, 1);
    }

    #[test]
    fn converts_to_device_rate_with_odd_callback_sizes() {
        // Mixer (48 kHz) → 44.1 kHz monitor device pulling 441-sample chunks.
        let mut rb = ResyncBuffer::with_rates(48_000, 44_100);
        let mut l = vec![0.0; 441];
        let mut r = vec![0.0; 441];
        for _ in 0..3000 {
            rb.push_interleaved(&[0.25; 960], 2); // 10 ms stereo
            rb.pull_into(&mut l, &mut r);
        }
        assert!(rb.underruns <= 1);
        assert!((l[200] - 0.25).abs() < 1e-4);
        let target = TARGET_LATENCY_MS / 1000.0 * 48_000.0;
        assert!((rb.buffered() - target).abs() < target * 0.6);
    }

    #[test]
    fn delay_increases_buffering() {
        let mut a = ResyncBuffer::new(48_000);
        let b = ResyncBuffer::new(48_000);
        a.set_delay_ms(100);
        assert!((a.target - b.target - 4_800.0).abs() < 1e-6);
    }
}
