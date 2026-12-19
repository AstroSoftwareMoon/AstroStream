//! English / Spanish UI strings. The system language is used by default.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    En,
    Es,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Es => "es",
        }
    }
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Es => "Español",
        }
    }
    /// Picks a language from a BCP-47 tag like `es-ES` or `en_US.UTF-8`.
    pub fn from_tag(tag: &str) -> Lang {
        let t = tag.trim().to_ascii_lowercase();
        if t.starts_with("es") {
            Lang::Es
        } else {
            Lang::En
        }
    }
    /// The operating system language (English if unknown).
    pub fn system() -> Lang {
        sys_locale::get_locale()
            .map(|l| Lang::from_tag(&l))
            .unwrap_or(Lang::En)
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(l: Lang) {
    CURRENT.store(l as u8, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::Es,
        _ => Lang::En,
    }
}

/// (key, English, Spanish)
static STRINGS: &[(&str, &str, &str)] = &[
    // Top bar
    ("go_live", "Go Live", "Emitir"),
    ("end_stream", "End Stream", "Terminar directo"),
    ("record", "Record", "Grabar"),
    ("stop_recording", "Stop", "Detener"),
    ("live", "LIVE", "EN DIRECTO"),
    ("rec", "REC", "GRAB"),
    ("studio_mode", "Studio mode", "Modo estudio"),
    ("vertical", "Vertical 9:16", "Vertical 9:16"),
    ("both", "Both", "Ambos"),
    ("settings", "Settings", "Ajustes"),
    ("quick_panel", "Quick panel", "Panel rápido"),
    ("starting", "Starting…", "Iniciando…"),
    ("connecting", "Connecting…", "Conectando…"),
    ("reconnecting", "Reconnecting…", "Reconectando…"),
    ("connected", "Connected", "Conectado"),
    ("stopped", "Stopped", "Detenido"),
    ("failed", "Failed", "Error"),
    ("dropped", "skipped", "omitidos"),
    ("cpu", "CPU", "CPU"),
    // Panels
    ("scenes", "Scenes", "Escenas"),
    ("sources", "Sources", "Fuentes"),
    ("mixer", "Audio mixer", "Mezclador de audio"),
    ("preview", "Preview", "Vista previa"),
    ("program", "Program", "Programa"),
    ("properties", "Properties", "Propiedades"),
    ("transition", "Transition", "Transición"),
    ("add_scene", "New scene", "Nueva escena"),
    ("add_source", "Add source", "Añadir fuente"),
    ("rename", "Rename", "Renombrar"),
    ("duplicate", "Duplicate", "Duplicar"),
    ("delete", "Delete", "Eliminar"),
    ("move_up", "Move up", "Subir"),
    ("move_down", "Move down", "Bajar"),
    ("show", "Show", "Mostrar"),
    ("hide", "Hide", "Ocultar"),
    ("lock", "Lock", "Bloquear"),
    ("no_sources", "This scene is empty. Add a source to start.", "Esta escena está vacía. Añade una fuente para empezar."),
    ("no_selection", "Select a source to edit it.", "Selecciona una fuente para editarla."),
    // Source kinds
    ("kind_screen", "Screen", "Pantalla"),
    ("kind_window", "Window", "Ventana"),
    ("kind_camera", "Camera / capture card", "Cámara / capturadora"),
    ("kind_image", "Image", "Imagen"),
    ("kind_text", "Text", "Texto"),
    ("kind_color", "Color", "Color"),
    ("kind_media", "Video file", "Archivo de vídeo"),
    ("kind_browser", "Browser", "Navegador"),
    ("kind_alerts", "Alerts", "Alertas"),
    ("kind_captions", "Live captions", "Subtítulos en directo"),
    // Transitions
    ("tr_cut", "Cut", "Corte"),
    ("tr_fade", "Fade", "Fundido"),
    ("tr_slide_left", "Slide", "Deslizar"),
    ("tr_slide_up", "Slide up", "Deslizar arriba"),
    ("tr_wipe", "Wipe", "Barrido"),
    ("duration", "Duration", "Duración"),
    // Properties
    ("name", "Name", "Nombre"),
    ("display", "Display", "Pantalla"),
    ("window", "Window", "Ventana"),
    ("device", "Device", "Dispositivo"),
    ("resolution", "Resolution", "Resolución"),
    ("fps", "FPS", "FPS"),
    ("file", "File", "Archivo"),
    ("browse", "Browse…", "Examinar…"),
    ("text", "Text", "Texto"),
    ("size", "Size", "Tamaño"),
    ("color", "Color", "Color"),
    ("background", "Background", "Fondo"),
    ("outline", "Outline", "Contorno"),
    ("bold", "Bold", "Negrita"),
    ("loop", "Loop", "Repetir"),
    ("url", "URL", "URL"),
    ("width", "Width", "Ancho"),
    ("height", "Height", "Alto"),
    ("opacity", "Opacity", "Opacidad"),
    ("mirror", "Mirror", "Espejo"),
    ("crop", "Crop", "Recorte"),
    ("position", "Position", "Posición"),
    ("fit", "Fit to canvas", "Ajustar al lienzo"),
    ("fill", "Fill canvas", "Llenar lienzo"),
    ("center", "Center", "Centrar"),
    ("refresh", "Refresh", "Actualizar"),
    ("virtual_bg", "Virtual background", "Fondo virtual"),
    ("vbg_off", "Off", "Desactivado"),
    ("vbg_remove", "Remove background", "Quitar fondo"),
    ("vbg_blur", "Blur background", "Desenfocar fondo"),
    ("vbg_image", "Replace with image", "Sustituir por imagen"),
    ("vbg_note", "Runs locally on your CPU. No green screen needed.", "Funciona en local con tu CPU. Sin pantalla verde."),
    ("visible_on", "Visible on", "Visible en"),
    ("landscape", "16:9", "16:9"),
    ("portrait", "9:16", "9:16"),
    // Mixer
    ("mute", "Mute", "Silenciar"),
    ("unmute", "Unmute", "Activar"),
    ("monitor", "Monitor", "Monitorizar"),
    ("monitor_off", "Monitor off", "Sin monitorización"),
    ("monitor_and_output", "Monitor and output", "Monitorizar y emitir"),
    ("monitor_only", "Monitor only", "Solo monitorizar"),
    ("filters", "Filters", "Filtros"),
    ("gain", "Gain", "Ganancia"),
    ("noise_suppression", "Noise suppression (RNNoise)", "Supresión de ruido (RNNoise)"),
    ("noise_gate", "Noise gate", "Puerta de ruido"),
    ("compressor", "Compressor", "Compresor"),
    ("equalizer", "Equalizer", "Ecualizador"),
    ("low", "Low", "Graves"),
    ("mid", "Mid", "Medios"),
    ("high", "High", "Agudos"),
    ("threshold", "Threshold", "Umbral"),
    ("ratio", "Ratio", "Ratio"),
    ("attack", "Attack", "Ataque"),
    ("release", "Release", "Liberación"),
    ("open", "Open", "Apertura"),
    ("close", "Close", "Cierre"),
    ("makeup", "Make-up", "Compensación"),
    ("tracks", "Tracks", "Pistas"),
    ("sync_offset", "Sync offset (ms)", "Desfase de sincronía (ms)"),
    ("add_audio", "Add audio", "Añadir audio"),
    ("microphone", "Microphone", "Micrófono"),
    ("desktop_audio", "Desktop audio", "Audio del escritorio"),
    ("default_device", "Default", "Predeterminado"),
    ("master", "Master", "Principal"),
    // Settings
    ("general", "General", "General"),
    ("language", "Language", "Idioma"),
    ("video", "Video", "Vídeo"),
    ("output", "Output", "Salida"),
    ("stream", "Stream", "Directo"),
    ("destinations", "Destinations", "Destinos"),
    ("hotkeys", "Hotkeys", "Atajos"),
    ("alerts", "Alerts", "Alertas"),
    ("plugins", "Plugins", "Plugins"),
    ("profiles", "Profiles & collections", "Perfiles y colecciones"),
    ("about", "About & privacy", "Acerca de y privacidad"),
    ("canvas_landscape", "Landscape canvas", "Lienzo horizontal"),
    ("canvas_portrait", "Vertical canvas", "Lienzo vertical"),
    ("vertical_enabled", "Enable vertical canvas (9:16)", "Activar lienzo vertical (9:16)"),
    ("vertical_record", "Also record the vertical canvas", "Grabar también el lienzo vertical"),
    ("frame_rate", "Frame rate", "Fotogramas por segundo"),
    ("encoder", "Encoder", "Codificador"),
    ("encoder_auto", "Automatic (best available)", "Automático (el mejor disponible)"),
    ("detected", "Detected", "Detectado"),
    ("not_available", "not available", "no disponible"),
    ("codec", "Codec", "Códec"),
    ("preset", "Preset", "Preajuste"),
    ("preset_fast", "Fast", "Rápido"),
    ("preset_balanced", "Balanced", "Equilibrado"),
    ("preset_quality", "Quality", "Calidad"),
    ("bitrate", "Video bitrate (kbps)", "Bitrate de vídeo (kbps)"),
    ("audio_bitrate", "Audio bitrate (kbps)", "Bitrate de audio (kbps)"),
    ("keyframe", "Keyframe interval (s)", "Intervalo de keyframes (s)"),
    ("quality", "Quality (lower = better)", "Calidad (menor = mejor)"),
    ("recording_folder", "Recording folder", "Carpeta de grabaciones"),
    ("format", "Format", "Formato"),
    ("format_note", "MP4 is written crash-safe and finalised when you stop.", "El MP4 se escribe a prueba de cortes y se finaliza al detener."),
    ("record_tracks", "Audio tracks to record", "Pistas de audio a grabar"),
    ("add_destination", "Add destination", "Añadir destino"),
    ("server", "Server", "Servidor"),
    ("stream_key", "Stream key", "Clave de transmisión"),
    ("key_local", "Keys are stored only on this computer.", "Las claves se guardan solo en este ordenador."),
    ("enabled", "Enabled", "Activado"),
    ("canvas", "Canvas", "Lienzo"),
    ("twitch_channel", "Twitch channel (read-only, no login)", "Canal de Twitch (solo lectura, sin cuenta)"),
    ("alerts_note", "Subs, resubs, gifts, raids and bits are read from public chat. No account or alert website needed.", "Subs, resubs, regalos, raids y bits se leen del chat público. Sin cuenta ni webs de alertas."),
    ("test_alert", "Test alert", "Probar alerta"),
    ("alert_follow", "Follow", "Seguidor"),
    ("alert_subscribe", "Subscription", "Suscripción"),
    ("alert_resubscribe", "Resub", "Resuscripción"),
    ("alert_gift_sub", "Gifted subs", "Subs regaladas"),
    ("alert_raid", "Raid", "Raid"),
    ("alert_cheer", "Bits", "Bits"),
    ("alert_donation", "Donation", "Donación"),
    ("alert_custom", "Custom", "Personalizada"),
    ("alert_sound", "Alert sound", "Sonido de alerta"),
    ("builtin_chime", "Built-in chime", "Campanita integrada"),
    ("volume", "Volume", "Volumen"),
    ("template", "Text template", "Plantilla de texto"),
    ("template_hint", "{user}, {amount} and {message} are replaced.", "{user}, {amount} y {message} se sustituyen."),
    ("min_amount", "Minimum bits / raid viewers", "Mínimo de bits / espectadores de raid"),
    ("alert_duration", "Alert duration (s)", "Duración de la alerta (s)"),
    ("control_server", "Local control API and quick panel", "API de control local y panel rápido"),
    ("allow_lan", "Allow phones/tablets on my network (with token)", "Permitir móviles/tablets de mi red (con token)"),
    ("open_panel", "Open quick panel", "Abrir panel rápido"),
    ("plugins_note", "Plugins run as separate programs, so they can't crash AstroStream and don't break on updates.", "Los plugins se ejecutan como programas aparte: no pueden colgar AstroStream ni se rompen al actualizar."),
    ("open_plugins_folder", "Open plugins folder", "Abrir carpeta de plugins"),
    ("reload", "Reload", "Recargar"),
    ("running", "Running", "En marcha"),
    ("export", "Export…", "Exportar…"),
    ("import", "Import…", "Importar…"),
    ("export_keys", "Include stream keys", "Incluir claves de transmisión"),
    ("new", "New", "Nuevo"),
    ("profile", "Profile", "Perfil"),
    ("collection", "Scene collection", "Colección de escenas"),
    ("privacy_text", "AstroStream has no telemetry, no accounts, no ads and no cloud. Everything runs and is stored on this computer. The only network connections are the ones you start: streaming to your destinations and, if enabled, reading your public Twitch chat for alerts.", "AstroStream no tiene telemetría, ni cuentas, ni anuncios, ni nube. Todo se ejecuta y se guarda en este ordenador. Las únicas conexiones de red son las que tú inicias: emitir a tus destinos y, si lo activas, leer tu chat público de Twitch para las alertas."),
    ("ffmpeg_missing", "ffmpeg was not found. Put ffmpeg next to AstroStream or install it.", "No se encontró ffmpeg. Ponlo junto a AstroStream o instálalo."),
    ("captions_model", "Captions model (whisper .bin)", "Modelo de subtítulos (whisper .bin)"),
    ("captions_note", "Speech is transcribed locally. Nothing is uploaded.", "La voz se transcribe en local. No se sube nada."),
    ("get_models", "Download a model (ggml-base.bin recommended)", "Descargar un modelo (recomendado ggml-base.bin)"),
    ("captions_language", "Spoken language", "Idioma hablado"),
    ("chat", "Chat", "Chat"),
    ("chat_empty", "Chat appears here. Add your Twitch channel in Settings → Alerts (no login).", "Aquí aparece el chat. Añade tu canal de Twitch en Ajustes → Alertas (sin cuenta)."),
    ("you", "You", "Tú"),
    ("copy", "Copy", "Copiar"),
    ("ai_assistant", "AI assistant", "Asistente IA"),
    ("ai_setup", "Set up the AI co-host", "Configurar el copiloto IA"),
    ("ai_ask", "Ask the assistant…", "Pregunta al asistente…"),
    ("ai_thinking", "Thinking…", "Pensando…"),
    ("ai_disabled", "The AI assistant is off (Settings → AI assistant).", "El asistente IA está desactivado (Ajustes → Asistente IA)."),
    ("ai_need_key", "Add your API key in Settings → AI assistant.", "Añade tu clave de API en Ajustes → Asistente IA."),
    ("ai_summarize", "Summarize chat", "Resumir chat"),
    ("ai_questions", "Answer questions", "Responder preguntas"),
    ("ai_titles", "Title ideas", "Ideas de título"),
    ("ai_topics", "Talking points", "Temas de charla"),
    ("ai_provider", "Provider", "Proveedor"),
    ("model", "Model", "Modelo"),
    ("base_url", "Server URL", "URL del servidor"),
    ("api_key", "API key", "Clave de API"),
    ("persona", "Personality / rules", "Personalidad / reglas"),
    ("context_lines", "Chat lines as context", "Líneas de chat como contexto"),
    ("ai_privacy_local", "Runs on this computer with Ollama: nothing is sent to the internet.", "Funciona en este ordenador con Ollama: no se envía nada a internet."),
    ("ai_privacy_cloud", "Your question and recent chat are sent to this provider only when you ask. The key stays on this computer.", "Tu pregunta y el chat reciente se envían a este proveedor solo cuando preguntas. La clave se queda en este ordenador."),
    ("ai_claude_auth", "Leave the key empty to use ANTHROPIC_API_KEY or your `ant auth login` sign-in.", "Deja la clave vacía para usar ANTHROPIC_API_KEY o tu sesión de `ant auth login`."),
    ("ai_test", "Test", "Probar"),
    ("add_all_platforms", "Twitch + YouTube + Kick + TikTok at once", "Twitch + YouTube + Kick + TikTok a la vez"),
    ("startup_time", "Started in", "Arrancó en"),
    ("save", "Save", "Guardar"),
    ("cancel", "Cancel", "Cancelar"),
    ("close_btn", "Close", "Cerrar"),
    ("apply", "Apply", "Aplicar"),
    ("ok", "OK", "Aceptar"),
    ("reset", "Reset", "Restablecer"),
    // Errors
    ("err_no_server", "Server URL is empty", "Falta la URL del servidor"),
    ("err_bad_server", "Server must start with rtmp:// or rtmps://", "El servidor debe empezar por rtmp:// o rtmps://"),
    ("err_no_key", "Stream key is empty", "Falta la clave de transmisión"),
    ("err_no_destinations", "Add a destination in Settings → Destinations first.", "Primero añade un destino en Ajustes → Destinos."),
    ("recording_saved", "Recording saved", "Grabación guardada"),
    ("replay_buffer", "Replay buffer: keep the last seconds ready to save", "Replay buffer: guarda los últimos segundos listos para guardar"),
    ("save_replay", "Save replay", "Guardar repetición"),
    ("replay_saved", "Replay saved", "Repetición guardada"),
    ("replay_started", "Replay buffer on", "Replay buffer activado"),
    ("replay_not_running", "The replay buffer is off", "El replay buffer está apagado"),
    ("right_click_stop", "right-click to turn off", "clic derecho para apagar"),
    ("replay_seconds", "Replay length (s)", "Duración de la repetición (s)"),
    ("stream_started", "You are live", "Estás en directo"),
    ("stream_ended", "Stream ended", "Directo terminado"),
    ("encoder_error", "Encoder error", "Error del codificador"),
    ("welcome_title", "Ready in one click", "Listo en un clic"),
    ("welcome_body", "Your screen, microphone and desktop audio are already set up. Press Record or Go Live.", "Tu pantalla, micrófono y audio del escritorio ya están configurados. Pulsa Grabar o Emitir."),
];

fn table() -> &'static HashMap<&'static str, (&'static str, &'static str)> {
    static T: OnceLock<HashMap<&'static str, (&'static str, &'static str)>> = OnceLock::new();
    T.get_or_init(|| STRINGS.iter().map(|(k, en, es)| (*k, (*en, *es))).collect())
}

/// Translates `key` into a given language. Unknown keys return the key.
pub fn tr_in(lang: Lang, key: &str) -> &str {
    match table().get(key) {
        Some((en, es)) => match lang {
            Lang::En => en,
            Lang::Es => es,
        },
        None => key,
    }
}

/// Translates `key` into the current UI language.
pub fn tr(key: &'static str) -> &'static str {
    match table().get(key) {
        Some((en, es)) => match lang() {
            Lang::En => en,
            Lang::Es => es,
        },
        None => key,
    }
}

pub fn has_key(key: &str) -> bool {
    table().contains_key(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_complete() {
        let mut seen = std::collections::HashSet::new();
        for (k, en, es) in STRINGS {
            assert!(seen.insert(*k), "duplicate key {k}");
            assert!(
                !en.is_empty() && !es.is_empty(),
                "empty translation for {k}"
            );
        }
    }

    #[test]
    fn locale_tags() {
        assert_eq!(Lang::from_tag("es-ES"), Lang::Es);
        assert_eq!(Lang::from_tag("es_MX.UTF-8"), Lang::Es);
        assert_eq!(Lang::from_tag("en-US"), Lang::En);
        assert_eq!(Lang::from_tag("fr-FR"), Lang::En);
    }

    #[test]
    fn translate() {
        assert_eq!(tr_in(Lang::Es, "go_live"), "Emitir");
        assert_eq!(tr_in(Lang::En, "go_live"), "Go Live");
        assert_eq!(tr_in(Lang::Es, "missing_key"), "missing_key");
    }

    #[test]
    fn destination_errors_are_translated() {
        for k in ["err_no_server", "err_bad_server", "err_no_key"] {
            assert!(has_key(k), "{k}");
        }
    }
}
