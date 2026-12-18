//! AstroStream — free, light and private live streaming and recording.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod engine;
mod ffmpeg;
mod platform;
mod services;
mod ui;

use astro_core::audio::{AudioKind, AudioSource};
use astro_core::i18n::{self, tr};
use astro_core::model::{Canvas, SceneCollection, Source, SourceKind, TextStyle};
use astro_core::settings::{Profile, Store};
use eframe::egui;
use std::time::Instant;

/// First-run setup: one scene with the main screen, desktop audio and the
/// default microphone, plus a "be right back" scene. Press Record and it works.
fn default_collection(name: &str, profile: &Profile) -> SceneCollection {
    let es = i18n::lang() == i18n::Lang::Es;
    let mut c = SceneCollection::empty(name);
    c.scenes[0].name = if es {
        "Principal".into()
    } else {
        "Main".into()
    };
    let canvases = [profile.video.landscape, profile.video.portrait];
    let scene = c.scenes[0].id;
    if let Some(d) = platform::displays().first() {
        c.add_source_to_scene(
            scene,
            Source::new(
                tr("kind_screen"),
                SourceKind::Screen {
                    display: d.id.clone(),
                },
            ),
            (d.w, d.h),
            canvases,
        );
    }
    let second = c.add_scene(if es { "Pausa" } else { "Be right back" });
    let style = TextStyle {
        size: 96.0,
        ..Default::default()
    };
    let text = if es {
        "Volvemos enseguida"
    } else {
        "Be right back"
    };
    let bg = Source::new(
        tr("kind_color"),
        SourceKind::Color {
            color: [22, 14, 38, 255],
            width: profile.video.landscape.0,
            height: profile.video.landscape.1,
        },
    );
    c.add_source_to_scene(second, bg, profile.video.landscape, canvases);
    let f = engine::text::render_text(text, &style);
    c.add_source_to_scene(
        second,
        Source::new(
            tr("kind_text"),
            SourceKind::Text {
                text: text.into(),
                style,
            },
        ),
        (f.w, f.h),
        canvases,
    );
    if let Some(it) = c.scene_mut(second).and_then(|s| s.items.last_mut()) {
        for (canvas, (cw, ch)) in [
            (Canvas::Landscape, profile.video.landscape),
            (Canvas::Portrait, profile.video.portrait),
        ] {
            let r = &mut it.layout_mut(canvas).rect;
            r.x = (cw as f32 - r.w) / 2.0;
            r.y = (ch as f32 - r.h) / 2.0;
        }
    }
    if platform::supports_desktop_audio() {
        c.audio.push(AudioSource::new(
            tr("desktop_audio"),
            AudioKind::Desktop {
                device: String::new(),
            },
            2,
        ));
    }
    c.audio
        .push(AudioSource::microphone(tr("microphone"), String::new()));
    c
}

fn main() -> eframe::Result<()> {
    let started = Instant::now();
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn,naga=warn"),
    )
    .format_timestamp_millis()
    .init();

    let root = std::env::var_os("ASTROSTREAM_CONFIG")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            directories::ProjectDirs::from("com", "AstroSoftwareMoon", "AstroStream")
                .map(|d| d.config_dir().to_path_buf())
        })
        .unwrap_or_else(|| std::path::PathBuf::from(".astrostream"));
    let store = Store::new(root);
    let settings = store.load_settings();
    i18n::set_lang(settings.effective_lang());
    ffmpeg::set_custom_path(&settings.ffmpeg_path);

    let mut profile = store
        .load_profile(&settings.profile)
        .unwrap_or_else(|| Profile {
            name: settings.profile.clone(),
            ..Default::default()
        });
    if profile.control.token.is_empty() {
        profile.control.token = services::control::new_token();
        let _ = store.save_profile(&profile);
    }
    let collection = store
        .load_collection(&settings.collection)
        .unwrap_or_else(|| {
            let c = default_collection(&settings.collection, &profile);
            let _ = store.save_collection(&c);
            c
        });
    log::info!(
        "AstroStream {} · config {} · ffmpeg {:?}",
        astro_core::VERSION,
        store.root.display(),
        ffmpeg::ffmpeg_path()
    );

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("AstroStream")
        .with_app_id("astrostream")
        .with_inner_size([1440.0, 880.0])
        .with_min_inner_size([1080.0, 680.0]);
    if let Ok(i) = image::load_from_memory(include_bytes!("../assets/icon-256.png")) {
        let i = i.to_rgba8();
        let (width, height) = i.dimensions();
        viewport = viewport.with_icon(std::sync::Arc::new(egui::IconData {
            rgba: i.into_raw(),
            width,
            height,
        }));
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "AstroStream",
        options,
        Box::new(move |cc| {
            Ok(Box::new(ui::AstroApp::new(
                cc, store, settings, profile, collection, started,
            )))
        }),
    )
}
