# Third-party notices

AstroStream itself is MIT licensed (see `LICENSE`). It bundles or uses:

| Component | License | Notes |
|---|---|---|
| [Inter](https://github.com/rsms/inter) font | SIL Open Font License 1.1 | `crates/astrostream/assets/fonts/` (Private Use Area glyphs removed, see README there) |
| [Phosphor Icons](https://phosphoricons.com) via `egui-phosphor` | MIT | UI icons |
| Noto Emoji (monochrome) via `epaint_default_fonts` | SIL Open Font License 1.1 | emoji fallback |
| [MediaPipe Selfie Segmenter](https://ai.google.dev/edge/mediapipe/solutions/vision/image_segmenter) | Apache License 2.0 | background removal model, `crates/astrostream/assets/models/` (last layer moved into Rust code) |
| [RNNoise](https://github.com/xiph/rnnoise) via `nnnoiseless` | BSD-3-Clause | noise suppression |
| [whisper.cpp](https://github.com/ggml-org/whisper.cpp) via `whisper-rs` | MIT | local live captions (models are downloaded by the user) |
| [tract](https://github.com/sonos/tract) | MIT / Apache-2.0 | on-device inference |
| [egui / eframe / wgpu](https://github.com/emilk/egui) | MIT / Apache-2.0 | UI and GPU |
| [FFmpeg](https://ffmpeg.org) | GPL v3 (BtbN "gpl" builds) | **separate program**, shipped next to AstroStream in release archives (`ffmpeg/`, with its license). Source: https://github.com/FFmpeg/FFmpeg, build scripts: https://github.com/BtbN/FFmpeg-Builds |

All other Rust dependencies are listed in `Cargo.lock`; they are MIT, Apache-2.0, BSD or similarly permissive.
