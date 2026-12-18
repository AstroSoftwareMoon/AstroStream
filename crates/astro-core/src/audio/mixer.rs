//! Per-source processing and the track mixer.

use super::denoise::Denoiser;
use super::dsp::{Compressor, Eq3, Gate, Limiter};
use super::meter::{Meter, MeterReading};
use super::{db_to_lin, AudioSource, Block, MonitorMode, TRACKS};

/// Runtime state of one mixer channel (filters keep state between blocks).
#[derive(Default)]
pub struct SourceProcessor {
    eq: Option<[Eq3; 2]>,
    gate: Option<Gate>,
    comp: Option<Compressor>,
    denoise: Option<Denoiser>,
    meters: [Meter; 2],
    /// Latest post-fader reading per channel.
    pub reading: [MeterReading; 2],
    /// Last gain reduction of the compressor in dB (≤ 0).
    pub comp_reduction_db: f32,
    /// Whether the gate is letting audio through.
    pub gate_open: bool,
}

impl SourceProcessor {
    /// Runs the filter chain and fader on `block` in place.
    pub fn process(&mut self, cfg: &AudioSource, block: &mut Block) {
        let f = &cfg.filters;
        let [l, r] = &mut block.ch;

        if f.gain_db != 0.0 {
            let g = db_to_lin(f.gain_db);
            l.iter_mut().chain(r.iter_mut()).for_each(|s| *s *= g);
        }

        if f.noise_suppression {
            self.denoise.get_or_insert_with(Denoiser::new).process(l, r);
        } else {
            self.denoise = None;
        }

        match f.gate {
            Some(s) => {
                let g = self.gate.get_or_insert_with(|| Gate::new(s));
                g.settings = s;
                g.process(l, r);
                self.gate_open = g.is_open();
            }
            None => {
                self.gate = None;
                self.gate_open = true;
            }
        }

        match f.eq {
            Some(s) => {
                let eq = self.eq.get_or_insert_with(|| [Eq3::new(s), Eq3::new(s)]);
                eq[0].set(s);
                eq[1].set(s);
                eq[0].process(l);
                eq[1].process(r);
            }
            None => self.eq = None,
        }

        match f.compressor {
            Some(s) => {
                let c = self.comp.get_or_insert_with(|| Compressor::new(s));
                c.settings = s;
                c.process(l, r);
                self.comp_reduction_db = c.reduction_db;
            }
            None => {
                self.comp = None;
                self.comp_reduction_db = 0.0;
            }
        }

        let fader = db_to_lin(cfg.volume_db);
        if fader != 1.0 {
            l.iter_mut().chain(r.iter_mut()).for_each(|s| *s *= fader);
        }

        self.reading = [self.meters[0].process(l), self.meters[1].process(r)];
    }
}

/// Mixed result of one block.
pub struct MixOutput {
    pub tracks: [Block; TRACKS],
    pub monitor: Block,
    pub track_readings: [[MeterReading; 2]; TRACKS],
}

impl Default for MixOutput {
    fn default() -> Self {
        Self {
            tracks: std::array::from_fn(|_| Block::silent()),
            monitor: Block::silent(),
            track_readings: [[MeterReading::default(); 2]; TRACKS],
        }
    }
}

/// Sums processed source blocks into tracks and the monitor bus.
pub struct TrackMixer {
    limiters: [Limiter; TRACKS],
    meters: [[Meter; 2]; TRACKS],
}

impl Default for TrackMixer {
    fn default() -> Self {
        Self {
            limiters: std::array::from_fn(|_| Limiter::default()),
            meters: std::array::from_fn(|_| [Meter::default(), Meter::default()]),
        }
    }
}

impl TrackMixer {
    /// `inputs`: processed (post-fader) blocks with their configuration.
    pub fn mix<'a>(
        &mut self,
        inputs: impl IntoIterator<Item = (&'a AudioSource, &'a Block)>,
        out: &mut MixOutput,
    ) {
        for t in &mut out.tracks {
            t.clear();
        }
        out.monitor.clear();
        for (cfg, block) in inputs {
            if cfg.monitor != MonitorMode::Off {
                // Monitoring ignores mute so you can check a muted mic.
                out.monitor.add(block, 1.0);
            }
            if cfg.muted || cfg.monitor == MonitorMode::MonitorOnly {
                continue;
            }
            for (t, track) in out.tracks.iter_mut().enumerate() {
                if cfg.tracks & (1 << t) != 0 {
                    track.add(block, 1.0);
                }
            }
        }
        for (t, track) in out.tracks.iter_mut().enumerate() {
            let [l, r] = &mut track.ch;
            self.limiters[t].process(l, r);
            out.track_readings[t] = [self.meters[t][0].process(l), self.meters[t][1].process(r)];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{AudioKind, EqSettings, BLOCK};

    fn src(tracks: u8) -> AudioSource {
        let mut s = AudioSource::new(
            "s",
            AudioKind::Input {
                device: String::new(),
            },
            1,
        );
        s.tracks = tracks;
        s
    }

    fn dc(v: f32) -> Block {
        Block {
            ch: [vec![v; BLOCK], vec![v; BLOCK]],
        }
    }

    #[test]
    fn routes_to_tracks_and_respects_mute() {
        let mut m = TrackMixer::default();
        let mut out = MixOutput::default();
        let a = src(0b01);
        let b = src(0b11);
        let mut muted = src(0b01);
        muted.muted = true;
        let (ba, bb, bm) = (dc(0.1), dc(0.2), dc(0.4));
        m.mix([(&a, &ba), (&b, &bb), (&muted, &bm)], &mut out);
        assert!((out.tracks[0].ch[0][10] - 0.3).abs() < 1e-6);
        assert!((out.tracks[1].ch[0][10] - 0.2).abs() < 1e-6);
        assert_eq!(out.tracks[2].ch[0][10], 0.0);
    }

    #[test]
    fn monitor_only_is_not_recorded() {
        let mut m = TrackMixer::default();
        let mut out = MixOutput::default();
        let mut cue = src(0b01);
        cue.monitor = MonitorMode::MonitorOnly;
        let b = dc(0.25);
        m.mix([(&cue, &b)], &mut out);
        assert_eq!(out.tracks[0].ch[0][0], 0.0);
        assert_eq!(out.monitor.ch[0][0], 0.25);
    }

    #[test]
    fn tracks_are_limited() {
        let mut m = TrackMixer::default();
        let mut out = MixOutput::default();
        let a = src(1);
        let b = dc(0.9);
        m.mix([(&a, &b), (&a, &b)], &mut out);
        assert!(out.tracks[0].ch[0].iter().all(|v| v.abs() <= 0.892));
    }

    #[test]
    fn fader_and_gain_apply() {
        let mut p = SourceProcessor::default();
        let mut cfg = src(1);
        cfg.volume_db = -6.0206;
        cfg.filters.gain_db = 0.0;
        let mut b = dc(1.0);
        p.process(&cfg, &mut b);
        assert!((b.ch[0][100] - 0.5).abs() < 1e-3);
        assert!(p.reading[0].peak_db > -6.1 && p.reading[0].peak_db < -5.9);

        cfg.filters.eq = Some(EqSettings::default());
        let mut b = dc(0.0);
        p.process(&cfg, &mut b);
        assert_eq!(b.ch[0][0], 0.0);
    }
}
