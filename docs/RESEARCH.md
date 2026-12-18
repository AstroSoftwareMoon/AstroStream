# AstroStream — research and feature priorities

This document was written **before any code**. It records what the existing
streaming/recording tools do well, what they do badly, what users keep asking
for, and the resulting impact-ranked feature list. The list decides the build
order; personal taste comes second.

Research date: December 2026. Sources are listed at the end.

---

## 1. The competition

| Tool | Price | Platforms | Does well | Does badly / missing |
|---|---|---|---|---|
| **OBS Studio** | Free, GPL | Win / mac / Linux | Most flexible; huge plugin ecosystem; good hardware encoder support; Hybrid MP4 since 30.2 | Intimidating first run (forum: "very confusing and discouraging"); Qt widgets look dated; plugins break on major updates (Qt5→Qt6 in 28, again in 31/32/33); no native multistream, vertical canvas or alerts (needs Aitum Vertical, multi-RTMP, StreamElements); browser sources are CPU-heavy; app-audio capture drift reports |
| **Streamlabs Desktop** | Free + Ultra ($27/mo) | Win / mac | One-click themes, integrated alerts, beginner friendly | Heavier than OBS (CPU complaints on G2/Capterra); many features behind the Ultra paywall; account-centric; refund complaints; no Linux |
| **Meld Studio** | Free | Win / mac | Modern layer-based UI; good audio (gating, sync); free multistream; imports OBS collections | No Linux; closed plugin ecosystem; young product |
| **vMix** | Paid (one-time, tiers) | Windows only | Broadcast-grade production: instant replay, NDI, many inputs, very stable | Windows only; expensive for streamers; dense pro UI |
| **Wirecast** | Subscription (~$33/mo and up) | Win / mac | Polished pro workflows, multi-cam, graphics | Expensive; heavy; overkill for one-person streams |
| **XSplit Broadcaster** | Freemium / subscription | Windows only | Easy UI; background removal without green screen | Watermark/paywall on free tier; Windows only |

### Recurring patterns

* Every polished tool is **paid, closed, or Windows/mac only**. The only free
  cross-platform option (OBS) is the one people describe as confusing.
* The **"must-have" streamer features of 2025-26** — vertical output,
  multistream, alerts — are **plugins or paid add-ons** everywhere except Meld.
* **Plugins breaking after updates** is a structural OBS problem: plugins are
  native shared libraries linked against OBS and Qt, so any ABI change breaks
  them.
* **Browser sources** (used for every alert/overlay) cost 50-60 % of a core per
  animated overlay according to OBS forum reports, and freeze or disappear.
* **Recording loss after crashes** is still reported even with Hybrid MP4
  (files that play in VLC but don't import into editors).

## 2. What people actually ask for

Collected from the OBS forums and knowledge base, OBS GitHub issues/PRs,
StreamElements community requests, Aitum plugin threads, and G2 / Capterra /
Trustpilot reviews of Streamlabs. Grouped and roughly ordered by frequency.

1. **Performance**: "Encoding overloaded", dropped frames, high CPU on
   Streamlabs, CPU-heavy browser sources. Users want low overhead first.
2. **Ease of use**: first-run confusion, wizard that demands a stream key,
   "scenes vs sources" confusion, Studio Mode "a bit confusing".
3. **Updates that break things**: plugins stop loading (Qt6, OBS 31/32/33),
   features removed after updating.
4. **Audio problems**: application-capture drift (audio slowly lags video),
   doubled/crackling audio, worse audio defaults on Linux.
5. **Vertical + horizontal at the same time** (TikTok/Shorts/Reels) without a
   plugin; stream delay and hotkeys for the vertical canvas.
6. **Multistream** to several platforms at once, with independent start/stop.
7. **Alerts and overlays without third-party web services** (and without
   their CPU cost and freezes).
8. **Recordings that survive crashes** and a reliable replay buffer.
9. **Background removal without green screen** (XSplit has it; OBS needs
   plugins).
10. **Live captions** (OBS needs a plugin such as LocalVocal).
11. **Linux support** (missing in Meld, Streamlabs, vMix, XSplit).
12. **Privacy / no account / no paywall** (Streamlabs reviews).

## 3. Impact-ranked feature list

Ranking rule: *asked for often* × *badly served today* × *who it affects*.
Things nobody does well come first. This list sets the build order.

| # | Feature | Why it ranks here | Phase |
|---|---|---|---|
| 1 | **Low overhead by design**: GPU compositing, GPU RGB→NV12 conversion before readback, hardware encoder auto-detected, sources only run while visible, no embedded browser unless you add a browser source | #1 complaint everywhere; the main argument against OBS/Streamlabs | 2 |
| 2 | **Zero-config first run**: opens in < 2 s with a ready scene (screen + mic + desktop audio), encoder picked automatically, language from the OS; no wizard, no stream key needed to record | #2 complaint; OBS wizard is a known pain point | 2 |
| 3 | **Audio that stays in sync**: one master clock; every source is resampled/padded to the mixer clock (the fix OBS users apply by hand with "use OBS time" / async filters) | Drift/doubling is a long-standing OBS issue | 2 |
| 4 | **Crash-safe recording**: record to fragmented MP4 (or MKV), finalize to normal MP4 on stop; separate audio tracks | Lost recordings are the most painful failure | 2 |
| 5 | **Multistream built in** with one encode and one connection per platform, each reconnecting on its own | Free only in Meld; plugin in OBS; paid in Streamlabs | 3 |
| 6 | **Vertical 9:16 canvas built in**, same sources, own layout, record and stream both at once | Plugin (Aitum) in OBS; heavily requested | 4 |
| 7 | **Plugins that don't break**: out-of-process plugins over a versioned JSON protocol (any language). A crashing plugin can't crash the app; protocol changes are additive only | OBS's structural problem | 4 |
| 8 | **Native alerts** (no browser, no web service): rendered by the compositor, queue + animation; events from Twitch chat (anonymous, no account), local HTTP trigger, plugins | Browser-source CPU and freezes; dependence on StreamElements/Streamlabs | 4 |
| 9 | **Audio filters built in**: RNNoise noise suppression, gate, compressor, 3-band EQ, gain; real-time meters; monitoring | Expected baseline; OBS has them but scattered | 2 |
| 10 | **Background removal without green screen**, local ML | Only XSplit (paid) does it natively | 4 |
| 11 | **Studio mode + smooth transitions** (cut, fade, slide, wipe) | Expected baseline; make it understandable | 2 |
| 12 | **Global hotkeys + quick control panel** (web panel for phone/tablet on the LAN, optional) | Stream Deck-like control without hardware | 4 |
| 13 | **Exportable profiles and scene collections** (single JSON file) | Backup/sharing; moving between PCs | 2 |
| 14 | **Live captions generated locally** | Accessibility; plugin-only elsewhere | 4 |
| 15 | Spanish + English UI, OS language by default | Requirement | 2 |

**Deliberately not in v0.1** (honest scope): NDI, instant replay with
slow-motion, Wayland screen capture via PipeWire portal (X11/XWayland only for
now on Linux), WHIP/SRT outputs, VST plugins.

## 4. Architecture decisions that follow from the list

* **UI: egui (eframe + wgpu), not Tauri.** Tauri renders the UI in a system
  webview (WebView2 / WebKitGTK), which adds a browser engine process and
  typically 80-150 MB of RAM at idle plus webview start-up time — exactly the
  overhead we are competing on. egui draws with the same wgpu device that
  composites the scenes, so the preview is shown **without copying a single
  pixel back to the CPU**, the app is one native binary, and it starts in well
  under a second. The cost is that egui needs more custom styling work to look
  modern; that is paid once in `ui/theme.rs`.
* **GPU compositor (wgpu)**: Vulkan / DX12 / Metal / GL. Scenes, transitions
  and the 16:9 and 9:16 canvases are drawn on the GPU; the output is converted
  to NV12 on the GPU, so readback is 1.5 bytes/pixel instead of 4.
* **ffmpeg as an external process** for encoding and for most capture
  (cameras, capture cards, screens, windows, media files). This keeps the app
  free of native build dependencies, gives NVENC / QuickSync / AMF / VAAPI /
  VideoToolbox / x264 through one interface, and isolates codec crashes from
  the UI. Release builds bundle ffmpeg.
* **Plugins out of process** (JSON lines over stdio). The protocol is
  versioned and additive, so it never breaks across releases.

## Sources

* OBS Knowledge Base — Encoding Performance Troubleshooting: https://obsproject.com/kb/Encoding-Performance-Troubleshooting
* OBS forum — "New update ruined OBS, GPU encoder overloaded": https://obsproject.com/forum/threads/new-update-ruined-obs-gpu-gpu-encoder-overloaded.164289/latest
* OBS forum — "Auto configuration wizard: discouraging start": https://obsproject.com/forum/threads/auto-configuration-wizard-discouraging-start.136803/
* OBS forum — "Auto-configuration wizard demands streaming key": https://obsproject.com/forum/threads/auto-configuration-wizard-demands-streaming-key.168636/
* OBS forum — "There's a huge amount of settings": https://obsproject.com/forum/threads/theres-a-huge-amount-of-settings-for-us-to-look-at.106796/
* OBS forum — "QT5 must stay in OBS 28 for all plugins to work": https://obsproject.com/forum/threads/qt5-must-stay-in-obs-28-for-all-plugins-to-work.158493/post-580676
* OBS forum — "Problems with update to 33.0": https://obsproject.com/forum/threads/problems-with-update-to-33-0.196731/
* OBS forum — "OBS 31 is crashing and unusable": https://obsproject.com/forum/threads/obs-31-is-crashing-and-unusable.182484/post-675383
* Elgato — Stream Deck OBS plugin load error (Qt6): https://help.elgato.com/hc/en-us/articles/8156279031821-Elgato-Stream-Deck-OBS-Studio-Plugin-Load-Error
* OBS GitHub issue #8086 — Application Audio Capture drifts behind video: https://github.com/obsproject/obs-studio/issues/8086
* OBS forum — "Audio occasionally doubles (Application Audio Capture)": https://obsproject.com/forum/threads/audio-occasionally-doubles-seems-to-be-an-issue-with-application-audio-capture.180753
* OBS forum — "Browser Source VERY slow and CPU heavy": https://obsproject.com/forum/threads/browser-source-very-slow-and-cpu-heavy.133655/
* OBS forum — "Browser sources and alerts ALWAYS CRASHING": https://obsproject.com/forum/threads/browser-sources-and-alerts-always-crashing.165467
* OBS blog — Hybrid MP4: https://obsproject.com/blog/obs-studio-hybrid-mp4
* OBS forum — "Issue with new Hybrid MP4 files": https://obsproject.com/forum/threads/issue-with-new-hybrid-mp4-files.179021/
* OBS GitHub PR #10635 — additional canvases for multitrack output: https://github.com/obsproject/obs-studio/pull/10635
* Aitum Vertical plugin thread: https://obsproject.com/forum/threads/aitum-vertical.166504/
* StreamElements community — vertical canvas sync request: https://support.streamelements.com/hc/en-us/community/posts/27024736128402-Vertical-Canvas-Sync-and-Source-Organization-Enhancements
* Streamlabs reviews — G2: https://www.g2.com/products/streamlabs/reviews · Capterra: https://www.capterra.com/p/228751/Streamlabs/reviews · Trustpilot: https://ie.trustpilot.com/review/streamlabs.com
* Meld Studio vs OBS — TrustRadius: https://www.trustradius.com/compare-products/meld-studio-vs-obs-studio · Product Hunt reviews: https://www.producthunt.com/products/meld-studio/reviews
* vMix / Wirecast / XSplit comparisons — G2: https://www.g2.com/compare/wirecast-vs-vmix · Capterra: https://www.capterra.com/compare/196794-210599/Wirecast-vs-vMix · Toolradar: https://toolradar.com/compare/vmix-vs-xsplit
