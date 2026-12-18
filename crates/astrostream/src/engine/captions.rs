//! Live captions with whisper.cpp, entirely on this computer.
//!
//! The mixer taps one audio source (usually the microphone) as 48 kHz mono;
//! this worker resamples to 16 kHz, splits speech into utterances and
//! transcribes them. Partial text appears while you speak and settles when
//! you pause. Nothing is uploaded anywhere.

use astro_core::captions::{clean_transcript, downsample_48k, Action, UtteranceSplitter};
use crossbeam_channel::Receiver;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct CaptionWorker {
    stop: Arc<AtomicBool>,
    pub key: (u64, String, String),
    pub status: Arc<Mutex<String>>,
}

impl Drop for CaptionWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// Whether this build includes the speech model runtime.
pub const AVAILABLE: bool = cfg!(feature = "captions");

impl CaptionWorker {
    pub fn start(
        audio_id: u64,
        model: String,
        language: String,
        rx: Receiver<Vec<f32>>,
        out: Arc<Mutex<String>>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(String::from("loading model…")));
        {
            let (stop, status, model, language) = (
                stop.clone(),
                status.clone(),
                model.clone(),
                language.clone(),
            );
            std::thread::Builder::new()
                .name("captions".into())
                .spawn(move || run(&model, &language, rx, out, stop, status))
                .ok();
        }
        Self {
            stop,
            key: (audio_id, model, language),
            status,
        }
    }
}

#[cfg(feature = "captions")]
struct Model {
    state: whisper_rs::WhisperState,
    language: String,
    threads: i32,
}

#[cfg(feature = "captions")]
impl Model {
    fn load(path: &str, language: &str) -> Result<Self, String> {
        static HOOKS: std::sync::Once = std::sync::Once::new();
        HOOKS.call_once(whisper_rs::install_logging_hooks);
        let ctx = whisper_rs::WhisperContext::new_with_params(
            path,
            whisper_rs::WhisperContextParameters::default(),
        )
        .map_err(|e| format!("model: {e}"))?;
        let state = ctx.create_state().map_err(|e| e.to_string())?;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(1, 4) as i32;
        Ok(Self {
            state,
            language: language.to_string(),
            threads,
        })
    }

    fn transcribe(&mut self, samples: &[f32]) -> Result<String, String> {
        use whisper_rs::{FullParams, SamplingStrategy};
        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        let lang = if self.language.is_empty() || self.language == "auto" {
            None
        } else {
            Some(self.language.as_str())
        };
        p.set_language(lang.or(Some("auto")));
        p.set_n_threads(self.threads);
        p.set_no_context(true);
        p.set_single_segment(true);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_special(false);
        p.set_print_timestamps(false);
        p.set_suppress_blank(true);
        p.set_no_speech_thold(0.6);
        self.state.full(p, samples).map_err(|e| e.to_string())?;
        let mut text = String::new();
        for seg in self.state.as_iter() {
            if let Ok(t) = seg.to_str_lossy() {
                text.push_str(&t);
            }
        }
        Ok(clean_transcript(&text))
    }
}

#[cfg(not(feature = "captions"))]
struct Model;

#[cfg(not(feature = "captions"))]
impl Model {
    fn load(_: &str, _: &str) -> Result<Self, String> {
        Err("this build of AstroStream has no captions support".into())
    }
    fn transcribe(&mut self, _: &[f32]) -> Result<String, String> {
        Ok(String::new())
    }
}

fn run(
    model_path: &str,
    language: &str,
    rx: Receiver<Vec<f32>>,
    out: Arc<Mutex<String>>,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<String>>,
) {
    if model_path.trim().is_empty() {
        *status.lock() = "choose a speech model in Settings → General".into();
        return;
    }
    let mut model = match Model::load(model_path, language) {
        Ok(m) => m,
        Err(e) => {
            log::warn!("captions: {e}");
            *status.lock() = e;
            return;
        }
    };
    *status.lock() = "listening".into();
    let mut splitter = UtteranceSplitter::default();
    let mut pcm16 = Vec::new();
    let mut last_final = String::new();
    let mut last_change = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        let block = match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(b) => b,
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                // Clear captions a while after the last line.
                if !splitter.is_speaking()
                    && last_change.elapsed() > Duration::from_secs(6)
                    && !out.lock().is_empty()
                {
                    out.lock().clear();
                }
                continue;
            }
            Err(_) => break,
        };
        pcm16.clear();
        downsample_48k(&block, &mut pcm16);
        // Drain whatever else is queued so we never fall behind real time.
        for more in rx.try_iter() {
            downsample_48k(&more, &mut pcm16);
        }
        match splitter.push(&pcm16) {
            Action::Partial(u) => {
                if let Ok(t) = model.transcribe(&u) {
                    if !t.is_empty() {
                        *out.lock() = t;
                        last_change = Instant::now();
                    }
                }
            }
            Action::Final(u) => match model.transcribe(&u) {
                Ok(t) if !t.is_empty() => {
                    last_final = t.clone();
                    *out.lock() = t;
                    last_change = Instant::now();
                }
                Ok(_) => {}
                Err(e) => *status.lock() = e,
            },
            Action::None => {}
        }
        if !splitter.is_speaking() && last_change.elapsed() > Duration::from_secs(6) {
            out.lock().clear();
            let _ = &last_final;
        }
    }
}

#[cfg(all(test, feature = "captions"))]
mod tests {
    /// Loads whisper.cpp's tiny test model if present (CI downloads it) and
    /// runs one transcription end to end.
    #[test]
    fn whisper_pipeline_runs() {
        let Ok(path) = std::env::var("ASTRO_TEST_WHISPER_MODEL") else {
            eprintln!("ASTRO_TEST_WHISPER_MODEL not set; skipping");
            return;
        };
        let mut m = super::Model::load(&path, "en").expect("model loads");
        let samples = vec![0.0f32; 16_000];
        m.transcribe(&samples).expect("transcription runs");
    }
}
