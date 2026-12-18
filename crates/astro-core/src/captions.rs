//! Live captions plumbing: resampling to 16 kHz and splitting speech into
//! utterances so the (local) speech-to-text model gets sensible chunks.
//!
//! Partial results are produced while someone talks, a final result when
//! they pause, so captions appear quickly and then settle.

/// Speech model input rate.
pub const RATE: usize = 16_000;
const FRAME: usize = RATE * 30 / 1000; // 30 ms analysis frames

/// 48 kHz → 16 kHz by averaging groups of three samples (a simple low-pass
/// that is plenty for speech recognition).
pub fn downsample_48k(input: &[f32], out: &mut Vec<f32>) {
    let (groups, _) = input.as_chunks::<3>();
    for [a, b, c] in groups {
        out.push((a + b + c) / 3.0);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    None,
    /// Still talking: transcribe this to show live text.
    Partial(Vec<f32>),
    /// Utterance finished: transcribe for the final line.
    Final(Vec<f32>),
}

/// Energy-based voice activity detector with an adaptive noise floor.
pub struct UtteranceSplitter {
    pending: Vec<f32>,
    utterance: Vec<f32>,
    in_speech: bool,
    silence_frames: usize,
    frames_since_partial: usize,
    voiced_frames: usize,
    noise_floor: f32,
    /// Pause that ends an utterance.
    pub end_silence_ms: usize,
    /// Longest utterance before forcing a final result.
    pub max_ms: usize,
    /// How often to emit partial results while talking.
    pub partial_ms: usize,
}

impl Default for UtteranceSplitter {
    fn default() -> Self {
        Self {
            pending: Vec::new(),
            utterance: Vec::new(),
            in_speech: false,
            silence_frames: 0,
            frames_since_partial: 0,
            voiced_frames: 0,
            noise_floor: 0.003,
            end_silence_ms: 700,
            max_ms: 8_000,
            partial_ms: 1_500,
        }
    }
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

impl UtteranceSplitter {
    pub fn is_speaking(&self) -> bool {
        self.in_speech
    }

    /// Feeds 16 kHz mono samples; returns at most one action.
    pub fn push(&mut self, samples: &[f32]) -> Action {
        self.pending.extend_from_slice(samples);
        let mut action = Action::None;
        while self.pending.len() >= FRAME {
            let frame: Vec<f32> = self.pending.drain(..FRAME).collect();
            let level = rms(&frame);
            // Track the noise floor slowly upwards, quickly downwards.
            if level < self.noise_floor {
                self.noise_floor = self.noise_floor * 0.9 + level * 0.1;
            } else if !self.in_speech {
                self.noise_floor = self.noise_floor * 0.995 + level * 0.005;
            }
            let threshold = (self.noise_floor * 3.0).max(0.006);
            let voiced = level > threshold;
            if voiced {
                self.in_speech = true;
                self.silence_frames = 0;
                self.voiced_frames += 1;
            } else if self.in_speech {
                self.silence_frames += 1;
            }
            if self.in_speech {
                self.utterance.extend_from_slice(&frame);
                self.frames_since_partial += 1;
            }
            let ms = |frames: usize| frames * 30;
            let utt_ms = self.utterance.len() * 1000 / RATE;
            if self.in_speech
                && (ms(self.silence_frames) >= self.end_silence_ms || utt_ms >= self.max_ms)
            {
                let utt = std::mem::take(&mut self.utterance);
                self.in_speech = false;
                self.silence_frames = 0;
                self.frames_since_partial = 0;
                // Ignore clicks and pops: need ~0.3 s of actual voice.
                if ms(std::mem::take(&mut self.voiced_frames)) >= 300 {
                    action = Action::Final(utt);
                }
            } else if self.in_speech && ms(self.frames_since_partial) >= self.partial_ms {
                self.frames_since_partial = 0;
                if matches!(action, Action::None) {
                    action = Action::Partial(self.utterance.clone());
                }
            }
        }
        action
    }
}

/// Cleans a model transcript: trims, drops bracketed non-speech tags like
/// "[MUSIC]" or "(silence)" that speech models like to emit.
pub fn clean_transcript(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for ch in text.chars() {
        match ch {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = (depth - 1).max(0),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: usize, amp: f32) -> Vec<f32> {
        (0..RATE * ms / 1000)
            .map(|i| amp * (2.0 * std::f32::consts::PI * 220.0 * i as f32 / RATE as f32).sin())
            .collect()
    }

    #[test]
    fn downsampling_divides_by_three() {
        let mut out = Vec::new();
        downsample_48k(&[0.3; 480], &mut out);
        assert_eq!(out.len(), 160);
        assert!((out[0] - 0.3).abs() < 1e-6);
    }

    #[test]
    fn speech_then_pause_gives_partial_and_final() {
        let mut s = UtteranceSplitter::default();
        assert_eq!(s.push(&tone(500, 0.0005)), Action::None, "background noise");
        let mut partials = 0;
        let mut finals = Vec::new();
        for chunk in tone(3_000, 0.3).chunks(1600) {
            match s.push(chunk) {
                Action::Partial(_) => partials += 1,
                Action::Final(u) => finals.push(u),
                Action::None => {}
            }
        }
        assert!(s.is_speaking());
        assert!(partials >= 1, "live text while talking");
        for chunk in tone(1_000, 0.0005).chunks(1600) {
            if let Action::Final(u) = s.push(chunk) {
                finals.push(u);
            }
        }
        assert_eq!(finals.len(), 1);
        assert!(finals[0].len() >= RATE * 3, "whole utterance kept");
        assert!(!s.is_speaking());
    }

    #[test]
    fn long_speech_is_split() {
        let mut s = UtteranceSplitter::default();
        let finals = tone(20_000, 0.3)
            .chunks(1600)
            .filter(|c| matches!(s.push(c), Action::Final(_)))
            .count();
        assert_eq!(finals, 2);
    }

    #[test]
    fn short_clicks_are_ignored() {
        let mut s = UtteranceSplitter::default();
        let mut v = tone(60, 0.5);
        v.extend(tone(1_500, 0.0));
        assert!(!matches!(s.push(&v), Action::Final(_)));
    }

    #[test]
    fn cleans_tags() {
        assert_eq!(
            clean_transcript(" [MUSIC] Hola  a todos (risas) "),
            "Hola a todos"
        );
    }
}
