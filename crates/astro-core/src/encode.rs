//! ffmpeg command lines for encoding, recording and streaming, plus parsing
//! of ffmpeg's machine-readable progress output.
//!
//! Pipeline (per canvas):
//!
//! ```text
//!  GPU compositor ──NV12──▶ stdin ┐
//!  audio mixer  ──f32 PCM──▶ tcp ─┼─▶ ffmpeg (encode) ──▶ file      (recording)
//!                                 └─▶ ffmpeg (encode) ──mpegts──▶ AstroStream fan-out
//!                                                        ├─▶ ffmpeg -c copy ─▶ rtmp://twitch
//!                                                        ├─▶ ffmpeg -c copy ─▶ rtmp://youtube
//!                                                        └─▶ ffmpeg -c copy ─▶ rtmps://kick
//! ```
//!
//! The stream is encoded once; each platform gets its own lightweight relay
//! process so one platform dropping never affects the others, and each one
//! reconnects on its own.

use serde::{Deserialize, Serialize};

/// Hardware or software video encoder family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EncoderKind {
    /// Pick the best available at start-up.
    Auto,
    X264,
    Nvenc,
    QuickSync,
    Amf,
    VideoToolbox,
    Vaapi,
}

impl EncoderKind {
    /// Preference order for `Auto`: hardware first, x264 last.
    pub const AUTO_ORDER: [EncoderKind; 6] = [
        EncoderKind::Nvenc,
        EncoderKind::QuickSync,
        EncoderKind::Amf,
        EncoderKind::VideoToolbox,
        EncoderKind::Vaapi,
        EncoderKind::X264,
    ];

    pub fn label(self) -> &'static str {
        match self {
            EncoderKind::Auto => "Auto",
            EncoderKind::X264 => "x264 (CPU)",
            EncoderKind::Nvenc => "NVIDIA NVENC",
            EncoderKind::QuickSync => "Intel QuickSync",
            EncoderKind::Amf => "AMD AMF",
            EncoderKind::VideoToolbox => "Apple VideoToolbox",
            EncoderKind::Vaapi => "VAAPI",
        }
    }

    pub fn is_hardware(self) -> bool {
        !matches!(self, EncoderKind::X264 | EncoderKind::Auto)
    }

    /// ffmpeg encoder name for a codec, if the family supports it.
    pub fn ffmpeg_name(self, codec: Codec) -> Option<&'static str> {
        use Codec::*;
        use EncoderKind::*;
        Some(match (self, codec) {
            (X264, H264) => "libx264",
            (X264, Hevc) => "libx265",
            (X264, Av1) => "libsvtav1",
            (Nvenc, H264) => "h264_nvenc",
            (Nvenc, Hevc) => "hevc_nvenc",
            (Nvenc, Av1) => "av1_nvenc",
            (QuickSync, H264) => "h264_qsv",
            (QuickSync, Hevc) => "hevc_qsv",
            (QuickSync, Av1) => "av1_qsv",
            (Amf, H264) => "h264_amf",
            (Amf, Hevc) => "hevc_amf",
            (Amf, Av1) => "av1_amf",
            (VideoToolbox, H264) => "h264_videotoolbox",
            (VideoToolbox, Hevc) => "hevc_videotoolbox",
            (Vaapi, H264) => "h264_vaapi",
            (Vaapi, Hevc) => "hevc_vaapi",
            (Vaapi, Av1) => "av1_vaapi",
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Codec {
    H264,
    Hevc,
    Av1,
}

/// Speed/quality trade-off, mapped to each encoder's own presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preset {
    Fast,
    Balanced,
    Quality,
}

/// Rate control.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum RateControl {
    /// Constant bitrate in kbit/s (what streaming platforms want).
    Cbr(u32),
    /// Constant quality (CRF/CQ ~ 14 best … 30 small); for recordings.
    Quality(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Container {
    Mp4,
    Mkv,
}

impl Container {
    pub fn extension(self) -> &'static str {
        match self {
            Container::Mp4 => "mp4",
            Container::Mkv => "mkv",
        }
    }
}

/// Raw video handed to ffmpeg on stdin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoFormat {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

impl VideoFormat {
    /// Bytes of one NV12 frame.
    pub fn nv12_frame_size(&self) -> usize {
        (self.width * self.height * 3 / 2) as usize
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoEncode {
    pub encoder: EncoderKind,
    pub codec: Codec,
    pub preset: Preset,
    pub rate: RateControl,
    pub keyint_s: u32,
}

/// Audio input for ffmpeg: f32 stereo PCM pushed by AstroStream over a
/// loopback TCP connection (works the same on every OS, unlike named pipes).
#[derive(Debug, Clone, PartialEq)]
pub struct AudioInput {
    pub port: u16,
    pub title: String,
}

const VAAPI_DEVICE: &str = "/dev/dri/renderD128";

fn s(v: impl ToString) -> String {
    v.to_string()
}

/// Global options that must appear before the inputs.
fn pre_input_args(enc: EncoderKind) -> Vec<String> {
    let mut a = vec![
        s("-hide_banner"),
        s("-loglevel"),
        s("warning"),
        s("-nostdin"),
    ];
    if enc == EncoderKind::Vaapi {
        a.extend([s("-vaapi_device"), s(VAAPI_DEVICE)]);
    }
    a
}

fn video_input_args(v: &VideoFormat) -> Vec<String> {
    vec![
        s("-f"),
        s("rawvideo"),
        s("-pix_fmt"),
        s("nv12"),
        s("-video_size"),
        format!("{}x{}", v.width, v.height),
        s("-framerate"),
        s(v.fps),
        s("-color_range"),
        s("tv"),
        s("-colorspace"),
        s("bt709"),
        s("-thread_queue_size"),
        s("64"),
        s("-i"),
        s("pipe:0"),
    ]
}

fn audio_input_args(a: &AudioInput) -> Vec<String> {
    vec![
        s("-f"),
        s("f32le"),
        s("-ar"),
        s(crate::audio::SAMPLE_RATE),
        s("-ac"),
        s("2"),
        s("-thread_queue_size"),
        s("1024"),
        s("-i"),
        format!("tcp://127.0.0.1:{}", a.port),
    ]
}

/// Encoder-specific video options.
pub fn video_codec_args(e: &VideoEncode, fps: u32) -> Vec<String> {
    let name = e
        .encoder
        .ffmpeg_name(e.codec)
        .or_else(|| EncoderKind::X264.ffmpeg_name(e.codec))
        .unwrap_or("libx264");
    let mut a = Vec::new();
    if e.encoder == EncoderKind::Vaapi {
        a.extend([s("-vf"), s("format=nv12,hwupload")]);
    }
    a.extend([s("-c:v"), s(name)]);
    let gop = (fps * e.keyint_s.max(1)).max(1);
    a.extend([s("-g"), s(gop)]);

    let (cbr, q) = match e.rate {
        RateControl::Cbr(k) => (Some(k), None),
        RateControl::Quality(q) => (None, Some(q)),
    };
    let bitrate = |k: u32| {
        vec![
            s("-b:v"),
            format!("{k}k"),
            s("-maxrate"),
            format!("{k}k"),
            s("-bufsize"),
            format!("{}k", k * 2),
        ]
    };

    match e.encoder {
        EncoderKind::X264 | EncoderKind::Auto => {
            let preset = match e.preset {
                Preset::Fast => "superfast",
                Preset::Balanced => "veryfast",
                Preset::Quality => "faster",
            };
            a.extend([s("-preset"), s(preset)]);
            if e.codec == Codec::H264 {
                a.extend([s("-profile:v"), s("high")]);
            }
            if let Some(k) = cbr {
                a.extend(bitrate(k));
                if e.codec == Codec::H264 {
                    a.extend([s("-x264-params"), s("nal-hrd=cbr:force-cfr=1")]);
                }
            }
            if let Some(q) = q {
                a.extend([s("-crf"), s(q)]);
            }
        }
        EncoderKind::Nvenc => {
            let preset = match e.preset {
                Preset::Fast => "p2",
                Preset::Balanced => "p4",
                Preset::Quality => "p6",
            };
            a.extend([s("-preset"), s(preset), s("-tune"), s("hq")]);
            if let Some(k) = cbr {
                a.extend([s("-rc"), s("cbr")]);
                a.extend(bitrate(k));
            }
            if let Some(q) = q {
                a.extend([s("-rc"), s("vbr"), s("-cq"), s(q), s("-b:v"), s("0")]);
            }
        }
        EncoderKind::QuickSync => {
            let preset = match e.preset {
                Preset::Fast => "veryfast",
                Preset::Balanced => "medium",
                Preset::Quality => "slower",
            };
            a.extend([s("-preset"), s(preset)]);
            if let Some(k) = cbr {
                a.extend(bitrate(k));
            }
            if let Some(q) = q {
                a.extend([s("-global_quality"), s(q)]);
            }
        }
        EncoderKind::Amf => {
            let quality = match e.preset {
                Preset::Fast => "speed",
                Preset::Balanced => "balanced",
                Preset::Quality => "quality",
            };
            a.extend([s("-quality"), s(quality)]);
            if let Some(k) = cbr {
                a.extend([s("-rc"), s("cbr")]);
                a.extend(bitrate(k));
            }
            if let Some(q) = q {
                a.extend([s("-rc"), s("cqp"), s("-qp_i"), s(q), s("-qp_p"), s(q + 2)]);
            }
        }
        EncoderKind::VideoToolbox => {
            a.extend([s("-realtime"), s("1")]);
            if let Some(k) = cbr {
                a.extend(bitrate(k));
            }
            if let Some(q) = q {
                // VideoToolbox has no portable CQ mode: use a generous bitrate.
                let k = quality_to_kbps(q);
                a.extend([s("-b:v"), format!("{k}k")]);
            }
        }
        EncoderKind::Vaapi => {
            if let Some(k) = cbr {
                a.extend([s("-rc_mode"), s("CBR")]);
                a.extend(bitrate(k));
            }
            if let Some(q) = q {
                a.extend([s("-rc_mode"), s("CQP"), s("-qp"), s(q)]);
            }
        }
    }
    a.extend([
        s("-color_primaries"),
        s("bt709"),
        s("-color_trc"),
        s("bt709"),
        s("-colorspace"),
        s("bt709"),
        s("-color_range"),
        s("tv"),
    ]);
    a
}

/// Rough bitrate for a quality value (used where CQ isn't available).
pub fn quality_to_kbps(q: u32) -> u32 {
    // q=18 → ~40 Mbit/s, q=23 → ~20 Mbit/s, q=28 → ~10 Mbit/s at 1080p.
    let q = q.clamp(10, 40) as f32;
    (40_000.0 * 2f32.powf((18.0 - q) / 5.0)) as u32
}

fn audio_codec_args(tracks: usize, kbps: u32) -> Vec<String> {
    let mut a = vec![s("-c:a"), s("aac"), s("-b:a"), format!("{kbps}k")];
    if tracks == 0 {
        a = vec![s("-an")];
    }
    a
}

fn map_args(audio: &[AudioInput]) -> Vec<String> {
    let mut a = vec![s("-map"), s("0:v:0")];
    for (i, _) in audio.iter().enumerate() {
        a.extend([s("-map"), format!("{}:a:0", i + 1)]);
    }
    for (i, t) in audio.iter().enumerate() {
        // `title` for MKV, `handler_name` is what MP4 keeps.
        a.extend([format!("-metadata:s:a:{i}"), format!("title={}", t.title)]);
        a.extend([
            format!("-metadata:s:a:{i}"),
            format!("handler_name={}", t.title),
        ]);
    }
    a
}

fn progress_args() -> Vec<String> {
    vec![
        s("-stats_period"),
        s("1"),
        s("-progress"),
        s("pipe:2"),
        s("-nostats"),
    ]
}

/// Recording: encode and write a crash-safe file.
///
/// MP4 is written as fragmented MP4 (playable even if the app or PC crashes
/// mid-recording) to `path`; call [`finalize_mp4_args`] after a clean stop to
/// turn it into a regular, editor-friendly MP4. MKV is crash-safe as is.
pub fn record_args(
    video: &VideoFormat,
    audio: &[AudioInput],
    enc: &VideoEncode,
    audio_kbps: u32,
    container: Container,
    path: &str,
) -> Vec<String> {
    let mut a = pre_input_args(enc.encoder);
    a.extend(video_input_args(video));
    for t in audio {
        a.extend(audio_input_args(t));
    }
    a.extend(map_args(audio));
    a.extend(video_codec_args(enc, video.fps));
    a.extend(audio_codec_args(audio.len(), audio_kbps));
    a.extend(progress_args());
    match container {
        Container::Mp4 => a.extend([
            s("-movflags"),
            s("+frag_keyframe+empty_moov+default_base_moof"),
            s("-f"),
            s("mp4"),
        ]),
        Container::Mkv => a.extend([s("-f"), s("matroska")]),
    }
    a.extend([s("-y"), s(path)]);
    a
}

/// Length of one replay-buffer segment in seconds.
pub const REPLAY_SEGMENT_S: u32 = 2;

/// Replay buffer: encodes continuously into short MPEG-TS segments that
/// overwrite each other in a ring (`seg000.ts`…), listing finished ones in
/// `segments.csv`. Saving joins the newest ones (see [`replay_save_args`]).
pub fn replay_args(
    video: &VideoFormat,
    audio: &AudioInput,
    enc: &VideoEncode,
    audio_kbps: u32,
    dir: &str,
    seconds: u32,
) -> Vec<String> {
    let mut a = pre_input_args(enc.encoder);
    a.extend(video_input_args(video));
    a.extend(audio_input_args(audio));
    a.extend(map_args(std::slice::from_ref(audio)));
    a.extend(video_codec_args(enc, video.fps));
    a.extend(audio_codec_args(1, audio_kbps));
    a.extend(progress_args());
    // Keyframe at every segment boundary so segments can be joined cleanly.
    let wrap = seconds.div_ceil(REPLAY_SEGMENT_S) + 3;
    let sep = if dir.contains('\\') { '\\' } else { '/' };
    a.extend([
        s("-force_key_frames"),
        format!("expr:gte(t,n_forced*{REPLAY_SEGMENT_S})"),
        s("-f"),
        s("segment"),
        s("-segment_time"),
        s(REPLAY_SEGMENT_S),
        s("-segment_format"),
        s("mpegts"),
        s("-segment_wrap"),
        s(wrap),
        s("-segment_list"),
        format!("{dir}{sep}segments.csv"),
        s("-segment_list_type"),
        s("csv"),
        s("-reset_timestamps"),
        s("1"),
        s("-y"),
        format!("{dir}{sep}seg%03d.ts"),
    ]);
    a
}

/// Picks the newest finished segments covering `seconds` from the CSV
/// segment list (lines `file,start,end`; with a ring, names repeat — the
/// last occurrence is the newest).
pub fn replay_pick(csv: &str, seconds: u32) -> Vec<String> {
    let names: Vec<&str> = csv
        .lines()
        .filter_map(|l| l.split(',').next())
        .map(|n| n.trim().trim_matches('"'))
        .filter(|n| !n.is_empty())
        .collect();
    let want = seconds.div_ceil(REPLAY_SEGMENT_S).max(1) as usize;
    let mut out: Vec<String> = Vec::new();
    for n in names.iter().rev() {
        if out.iter().any(|o| o == n) {
            break; // wrapped around: older than everything we have
        }
        out.push(n.to_string());
        if out.len() == want {
            break;
        }
    }
    out.reverse();
    out
}

/// Joins segments listed in a concat file into an MP4.
pub fn replay_save_args(concat_list: &str, dst: &str) -> Vec<String> {
    vec![
        s("-hide_banner"),
        s("-loglevel"),
        s("error"),
        s("-nostdin"),
        s("-f"),
        s("concat"),
        s("-safe"),
        s("0"),
        s("-i"),
        s(concat_list),
        s("-c"),
        s("copy"),
        s("-bsf:a"),
        s("aac_adtstoasc"),
        s("-movflags"),
        s("+faststart"),
        s("-y"),
        s(dst),
    ]
}

/// Remux a fragmented recording into a normal MP4 with the index up front.
pub fn finalize_mp4_args(src: &str, dst: &str) -> Vec<String> {
    vec![
        s("-hide_banner"),
        s("-loglevel"),
        s("error"),
        s("-nostdin"),
        s("-i"),
        s(src),
        s("-map"),
        s("0"),
        s("-c"),
        s("copy"),
        s("-movflags"),
        s("+faststart"),
        s("-y"),
        s(dst),
    ]
}

/// Live encoder: one encode, MPEG-TS on stdout for the relay fan-out.
pub fn stream_encoder_args(
    video: &VideoFormat,
    audio: &AudioInput,
    enc: &VideoEncode,
    audio_kbps: u32,
) -> Vec<String> {
    let mut a = pre_input_args(enc.encoder);
    a.extend(video_input_args(video));
    a.extend(audio_input_args(audio));
    a.extend(map_args(std::slice::from_ref(audio)));
    a.extend(video_codec_args(enc, video.fps));
    // Two B-frames max keeps every platform happy.
    a.extend([s("-bf"), s("2")]);
    a.extend(audio_codec_args(1, audio_kbps));
    a.extend([s("-ar"), s("48000")]);
    a.extend(progress_args());
    a.extend([
        s("-bsf:v"),
        s("dump_extra=freq=keyframe"),
        s("-f"),
        s("mpegts"),
        s("-mpegts_flags"),
        s("+resend_headers"),
        s("-muxdelay"),
        s("0"),
        s("pipe:1"),
    ]);
    a
}

/// Relay: copy the shared MPEG-TS stream to one RTMP(S) destination.
pub fn relay_args(url: &str) -> Vec<String> {
    let mut a = vec![
        s("-hide_banner"),
        // Joining mid-GOP logs harmless decoder warnings; keep only errors.
        s("-loglevel"),
        s("error"),
        s("-nostdin"),
        s("-fflags"),
        s("+genpts+discardcorrupt"),
        s("-f"),
        s("mpegts"),
        s("-i"),
        s("pipe:0"),
        s("-map"),
        s("0:v:0"),
        s("-map"),
        s("0:a:0"),
        s("-c"),
        s("copy"),
    ];
    a.extend(progress_args());
    a.extend([
        s("-f"),
        s("flv"),
        s("-flvflags"),
        s("no_duration_filesize"),
        s(url),
    ]);
    a
}

/// Tiny test encode used to detect which hardware encoders really work on
/// this machine (an encoder can be compiled in but have no device).
pub fn probe_encoder_args(kind: EncoderKind, codec: Codec) -> Option<Vec<String>> {
    let name = kind.ffmpeg_name(codec)?;
    let mut a = vec![s("-hide_banner"), s("-loglevel"), s("error"), s("-nostdin")];
    if kind == EncoderKind::Vaapi {
        a.extend([s("-vaapi_device"), s(VAAPI_DEVICE)]);
    }
    a.extend([
        s("-f"),
        s("lavfi"),
        s("-i"),
        s("color=c=black:s=640x360:r=30"),
        s("-frames:v"),
        s("15"),
    ]);
    if kind == EncoderKind::Vaapi {
        a.extend([s("-vf"), s("format=nv12,hwupload")]);
    } else {
        a.extend([s("-pix_fmt"), s("nv12")]);
    }
    a.extend([s("-c:v"), s(name), s("-f"), s("null"), s("-")]);
    Some(a)
}

/// Live statistics parsed from `-progress` output.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    pub frame: u64,
    pub fps: f32,
    pub bitrate_kbps: f32,
    pub total_size: u64,
    pub out_time_us: i64,
    pub dup_frames: u64,
    pub drop_frames: u64,
    pub speed: f32,
    pub ended: bool,
}

/// Feeds ffmpeg `-progress` lines; returns `true` when a full report has
/// been assembled (on each `progress=` line).
#[derive(Default)]
pub struct ProgressParser {
    cur: Progress,
}

impl ProgressParser {
    /// Returns Some(report) when the line completes a block. Lines that are
    /// not `key=value` are ignored (they are log messages).
    pub fn feed(&mut self, line: &str) -> Option<Progress> {
        let (k, v) = line.trim().split_once('=')?;
        let v = v.trim();
        match k {
            "frame" => self.cur.frame = v.parse().unwrap_or(self.cur.frame),
            "fps" => self.cur.fps = v.parse().unwrap_or(self.cur.fps),
            "bitrate" => {
                self.cur.bitrate_kbps = v
                    .trim_end_matches("kbits/s")
                    .trim()
                    .parse()
                    .unwrap_or(self.cur.bitrate_kbps)
            }
            "total_size" => self.cur.total_size = v.parse().unwrap_or(self.cur.total_size),
            "out_time_us" => self.cur.out_time_us = v.parse().unwrap_or(self.cur.out_time_us),
            "dup_frames" => self.cur.dup_frames = v.parse().unwrap_or(0),
            "drop_frames" => self.cur.drop_frames = v.parse().unwrap_or(0),
            "speed" => self.cur.speed = v.trim_end_matches('x').parse().unwrap_or(0.0),
            "progress" => {
                self.cur.ended = v == "end";
                return Some(self.cur.clone());
            }
            _ => {}
        }
        None
    }
}

/// Whether a stderr line from ffmpeg looks like a progress key/value line.
pub fn is_progress_line(line: &str) -> bool {
    let Some((k, _)) = line.split_once('=') else {
        return false;
    };
    !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// File name for a new recording, e.g. `AstroStream 2026-12-18 21-04-05.mp4`.
pub fn recording_file_name(
    date: (i32, u32, u32),
    time: (u32, u32, u32),
    suffix: &str,
    container: Container,
) -> String {
    format!(
        "AstroStream {:04}-{:02}-{:02} {:02}-{:02}-{:02}{}.{}",
        date.0,
        date.1,
        date.2,
        time.0,
        time.1,
        time.2,
        suffix,
        container.extension()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(kind: EncoderKind, rate: RateControl) -> VideoEncode {
        VideoEncode {
            encoder: kind,
            codec: Codec::H264,
            preset: Preset::Balanced,
            rate,
            keyint_s: 2,
        }
    }

    fn has_pair(a: &[String], k: &str, v: &str) -> bool {
        a.windows(2).any(|w| w[0] == k && w[1] == v)
    }

    const V: VideoFormat = VideoFormat {
        width: 1920,
        height: 1080,
        fps: 60,
    };

    #[test]
    fn nv12_size() {
        assert_eq!(V.nv12_frame_size(), 1920 * 1080 * 3 / 2);
    }

    #[test]
    fn x264_cbr_stream() {
        let a = video_codec_args(&enc(EncoderKind::X264, RateControl::Cbr(6000)), 60);
        assert!(has_pair(&a, "-c:v", "libx264"));
        assert!(has_pair(&a, "-b:v", "6000k"));
        assert!(has_pair(&a, "-maxrate", "6000k"));
        assert!(has_pair(&a, "-g", "120"));
    }

    #[test]
    fn every_hardware_family_has_h264() {
        for k in EncoderKind::AUTO_ORDER {
            assert!(k.ffmpeg_name(Codec::H264).is_some(), "{k:?}");
            let a = video_codec_args(&enc(k, RateControl::Cbr(4500)), 30);
            assert!(a.iter().any(|x| x.contains("4500k")), "{k:?} lacks bitrate");
            let a = video_codec_args(&enc(k, RateControl::Quality(20)), 30);
            assert!(
                !a.iter().any(|x| x == "-maxrate"),
                "{k:?} quality mode is not CBR"
            );
        }
        assert_eq!(EncoderKind::VideoToolbox.ffmpeg_name(Codec::Av1), None);
    }

    #[test]
    fn vaapi_uploads_frames() {
        let e = enc(EncoderKind::Vaapi, RateControl::Cbr(6000));
        let a = record_args(&V, &[], &e, 160, Container::Mkv, "out.mkv");
        assert!(has_pair(&a, "-vaapi_device", VAAPI_DEVICE));
        assert!(has_pair(&a, "-vf", "format=nv12,hwupload"));
        let dev = a.iter().position(|x| x == "-vaapi_device").unwrap();
        let input = a.iter().position(|x| x == "-i").unwrap();
        assert!(dev < input, "device must be declared before inputs");
    }

    #[test]
    fn recording_maps_all_tracks_and_is_crash_safe() {
        let audio = vec![
            AudioInput {
                port: 4000,
                title: "Mix".into(),
            },
            AudioInput {
                port: 4001,
                title: "Mic".into(),
            },
        ];
        let e = enc(EncoderKind::Nvenc, RateControl::Quality(20));
        let a = record_args(&V, &audio, &e, 192, Container::Mp4, "/tmp/x.mp4");
        assert!(has_pair(&a, "-i", "pipe:0"));
        assert!(has_pair(&a, "-i", "tcp://127.0.0.1:4000"));
        assert!(has_pair(&a, "-i", "tcp://127.0.0.1:4001"));
        assert!(has_pair(&a, "-map", "2:a:0"));
        assert!(has_pair(&a, "-metadata:s:a:1", "title=Mic"));
        assert!(a.iter().any(|x| x.contains("frag_keyframe")));
        assert_eq!(a.last().unwrap(), "/tmp/x.mp4");
        assert!(has_pair(&a, "-video_size", "1920x1080"));
        assert!(has_pair(&a, "-pix_fmt", "nv12"));
    }

    #[test]
    fn stream_encoder_outputs_mpegts_to_stdout() {
        let a = stream_encoder_args(
            &V,
            &AudioInput {
                port: 5000,
                title: "Mix".into(),
            },
            &enc(EncoderKind::X264, RateControl::Cbr(6000)),
            160,
        );
        assert!(has_pair(&a, "-f", "mpegts"));
        assert_eq!(a.last().unwrap(), "pipe:1");
        assert!(has_pair(&a, "-bsf:v", "dump_extra=freq=keyframe"));
    }

    #[test]
    fn relay_copies_to_flv() {
        let a = relay_args("rtmp://live.twitch.tv/app/key");
        assert!(has_pair(&a, "-c", "copy"));
        assert!(has_pair(&a, "-f", "flv"));
        assert_eq!(a.last().unwrap(), "rtmp://live.twitch.tv/app/key");
    }

    #[test]
    fn finalize_is_stream_copy() {
        let a = finalize_mp4_args("a.mp4", "b.mp4");
        assert!(has_pair(&a, "-c", "copy"));
        assert!(has_pair(&a, "-movflags", "+faststart"));
    }

    #[test]
    fn probe_args() {
        let a = probe_encoder_args(EncoderKind::Nvenc, Codec::H264).unwrap();
        assert!(has_pair(&a, "-c:v", "h264_nvenc"));
        assert!(probe_encoder_args(EncoderKind::VideoToolbox, Codec::Av1).is_none());
    }

    #[test]
    fn parses_progress_blocks() {
        let mut p = ProgressParser::default();
        let text = "frame=120\nfps=59.94\nbitrate=6012.3kbits/s\ntotal_size=1234\nout_time_us=2000000\ndup_frames=1\ndrop_frames=3\nspeed=1.00x\nprogress=continue\n";
        let mut got = None;
        for l in text.lines() {
            if let Some(r) = p.feed(l) {
                got = Some(r);
            }
        }
        let r = got.unwrap();
        assert_eq!(r.frame, 120);
        assert!((r.fps - 59.94).abs() < 1e-3);
        assert!((r.bitrate_kbps - 6012.3).abs() < 1e-2);
        assert_eq!(r.drop_frames, 3);
        assert!(!r.ended);
        assert!(p.feed("progress=end").unwrap().ended);
        assert!(p.feed("[flv @ 0x1] Failed to connect").is_none());
        assert!(is_progress_line("out_time_us=5"));
        assert!(!is_progress_line("[tcp @ 0x55] Connection refused"));
    }

    #[test]
    fn replay_buffer_args_and_picking() {
        let a = replay_args(
            &V,
            &AudioInput {
                port: 1,
                title: "Mix".into(),
            },
            &enc(EncoderKind::X264, RateControl::Quality(20)),
            160,
            "/tmp/rb",
            30,
        );
        assert!(has_pair(&a, "-f", "segment"));
        assert!(has_pair(&a, "-segment_wrap", "18"));
        assert!(has_pair(&a, "-segment_list", "/tmp/rb/segments.csv"));
        assert_eq!(a.last().unwrap(), "/tmp/rb/seg%03d.ts");
        let csv = "seg000.ts,0,2\nseg001.ts,0,2\nseg002.ts,0,2\nseg000.ts,0,2\nseg001.ts,0,2\n";
        // Ring wrapped: newest are 002 (old round) then 000, 001.
        assert_eq!(replay_pick(csv, 4), vec!["seg000.ts", "seg001.ts"]);
        assert_eq!(
            replay_pick(csv, 60),
            vec!["seg002.ts", "seg000.ts", "seg001.ts"]
        );
        assert!(replay_pick("", 10).is_empty());
        let s = replay_save_args("list.txt", "out.mp4");
        assert!(has_pair(&s, "-f", "concat") && has_pair(&s, "-c", "copy"));
    }

    #[test]
    fn quality_bitrates_are_sane() {
        assert!(quality_to_kbps(18) > quality_to_kbps(23));
        assert_eq!(quality_to_kbps(18), 40_000);
    }

    #[test]
    fn file_names() {
        assert_eq!(
            recording_file_name((2026, 12, 18), (9, 5, 7), "", Container::Mp4),
            "AstroStream 2026-12-18 09-05-07.mp4"
        );
        assert_eq!(
            recording_file_name((2026, 1, 2), (3, 4, 5), " vertical", Container::Mkv),
            "AstroStream 2026-01-02 03-04-05 vertical.mkv"
        );
    }
}
