//! Audio engine primitives: filters, meters, clock-locked resampling and the
//! track mixer. Everything runs at 48 kHz stereo in 10 ms blocks, which is
//! also the frame size RNNoise expects, so no extra buffering is needed.

pub mod denoise;
pub mod dsp;
pub mod meter;
pub mod mixer;
pub mod resync;

use serde::{Deserialize, Serialize};

/// Internal sample rate.
pub const SAMPLE_RATE: u32 = 48_000;
/// Samples per channel in one processing block (10 ms).
pub const BLOCK: usize = 480;
/// Internal channel count.
pub const CHANNELS: usize = 2;
/// Number of recording tracks (like OBS: track 1 is the main mix).
pub const TRACKS: usize = 6;

pub fn db_to_lin(db: f32) -> f32 {
    if db <= -96.0 {
        0.0
    } else {
        10f32.powf(db / 20.0)
    }
}

pub fn lin_to_db(lin: f32) -> f32 {
    if lin <= 1e-5 {
        -100.0
    } else {
        20.0 * lin.log10()
    }
}

/// One block of planar stereo audio.
#[derive(Clone, Debug)]
pub struct Block {
    pub ch: [Vec<f32>; CHANNELS],
}

impl Default for Block {
    fn default() -> Self {
        Self::silent()
    }
}

impl Block {
    pub fn silent() -> Self {
        Self {
            ch: [vec![0.0; BLOCK], vec![0.0; BLOCK]],
        }
    }
    pub fn clear(&mut self) {
        for c in &mut self.ch {
            c.iter_mut().for_each(|s| *s = 0.0);
        }
    }
    pub fn scale(&mut self, g: f32) {
        for c in &mut self.ch {
            c.iter_mut().for_each(|s| *s *= g);
        }
    }
    pub fn add(&mut self, other: &Block, gain: f32) {
        for (a, b) in self.ch.iter_mut().zip(other.ch.iter()) {
            for (x, y) in a.iter_mut().zip(b.iter()) {
                *x += *y * gain;
            }
        }
    }
    /// Interleaved little-endian f32 bytes, the format fed to ffmpeg.
    pub fn write_interleaved_f32(&self, out: &mut Vec<u8>) {
        out.reserve(BLOCK * CHANNELS * 4);
        for (l, r) in self.ch[0].iter().zip(self.ch[1].iter()) {
            out.extend_from_slice(&l.to_le_bytes());
            out.extend_from_slice(&r.to_le_bytes());
        }
    }
}

/// What an audio source captures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AudioKind {
    /// Microphone or line input (device name, empty = system default).
    Input { device: String },
    /// Everything the computer plays (loopback / monitor of the default output).
    Desktop { device: String },
}

/// When to hear a source on the monitoring device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MonitorMode {
    Off,
    /// Hear it, and it still goes to the outputs.
    MonitorAndOutput,
    /// Hear it, but don't send it to outputs (e.g. cue music).
    MonitorOnly,
}

/// Noise gate parameters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GateSettings {
    pub open_db: f32,
    pub close_db: f32,
    pub attack_ms: f32,
    pub hold_ms: f32,
    pub release_ms: f32,
}

impl Default for GateSettings {
    fn default() -> Self {
        Self {
            open_db: -32.0,
            close_db: -40.0,
            attack_ms: 5.0,
            hold_ms: 150.0,
            release_ms: 120.0,
        }
    }
}

/// Compressor parameters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CompressorSettings {
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_db: f32,
}

impl Default for CompressorSettings {
    fn default() -> Self {
        Self {
            threshold_db: -18.0,
            ratio: 4.0,
            attack_ms: 6.0,
            release_ms: 60.0,
            makeup_db: 3.0,
        }
    }
}

/// Three-band equaliser gains (low shelf 120 Hz, peak 1 kHz, high shelf 8 kHz).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct EqSettings {
    pub low_db: f32,
    pub mid_db: f32,
    pub high_db: f32,
}

/// Per-source filter chain configuration (applied in this order).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AudioFilters {
    pub gain_db: f32,
    pub noise_suppression: bool,
    pub gate: Option<GateSettings>,
    pub eq: Option<EqSettings>,
    pub compressor: Option<CompressorSettings>,
}

/// An entry in the mixer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioSource {
    pub id: crate::model::Id,
    pub name: String,
    pub kind: AudioKind,
    /// Fader in dB (0 = unity).
    pub volume_db: f32,
    pub muted: bool,
    pub monitor: MonitorMode,
    /// Bit i set → source goes to track i+1.
    pub tracks: u8,
    /// Positive delays this source (lip-sync fix), in milliseconds.
    #[serde(default)]
    pub sync_offset_ms: i32,
    #[serde(default)]
    pub filters: AudioFilters,
}

impl AudioSource {
    pub fn new(name: impl Into<String>, kind: AudioKind, track_bit: usize) -> Self {
        Self {
            id: crate::model::new_id(),
            name: name.into(),
            kind,
            volume_db: 0.0,
            muted: false,
            monitor: MonitorMode::Off,
            tracks: 1 | (1 << track_bit.min(TRACKS - 1)),
            sync_offset_ms: 0,
            filters: AudioFilters::default(),
        }
    }

    /// Sensible defaults for a microphone: noise suppression + gentle
    /// compression, which is what most streamers end up configuring by hand.
    pub fn microphone(name: impl Into<String>, device: String) -> Self {
        let mut s = Self::new(name, AudioKind::Input { device }, 1);
        s.filters.noise_suppression = true;
        s.filters.compressor = Some(CompressorSettings::default());
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_conversions() {
        assert!((db_to_lin(0.0) - 1.0).abs() < 1e-6);
        assert!((db_to_lin(-6.0) - 0.501).abs() < 1e-3);
        assert_eq!(db_to_lin(-120.0), 0.0);
        assert!((lin_to_db(0.5) + 6.02).abs() < 0.01);
        assert_eq!(lin_to_db(0.0), -100.0);
    }

    #[test]
    fn interleave() {
        let mut b = Block::silent();
        b.ch[0][0] = 1.0;
        b.ch[1][0] = -1.0;
        let mut out = Vec::new();
        b.write_interleaved_f32(&mut out);
        assert_eq!(out.len(), BLOCK * 2 * 4);
        assert_eq!(f32::from_le_bytes(out[0..4].try_into().unwrap()), 1.0);
        assert_eq!(f32::from_le_bytes(out[4..8].try_into().unwrap()), -1.0);
    }

    #[test]
    fn microphone_defaults() {
        let m = AudioSource::microphone("Mic", String::new());
        assert!(m.filters.noise_suppression);
        assert_eq!(m.tracks & 1, 1, "goes to the main mix");
        assert_eq!(m.tracks & 0b10, 0b10, "and to its own track");
    }
}
