<p align="center"><img src="https://raw.githubusercontent.com/AstroSoftwareMoon/AstroStream/main/docs/images/banner.png" alt="AstroStream" width="100%"></p>

**AstroStream** — a free, light and private live streaming & recording studio written in Rust. No account, no telemetry, no ads, no cloud.
**AstroStream** — estudio gratuito, ligero y privado para emitir y grabar, escrito en Rust. Sin cuenta, sin telemetría, sin anuncios, sin nube.

### New in v0.1.1 / Novedades de v0.1.1
- ⏪ **Replay buffer**: keeps the last 5–600 s; save the highlight with one click, a global hotkey or the phone panel · Guarda los últimos segundos y salva la jugada con un clic o un atajo
- 🔊 **Video files now play with their audio** (mixed into the stream and recordings) · Los vídeos ahora suenan, también en el directo y la grabación
- 🛠️ Fixed the release packaging that left v0.1.0 without downloads · Arreglado el empaquetado que dejó la v0.1.0 sin descargas

<p align="center"><img src="https://raw.githubusercontent.com/AstroSoftwareMoon/AstroStream/main/docs/images/demo.gif" alt="Demo" width="100%"></p>

### Download / Descarga
| | |
|---|---|
| **Windows 10/11 (x64)** | `AstroStream-<version>-windows-x64.zip` → unzip → `AstroStream.exe` (ffmpeg included / incluido) |
| **Linux (x64, X11/XWayland)** | `AstroStream-<version>-linux-x64.tar.gz` → extract → `./install.sh` or `./astrostream` |

Each download has a `.sha256` file with its checksum. / Cada descarga tiene un archivo `.sha256` con su suma de verificación.

### Highlights / Novedades
- ⚡ Opens in ~0.3 s; GPU compositing; idle frames skipped; sources run only while visible · Abre en ~0,3 s; composición por GPU; fuentes solo activas cuando se ven
- 📡 Multistream: Twitch + YouTube + Kick + TikTok + custom RTMP at once, one encode shared, per-platform reconnect and live on/off · Multistream con reconexión e interruptor por plataforma
- 📱 Vertical 9:16 canvas: record and stream 16:9 and 9:16 together · Lienzo vertical: graba y emite 16:9 y 9:16 a la vez
- ⏺️ Crash-safe MP4/MKV recording, separate audio tracks, NVENC/QuickSync/AMF/VAAPI/x264 auto-detected · Grabación a prueba de cortes y pistas separadas
- 🎙️ Mixer with RNNoise noise suppression, gate, compressor, EQ, monitoring; audio locked to the video clock · Mezclador con supresión de ruido y sin desfases
- 🔔 Native alerts with sound, templates and filters; Twitch chat panel (no login); AI co-host with Ollama, ChatGPT or Claude · Alertas nativas, panel de chat y copiloto IA
- 🪄 Background removal without green screen, local live captions, browser source, global hotkeys, phone quick panel, 10 extensions · Quitar fondo sin croma, subtítulos locales, panel para el móvil, 10 extensiones
- 🌍 English & Spanish UI

<p align="center">
<img src="https://raw.githubusercontent.com/AstroSoftwareMoon/AstroStream/main/docs/images/main.png" alt="Main window" width="49%">
<img src="https://raw.githubusercontent.com/AstroSoftwareMoon/AstroStream/main/docs/images/multistream.png" alt="Multistream" width="49%">
<img src="https://raw.githubusercontent.com/AstroSoftwareMoon/AstroStream/main/docs/images/vertical.png" alt="Vertical" width="49%">
<img src="https://raw.githubusercontent.com/AstroSoftwareMoon/AstroStream/main/docs/images/studio.png" alt="Studio mode" width="49%">
</p>

### Known limitations / Limitaciones conocidas
macOS is not packaged yet · Linux capture is X11/XWayland · the browser source needs Edge/Chrome/Chromium/Brave · captions need a whisper.cpp model download · chat panel is Twitch-only for now. See the [README](https://github.com/AstroSoftwareMoon/AstroStream#known-limitations-v01).

The bundled ffmpeg is a separate GPL program (BtbN build), see `ffmpeg/LICENSE.txt`. AstroStream is MIT.
