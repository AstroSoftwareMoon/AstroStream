<p align="center"><img src="docs/images/banner.png" alt="AstroStream" width="100%"></p>

<p align="center">
  <a href="https://github.com/AstroSoftwareMoon/AstroStream/actions/workflows/ci.yml"><img src="https://github.com/AstroSoftwareMoon/AstroStream/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/AstroSoftwareMoon/AstroStream/releases/latest"><img src="https://img.shields.io/github/v/release/AstroSoftwareMoon/AstroStream?color=ff1493&label=download" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/platforms-Windows%20%7C%20Linux-9628ff" alt="Windows | Linux">
  <img src="https://img.shields.io/badge/license-MIT-34d399" alt="MIT">
  <img src="https://img.shields.io/badge/telemetry-none-34d399" alt="No telemetry">
</p>

<p align="center"><b>Free, light and private live streaming & screen recording studio, written in Rust.</b><br>
No account. No telemetry. No ads. No cloud. Everything runs on your computer.<br>
<a href="README.es.md">Leer en español</a></p>

<p align="center"><img src="docs/images/demo.gif" alt="AstroStream demo: scenes, transitions, alerts, chat and going live to four platforms" width="100%"></p>

## Why AstroStream

OBS is powerful but intimidating, and the features streamers ask for most —
**vertical video, multistream, alerts** — are plugins that break on updates.
Streamlabs is easier but heavier and puts features behind a subscription.
AstroStream was designed from [that research](docs/RESEARCH.md):

- **Opens in ~0.3 s** and costs almost nothing while idle: the GPU composites
  scenes, nothing is redrawn when nothing changes, and sources only run while
  they are visible.
- **Zero-config first run**: your screen, microphone and desktop audio are
  already set up, the best hardware encoder is picked for you. Press Record.
- **Multistream built in**: Twitch, YouTube, Kick, TikTok and your own server
  at the same time, one encode shared by every platform, each one reconnecting
  on its own.
- **Vertical 9:16 built in**: one set of sources, two layouts, record and
  stream both at once.
- **Alerts, chat and an AI co-host built in**, no alert website, no account.
- **Extensions that don't break**: plugins are separate programs talking a
  versioned protocol, so an update can't break them and a crash can't take
  the app down.

## Install in under a minute

**Windows**
1. Download `AstroStream-…-windows-x64.zip` from [Releases](https://github.com/AstroSoftwareMoon/AstroStream/releases/latest).
2. Unzip it and run `AstroStream.exe`. ffmpeg is included.

**Linux** (x86-64, X11 or XWayland)
```sh
tar xf AstroStream-*-linux-x64.tar.gz && cd AstroStream-*-linux-x64
./install.sh        # optional: adds it to your app menu (~/.local)
./astrostream       # or just run it from here
```

That's it — no sign-up, no wizard. Your recordings go to `Videos/AstroStream`.

## Features

<table>
<tr><td width="50%">

**🎬 Capture & scenes**
- Screen, window, webcam / HDMI capture card, video file, image, text, color, browser
- Unlimited scenes, drag & resize with snapping, crop, opacity, mirror
- Transitions: cut, fade, slide, slide up, wipe
- Studio mode: edit the preview, send it live with one click (or <kbd>Space</kbd>)

**🎙️ Audio**
- Mixer with real-time stereo meters and peak hold
- Gain, **RNNoise noise suppression**, noise gate, compressor, 3-band EQ
- Monitoring (incl. "monitor only"), sync offset, 6 recording tracks
- Clock-locked resampling: audio never drifts away from video

**⏺️ Recording**
- MP4 (crash-safe: fragmented while recording, finalized on stop) or MKV
- Separate audio tracks (mix + each source)
- NVENC, QuickSync, AMF, VAAPI, VideoToolbox, x264 — detected automatically

</td><td width="50%">

**📡 Streaming**
- Twitch, YouTube, Kick, Facebook, TikTok, any RTMP/RTMPS server
- **All at once**: one encode per canvas/bitrate, one relay per platform
- Per-platform bitrate, live on/off switch, auto-reconnect with status

**📱 Vertical 9:16**
- Second canvas with its own layout of the same sources
- Record 16:9 + 9:16 together, stream TikTok vertical while Twitch gets 16:9

**🔔 Alerts, chat & AI**
- Native alerts (no browser): subs, resubs, gifts, raids, bits, custom — with sound, templates and filters
- Chat panel: Twitch chat read anonymously, several channels at once
- **AI co-host**: Ollama (local), ChatGPT, Claude or any OpenAI-compatible server — summarize chat, answer questions, title ideas

**🪄 Advanced**
- **Background removal without green screen** (local ML): remove, blur or replace
- **Live captions** generated locally with whisper.cpp
- **Replay buffer**: keep the last 5–600 s and save the highlight with one click or a hotkey
- Global hotkeys, **quick panel for your phone**, local control API
- 10 bundled extensions (clock, countdown, sub goal, chat on screen, chat commands, now playing, auto-BRB, uptime, credits, webhook alerts)
- English & Spanish UI (follows your system language)

</td></tr>
</table>

## Screenshots

<p align="center"><img src="docs/images/main.png" alt="Main window with live overlays, chat and AI co-host" width="100%"></p>

| | |
|---|---|
| <img src="docs/images/multistream.png" alt="Live on four platforms with per-platform status"> | <img src="docs/images/vertical.png" alt="16:9 and 9:16 canvases side by side"> |
| **Multistream** — four platforms, live status and on/off per platform | **Vertical** — 16:9 and 9:16 from the same sources |
| <img src="docs/images/studio.png" alt="Studio mode"> | <img src="docs/images/alerts.png" alt="Native alert settings with templates"> |
| **Studio mode** — preview, transition, program | **Alerts** — templates, filters, sounds, test buttons |
| <img src="docs/images/ai.png" alt="AI assistant settings"> | <img src="docs/images/quick-panel.png" alt="Quick panel on a phone" height="420"> |
| **AI co-host** — local or cloud, your choice | **Quick panel** — scenes, audio, destinations and chat on your phone |
| <img src="docs/images/destinations.png" alt="Destinations settings"> | <img src="docs/images/plugins.png" alt="Bundled extensions"> |
| **Destinations** — one click for Twitch + YouTube + Kick + TikTok | **Extensions** — ten included, enable with one switch |

## Honest comparison

| | **AstroStream** | **OBS Studio** | **Streamlabs Desktop** |
|---|---|---|---|
| Price | Free, MIT | Free, GPL | Free + Ultra subscription |
| Account / telemetry | None / none | None / none | Account required for most features |
| Platforms | Windows, Linux | Windows, macOS, Linux | Windows, macOS |
| First run | Ready to record, nothing to configure | Auto-config wizard | Guided setup + login |
| Multistream | Built in, per-platform reconnect | Plugin | Ultra (paid) |
| Vertical 9:16 canvas | Built in | Plugin (Aitum Vertical) | Built in (dual output) |
| Alerts | Native, no website | Browser source + web service | Built in (cloud) |
| Chat panel | Built in (Twitch) | Browser dock | Built in |
| Plugins | Out-of-process, any language, stable protocol | Huge ecosystem, native C/C++, can break on updates | App store (some paid) |
| Background removal, live captions, AI co-host | Built in, all local-capable | Plugins | Check their current plan |
| Replay buffer | Built in | Built in | Built in |
| Maturity | **New (v0.1)** | 10+ years, battle-tested | Mature |

**Where OBS still wins today:** macOS builds, Wayland/PipeWire capture, NDI,
scripting depth and a decade of
plugins and tutorials. **Where Streamlabs wins:** cloud themes, tipping
integrations and follower alerts out of the box (Twitch only shows follows to
logged-in apps; AstroStream reads chat anonymously, so follows come from
extensions such as the webhook bridge).

### Measured

On a 4-core cloud VM **without a GPU** (everything GPU-related emulated in software by Mesa llvmpipe — a real GPU is much faster):

| | |
|---|---|
| Start to first frame (release build) | **~0.29 s** |
| Idle on a static scene | ~0.13 CPU cores (would be near zero on a real GPU) |
| Unused sources | stopped (0 ffmpeg processes) |
| Recording A/V sync | video 8.167 s vs audio 8.173 s (6 ms) |

## How it works

```text
 sources (ffmpeg capture, images, text, browser, alerts…)
        │ NV12 / RGBA frames, only while visible
        ▼
 GPU compositor (wgpu) ── 16:9 + 9:16 canvases, transitions ──► preview (zero-copy in the UI)
        │ RGB→NV12 on the GPU, 1.5 bytes/pixel readback
        ▼
 ffmpeg encoders ──► recording (fragmented MP4 / MKV, multi-track)
                 └─► MPEG-TS ──► one relay per platform ──► Twitch / YouTube / Kick / TikTok
 audio devices ──► clock-locked resampling ──► filters ──► 6-track mixer ──► encoders + monitor
```

- **UI: egui (eframe + wgpu), not Tauri** — Tauri draws the UI in a system
  webview (WebView2 / WebKitGTK), which costs a browser engine at idle and
  start-up time; egui renders with the same GPU device as the compositor, so
  the preview is displayed without copying pixels back to the CPU. Details in
  [docs/RESEARCH.md](docs/RESEARCH.md).
- **ffmpeg as a separate process** for encoding and most capture: one
  interface to every hardware encoder, no native build dependencies, and a
  codec crash never takes the UI down.
- **`astro-core`** holds everything that isn't UI or OS specific (scene model,
  audio DSP, ffmpeg command lines, alerts, protocols) and is unit-tested on
  every platform.

## Extensions

Plugins live in your config folder (`plugins/<name>/plugin.json`) and are
plain programs that read and write one JSON object per line. With the bundled
Python helper a plugin is a few lines:

```python
import astro                      # plugins/_sdk/astro.py
p = astro.Plugin()
p.on_event("alert", lambda e: p.set_text("Last supporter", e["alert"]["user"]))
p.action("brb", "Be right back", lambda: p.command("switch_scene", scene="Be right back"))
p.run()
```

The same commands work over the local HTTP API (`127.0.0.1:4455`, token
protected) — e.g. for a Stream Deck:

```sh
curl -X POST -H "X-Astro-Token: $TOKEN" -d '{"cmd":"set_destination","destination":"Kick","live":true}' http://127.0.0.1:4455/api/command
```

## Privacy

AstroStream has no telemetry, no accounts, no ads and no cloud. Stream keys
and API keys are stored only in your local profile (owner-only file on Linux)
and are stripped when you export a profile. The only network connections are
the ones you start: your stream destinations, your public Twitch chat if you
enable it, and the AI provider you choose (Ollama keeps everything on your PC).

## Known limitations (v0.1)

- Release builds for Windows and Linux; the code compiles for macOS but isn't packaged or tested yet (no window capture or desktop audio there).
- Linux screen capture uses X11 (works under XWayland); native Wayland/PipeWire capture is planned.
- The browser source needs Edge, Chrome, Chromium or Brave installed.
- Live captions need a whisper.cpp model (e.g. `ggml-base.bin`, ~150 MB) that you download once.
- Chat panel: Twitch today; Kick and YouTube chat are planned.

## Build from source

```sh
# Linux: sudo apt install libasound2-dev libxkbcommon-dev cmake clang ffmpeg
git clone https://github.com/AstroSoftwareMoon/AstroStream && cd AstroStream
cargo run --release
cargo test --workspace      # 120+ tests: DSP, scene model, GPU compositor, plugins, API…
```

Rust 1.94+, ffmpeg in `PATH` (or next to the executable). `--no-default-features` builds without live captions (no cmake/clang needed).

## License

[MIT](LICENSE) © AstroSoftwareMoon. Third-party components: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
