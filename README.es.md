<p align="center"><img src="docs/images/banner.png" alt="AstroStream" width="100%"></p>

<p align="center">
  <a href="https://github.com/AstroSoftwareMoon/AstroStream/actions/workflows/ci.yml"><img src="https://github.com/AstroSoftwareMoon/AstroStream/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/AstroSoftwareMoon/AstroStream/releases/latest"><img src="https://img.shields.io/github/v/release/AstroSoftwareMoon/AstroStream?color=ff1493&label=descargar" alt="Última versión"></a>
  <img src="https://img.shields.io/badge/plataformas-Windows%20%7C%20Linux-9628ff" alt="Windows | Linux">
  <img src="https://img.shields.io/badge/licencia-MIT-34d399" alt="MIT">
  <img src="https://img.shields.io/badge/telemetr%C3%ADa-ninguna-34d399" alt="Sin telemetría">
</p>

<p align="center"><b>Estudio gratuito, ligero y privado para emitir en directo y grabar pantalla, escrito en Rust.</b><br>
Sin cuenta. Sin telemetría. Sin anuncios. Sin nube. Todo funciona en tu ordenador.<br>
<a href="README.md">Read in English</a></p>

<p align="center"><img src="docs/images/demo.gif" alt="Demo de AstroStream: escenas, transiciones, alertas, chat y directo a cuatro plataformas" width="100%"></p>

## Por qué AstroStream

OBS es potente pero intimida, y lo que más piden los streamers —**vídeo
vertical, multistream, alertas**— son plugins que se rompen al actualizar.
Streamlabs es más fácil pero más pesado y esconde funciones tras una
suscripción. AstroStream se diseñó a partir de [esa investigación](docs/RESEARCH.md):

- **Abre en ~0,3 s** y casi no consume en reposo: la GPU compone las escenas,
  no se redibuja nada si nada cambia y las fuentes solo funcionan cuando se ven.
- **Listo al primer arranque**: tu pantalla, micrófono y audio del escritorio
  ya están configurados y se elige el mejor codificador por hardware. Pulsa Grabar.
- **Multistream integrado**: Twitch, YouTube, Kick, TikTok y tu propio servidor
  a la vez, con una sola codificación compartida y cada plataforma reconectando por su cuenta.
- **Vertical 9:16 integrado**: las mismas fuentes, dos composiciones; graba y
  emite ambas a la vez.
- **Alertas, chat y copiloto IA integrados**, sin webs de alertas ni cuentas.
- **Extensiones que no se rompen**: los plugins son programas aparte con un
  protocolo versionado; una actualización no los rompe y si fallan no tumban la app.

## Instalación en menos de un minuto

**Windows**
1. Descarga `AstroStream-…-windows-x64.zip` desde [Releases](https://github.com/AstroSoftwareMoon/AstroStream/releases/latest).
2. Descomprime y ejecuta `AstroStream.exe`. ffmpeg va incluido.

**Linux** (x86-64, X11 o XWayland)
```sh
tar xf AstroStream-*-linux-x64.tar.gz && cd AstroStream-*-linux-x64
./install.sh        # opcional: lo añade al menú de aplicaciones (~/.local)
./astrostream       # o ejecútalo directamente
```

Y ya está: sin registro y sin asistente. Las grabaciones van a `Vídeos/AstroStream`.

## Funciones

<table>
<tr><td width="50%">

**🎬 Captura y escenas**
- Pantalla, ventana, webcam / capturadora HDMI, archivo de vídeo, imagen, texto, color, navegador
- Escenas ilimitadas, mover y redimensionar con imanes, recorte, opacidad, espejo
- Transiciones: corte, fundido, deslizar, deslizar arriba, barrido
- Modo estudio: edita la vista previa y mándala a directo con un clic (o <kbd>Espacio</kbd>)

**🎙️ Audio**
- Mezclador con medidores estéreo en tiempo real y retención de pico
- Ganancia, **supresión de ruido RNNoise**, puerta de ruido, compresor, ecualizador de 3 bandas
- Monitorización (también "solo monitorizar"), desfase de sincronía, 6 pistas de grabación
- Remuestreo sincronizado al reloj: el audio nunca se desfasa del vídeo

**⏺️ Grabación**
- MP4 (a prueba de cortes: fragmentado mientras graba, finalizado al parar) o MKV
- Pistas de audio separadas (mezcla + cada fuente)
- NVENC, QuickSync, AMF, VAAPI, VideoToolbox, x264 — detectados automáticamente

</td><td width="50%">

**📡 Directo**
- Twitch, YouTube, Kick, Facebook, TikTok y cualquier servidor RTMP/RTMPS
- **Todos a la vez**: una codificación por lienzo/bitrate, un relay por plataforma
- Bitrate por plataforma, interruptor en directo y reconexión automática con estado

**📱 Vertical 9:16**
- Segundo lienzo con su propia composición de las mismas fuentes
- Graba 16:9 + 9:16 juntos; TikTok en vertical mientras Twitch recibe 16:9

**🔔 Alertas, chat e IA**
- Alertas nativas (sin navegador): subs, resubs, regalos, raids, bits, personalizadas — con sonido, plantillas y filtros
- Panel de chat: chat de Twitch sin cuenta, varios canales a la vez
- **Copiloto IA**: Ollama (local), ChatGPT, Claude o cualquier servidor compatible con OpenAI — resume el chat, responde preguntas, ideas de títulos

**🪄 Avanzado**
- **Quitar el fondo sin pantalla verde** (IA local): quitar, desenfocar o sustituir
- **Subtítulos en directo** generados en local con whisper.cpp
- **Replay buffer**: guarda los últimos 5–600 s y salva la jugada con un clic o un atajo
- Atajos globales, **panel rápido para el móvil**, API de control local
- 10 extensiones incluidas (reloj, cuenta atrás, objetivo de subs, chat en pantalla, comandos de chat, canción actual, BRB automático, tiempo en directo, créditos, alertas por webhook)
- Interfaz en español e inglés (sigue el idioma del sistema)

</td></tr>
</table>

## Capturas

<p align="center"><img src="docs/images/main-es.png" alt="Ventana principal con overlays, chat y copiloto IA" width="100%"></p>

| | |
|---|---|
| <img src="docs/images/multistream.png" alt="En directo en cuatro plataformas"> | <img src="docs/images/vertical.png" alt="Lienzos 16:9 y 9:16"> |
| **Multistream** — cuatro plataformas, estado y on/off por plataforma | **Vertical** — 16:9 y 9:16 de las mismas fuentes |
| <img src="docs/images/studio.png" alt="Modo estudio"> | <img src="docs/images/alerts.png" alt="Ajustes de alertas"> |
| **Modo estudio** — vista previa, transición, programa | **Alertas** — plantillas, filtros, sonidos, pruebas |
| <img src="docs/images/ai.png" alt="Ajustes del asistente IA"> | <img src="docs/images/quick-panel.png" alt="Panel rápido en el móvil" height="420"> |
| **Copiloto IA** — local o en la nube, tú eliges | **Panel rápido** — escenas, audio, destinos y chat en el móvil |
| <img src="docs/images/destinations.png" alt="Ajustes de destinos"> | <img src="docs/images/plugins.png" alt="Extensiones incluidas"> |
| **Destinos** — un clic para Twitch + YouTube + Kick + TikTok | **Extensiones** — diez incluidas, se activan con un interruptor |

## Comparación honesta

| | **AstroStream** | **OBS Studio** | **Streamlabs Desktop** |
|---|---|---|---|
| Precio | Gratis, MIT | Gratis, GPL | Gratis + suscripción Ultra |
| Cuenta / telemetría | Ninguna / ninguna | Ninguna / ninguna | Cuenta necesaria para casi todo |
| Plataformas | Windows, Linux | Windows, macOS, Linux | Windows, macOS |
| Primer arranque | Listo para grabar, nada que configurar | Asistente de autoconfiguración | Configuración guiada + inicio de sesión |
| Multistream | Integrado, reconexión por plataforma | Plugin | Ultra (de pago) |
| Lienzo vertical 9:16 | Integrado | Plugin (Aitum Vertical) | Integrado (salida dual) |
| Alertas | Nativas, sin web | Fuente de navegador + servicio web | Integradas (nube) |
| Panel de chat | Integrado (Twitch) | Dock de navegador | Integrado |
| Plugins | Fuera de proceso, cualquier lenguaje, protocolo estable | Ecosistema enorme, C/C++ nativo, pueden romperse al actualizar | Tienda (algunos de pago) |
| Quitar fondo, subtítulos, copiloto IA | Integrados, todos pueden ir en local | Plugins | Consulta su plan actual |
| Replay buffer | Incluido | Incluido | Incluido |
| Madurez | **Nuevo (v0.1)** | Más de 10 años, muy probado | Maduro |

**Dónde OBS sigue ganando hoy:** versión para macOS, captura Wayland/PipeWire,
NDI, scripting y una década de
plugins y tutoriales. **Dónde gana Streamlabs:** temas en la nube, integraciones
de donaciones y alertas de seguidores de serie (Twitch solo muestra los follows a
apps con sesión iniciada; AstroStream lee el chat de forma anónima, así que los
follows llegan mediante extensiones como el puente webhook).

### Medido

En una máquina virtual de 4 núcleos **sin GPU** (todo lo de GPU emulado por software con Mesa llvmpipe — con una GPU real es mucho más rápido):

| | |
|---|---|
| Arranque hasta el primer fotograma (release) | **~0,29 s** |
| Reposo con escena estática | ~0,13 núcleos de CPU (casi cero con GPU real) |
| Fuentes sin usar | detenidas (0 procesos ffmpeg) |
| Sincronía A/V en grabación | vídeo 8,167 s vs audio 8,173 s (6 ms) |

## Cómo funciona

```text
 fuentes (captura ffmpeg, imágenes, texto, navegador, alertas…)
        │ fotogramas NV12 / RGBA, solo mientras se ven
        ▼
 compositor GPU (wgpu) ── lienzos 16:9 + 9:16, transiciones ──► vista previa (sin copias en la UI)
        │ RGB→NV12 en la GPU, lectura de 1,5 bytes/píxel
        ▼
 codificadores ffmpeg ──► grabación (MP4 fragmentado / MKV, multipista)
                      └─► MPEG-TS ──► un relay por plataforma ──► Twitch / YouTube / Kick / TikTok
 dispositivos de audio ──► remuestreo sincronizado ──► filtros ──► mezclador de 6 pistas ──► codificadores + monitor
```

- **Interfaz: egui (eframe + wgpu), no Tauri** — Tauri dibuja la interfaz en un
  webview del sistema (WebView2 / WebKitGTK), que supone un motor de navegador en
  reposo y más tiempo de arranque; egui dibuja con el mismo dispositivo GPU que el
  compositor, así que la vista previa se muestra sin copiar píxeles a la CPU.
  Detalles en [docs/RESEARCH.md](docs/RESEARCH.md).
- **ffmpeg como proceso aparte** para codificar y para la mayoría de capturas: una
  sola interfaz para todos los codificadores por hardware, sin dependencias nativas
  de compilación, y un fallo del códec nunca tumba la interfaz.
- **`astro-core`** contiene todo lo que no es interfaz ni específico del sistema
  (modelo de escenas, DSP de audio, comandos de ffmpeg, alertas, protocolos) y tiene
  tests en todas las plataformas.

## Extensiones

Los plugins viven en tu carpeta de configuración (`plugins/<nombre>/plugin.json`) y
son programas normales que leen y escriben un objeto JSON por línea. Con el helper
de Python incluido, un plugin son unas pocas líneas:

```python
import astro                      # plugins/_sdk/astro.py
p = astro.Plugin()
p.on_event("alert", lambda e: p.set_text("Último apoyo", e["alert"]["user"]))
p.action("brb", "Vuelvo enseguida", lambda: p.command("switch_scene", scene="Pausa"))
p.run()
```

Los mismos comandos funcionan con la API HTTP local (`127.0.0.1:4455`, protegida
con token), por ejemplo desde un Stream Deck:

```sh
curl -X POST -H "X-Astro-Token: $TOKEN" -d '{"cmd":"set_destination","destination":"Kick","live":true}' http://127.0.0.1:4455/api/command
```

## Privacidad

AstroStream no tiene telemetría, ni cuentas, ni anuncios, ni nube. Las claves de
transmisión y de API se guardan solo en tu perfil local (archivo solo legible por ti
en Linux) y se eliminan al exportar un perfil. Las únicas conexiones de red son las
que tú inicias: tus destinos de directo, tu chat público de Twitch si lo activas y
el proveedor de IA que elijas (con Ollama todo se queda en tu PC).

## Limitaciones conocidas (v0.1)

- Versiones para Windows y Linux; el código compila para macOS pero aún no se empaqueta ni se prueba (allí no hay captura de ventanas ni audio del escritorio).
- En Linux la captura de pantalla usa X11 (funciona con XWayland); la captura nativa Wayland/PipeWire está prevista.
- La fuente de navegador necesita Edge, Chrome, Chromium o Brave instalado.
- Los subtítulos necesitan un modelo de whisper.cpp (p. ej. `ggml-base.bin`, ~150 MB) que se descarga una vez.
- Panel de chat: Twitch de momento; el chat de Kick y YouTube está previsto.

## Compilar desde el código

```sh
# Linux: sudo apt install libasound2-dev libxkbcommon-dev cmake clang ffmpeg
git clone https://github.com/AstroSoftwareMoon/AstroStream && cd AstroStream
cargo run --release
cargo test --workspace      # más de 120 tests: DSP, modelo de escenas, compositor GPU, plugins, API…
```

Rust 1.94+ y ffmpeg en el `PATH` (o junto al ejecutable). `--no-default-features` compila sin subtítulos (no hace falta cmake/clang).

## Licencia

[MIT](LICENSE) © AstroSoftwareMoon. Componentes de terceros: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
