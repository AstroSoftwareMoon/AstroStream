//! Settings window.

use super::theme::*;
use super::{AstroApp, Page};
use astro_core::alerts::AlertKind;
use astro_core::control::Command;
use astro_core::encode::{Codec, Container, EncoderKind, Preset};
use astro_core::i18n::{self, tr, Lang};
use astro_core::model::Canvas;
use astro_core::services::{Destination, Platform};
use eframe::egui::{self, vec2, Color32, CornerRadius, FontId, RichText};
use egui_phosphor::regular as icon;

const PAGES: [(Page, &str, &str); 11] = [
    (Page::General, icon::GEAR_SIX, "general"),
    (Page::Video, icon::MONITOR, "video"),
    (Page::Output, icon::RECORD, "output"),
    (Page::Stream, icon::BROADCAST, "stream"),
    (Page::Destinations, icon::GLOBE, "destinations"),
    (Page::Hotkeys, icon::KEYBOARD, "hotkeys"),
    (Page::Alerts, icon::BELL, "alerts"),
    (Page::Plugins, icon::PUZZLE_PIECE, "plugins"),
    (Page::Ai, icon::SPARKLE, "ai_assistant"),
    (Page::Profiles, icon::EXPORT, "profiles"),
    (Page::About, icon::SHIELD_CHECK, "about"),
];

fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.add_sized(
            vec2(200.0, 24.0),
            egui::Label::new(RichText::new(label).color(TEXT_DIM)),
        );
        add(ui);
    });
}

fn preset_label(p: Preset) -> &'static str {
    match p {
        Preset::Fast => tr("preset_fast"),
        Preset::Balanced => tr("preset_balanced"),
        Preset::Quality => tr("preset_quality"),
    }
}

fn encoder_combo(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut EncoderKind,
    detected: &Option<Vec<EncoderKind>>,
) {
    let label = |k: EncoderKind| {
        if k == EncoderKind::Auto {
            match detected.as_ref().and_then(|d| d.first()) {
                Some(best) => format!("{} → {}", tr("encoder_auto"), best.label()),
                None => tr("encoder_auto").to_string(),
            }
        } else {
            k.label().to_string()
        }
    };
    egui::ComboBox::from_id_salt(id)
        .width(260.0)
        .selected_text(label(*value))
        .show_ui(ui, |ui| {
            ui.selectable_value(value, EncoderKind::Auto, label(EncoderKind::Auto));
            for k in EncoderKind::AUTO_ORDER {
                let available = detected.as_ref().is_none_or(|d| d.contains(&k));
                let text = if available {
                    k.label().to_string()
                } else {
                    format!("{} ({})", k.label(), tr("not_available"))
                };
                ui.add_enabled_ui(available, |ui| {
                    ui.selectable_value(value, k, text);
                });
            }
        });
}

pub fn show(app: &mut AstroApp, ctx: &egui::Context) {
    // Dim the app behind.
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("settings-dim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let r = ui.allocate_rect(screen, egui::Sense::click());
            ui.painter()
                .rect_filled(screen, CornerRadius::ZERO, Color32::from_black_alpha(150));
            if r.clicked() {
                app.show_settings = false;
            }
        });
    let before = app.profile.clone();
    let size = vec2(
        860.0f32.min(screen.width() - 40.0),
        600.0f32.min(screen.height() - 40.0),
    );
    egui::Area::new(egui::Id::unique("settings"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(PANEL)
                .stroke(egui::Stroke::new(1.0, BORDER))
                .corner_radius(CornerRadius::same(20))
                .shadow(ui.visuals().window_shadow)
                .inner_margin(egui::Margin::same(0))
                .show(ui, |ui| {
                    ui.set_min_size(size);
                    ui.set_max_size(size);
                    ui.horizontal_top(|ui| {
                        // Navigation.
                        egui::Frame::new()
                            .fill(BG)
                            .corner_radius(CornerRadius {
                                nw: 20,
                                sw: 20,
                                ne: 0,
                                se: 0,
                            })
                            .inner_margin(egui::Margin::same(14))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(190.0);
                                    ui.set_min_height(size.y - 28.0);
                                    ui.label(
                                        RichText::new(tr("settings"))
                                            .font(FontId::new(20.0, bold())),
                                    );
                                    ui.add_space(10.0);
                                    for (page, ic, key) in PAGES {
                                        let active = app.page == page;
                                        let (rect, resp) = ui.allocate_exact_size(
                                            vec2(ui.available_width(), 34.0),
                                            egui::Sense::click(),
                                        );
                                        let hover = ui.ctx().animate_bool_with_time(
                                            resp.id,
                                            resp.hovered(),
                                            0.1,
                                        );
                                        let a = ui.ctx().animate_bool_with_time(
                                            resp.id.with("a"),
                                            active,
                                            0.15,
                                        );
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(R_SM),
                                            lerp(lerp(BG, CARD_HOVER, hover), CARD_ACTIVE, a),
                                        );
                                        ui.painter().text(
                                            rect.left_center() + vec2(14.0, 0.0),
                                            egui::Align2::CENTER_CENTER,
                                            ic,
                                            FontId::proportional(15.0),
                                            if active { ACCENT } else { TEXT_DIM },
                                        );
                                        ui.painter().text(
                                            rect.left_center() + vec2(30.0, 0.0),
                                            egui::Align2::LEFT_CENTER,
                                            tr(key),
                                            FontId::new(13.5, semibold()),
                                            if active { TEXT } else { TEXT_DIM },
                                        );
                                        if resp
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            app.page = page;
                                        }
                                    }
                                });
                            });
                        // Content.
                        ui.vertical(|ui| {
                            ui.add_space(14.0);
                            ui.horizontal(|ui| {
                                let title = PAGES
                                    .iter()
                                    .find(|p| p.0 == app.page)
                                    .map(|p| tr(p.2))
                                    .unwrap_or("");
                                ui.label(RichText::new(title).font(FontId::new(20.0, bold())));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.add_space(14.0);
                                        if icon_button(ui, icon::X, tr("close_btn"), false)
                                            .clicked()
                                        {
                                            app.show_settings = false;
                                        }
                                    },
                                );
                            });
                            ui.add_space(8.0);
                            egui::ScrollArea::vertical()
                                .id_salt("settings-scroll")
                                .show(ui, |ui| {
                                    ui.set_width(size.x - 250.0);
                                    match app.page {
                                        Page::General => general(app, ui),
                                        Page::Video => video(app, ui),
                                        Page::Output => output(app, ui),
                                        Page::Stream => stream(app, ui),
                                        Page::Destinations => destinations(app, ui),
                                        Page::Hotkeys => hotkeys(app, ui),
                                        Page::Alerts => alerts(app, ui),
                                        Page::Plugins => plugins(app, ui),
                                        Page::Ai => ai_page(app, ui),
                                        Page::Profiles => profiles(app, ui),
                                        Page::About => about(app, ui),
                                    }
                                    ui.add_space(20.0);
                                });
                        });
                    });
                });
        });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.show_settings = false;
    }
    if app.profile != before {
        app.profile.sanitize();
        app.mark_profile_dirty();
    }
}

fn general(app: &mut AstroApp, ui: &mut egui::Ui) {
    row(ui, tr("language"), |ui| {
        let current = match app.settings.language {
            None => format!("{} ({})", Lang::system().native_name(), "auto"),
            Some(l) => l.native_name().to_string(),
        };
        let mut choice = app.settings.language;
        egui::ComboBox::from_id_salt("lang")
            .selected_text(current)
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut choice,
                    None,
                    format!("{} (auto)", Lang::system().native_name()),
                );
                ui.selectable_value(&mut choice, Some(Lang::Es), "Español");
                ui.selectable_value(&mut choice, Some(Lang::En), "English");
            });
        if choice != app.settings.language {
            app.settings.language = choice;
            i18n::set_lang(app.settings.effective_lang());
            let _ = app.store.save_settings(&app.settings);
        }
    });
    row(ui, tr("studio_mode"), |ui| {
        let mut on = app.engine.shared.read().studio_mode;
        if toggle(ui, &mut on).changed() {
            app.set_studio_mode(on);
        }
    });
    row(ui, tr("preview"), |ui| {
        let mut on = app.engine.shared.read().preview_enabled;
        if toggle(ui, &mut on).changed() {
            app.engine.shared.write().preview_enabled = on;
        }
    });
    ui.add_space(10.0);
    section_title(ui, tr("kind_captions"));
    ui.label(
        RichText::new(tr("captions_note"))
            .color(TEXT_DIM)
            .size(12.0),
    );
    row(ui, tr("captions_model"), |ui| {
        let name = std::path::Path::new(&app.profile.captions.model_path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "—".into());
        ui.label(RichText::new(name).color(TEXT_DIM));
        if ui
            .button(format!("{} {}", icon::FOLDER_OPEN, tr("browse")))
            .clicked()
        {
            if let Some(p) = rfd::FileDialog::new()
                .add_filter("whisper.cpp", &["bin", "gguf"])
                .pick_file()
            {
                app.profile.captions.model_path = p.to_string_lossy().into_owned();
            }
        }
    });
    row(ui, tr("captions_language"), |ui| {
        let langs = [
            ("auto", "Auto"),
            ("es", "Español"),
            ("en", "English"),
            ("pt", "Português"),
            ("fr", "Français"),
            ("de", "Deutsch"),
            ("it", "Italiano"),
        ];
        let cur = langs
            .iter()
            .find(|l| l.0 == app.profile.captions.language)
            .map(|l| l.1)
            .unwrap_or("Auto");
        egui::ComboBox::from_id_salt("cap-lang")
            .selected_text(cur)
            .show_ui(ui, |ui| {
                for (code, label) in langs {
                    ui.selectable_value(
                        &mut app.profile.captions.language,
                        code.to_string(),
                        label,
                    );
                }
            });
    });
    ui.hyperlink_to(
        tr("get_models"),
        "https://huggingface.co/ggerganov/whisper.cpp/tree/main",
    );
    if let Some(w) = &app.engine.caption_worker {
        ui.label(
            RichText::new(format!("{} {}", icon::CLOSED_CAPTIONING, w.status.lock()))
                .color(TEXT_DIM)
                .size(12.0),
        );
    }
    if !crate::engine::captions::AVAILABLE {
        ui.label(
            RichText::new(format!("{} built without captions", icon::WARNING))
                .color(YELLOW)
                .size(12.0),
        );
    }
    ui.add_space(10.0);
    section_title(ui, "ffmpeg");
    match crate::ffmpeg::ffmpeg_path() {
        Some(p) => {
            ui.label(
                RichText::new(p.display().to_string())
                    .color(TEXT_DIM)
                    .size(12.0),
            );
            if let Some(v) = crate::ffmpeg::version() {
                ui.label(RichText::new(v).color(TEXT_FAINT).size(11.5));
            }
        }
        None => {
            ui.label(
                RichText::new(format!("{} {}", icon::WARNING, tr("ffmpeg_missing"))).color(YELLOW),
            );
        }
    }
    ui.add_space(6.0);
    section_title(ui, tr("detected"));
    match app.engine.detected.lock().clone() {
        Some(list) => {
            ui.horizontal_wrapped(|ui| {
                for k in list {
                    egui::Frame::new()
                        .fill(if k.is_hardware() {
                            ACCENT.gamma_multiply(0.18)
                        } else {
                            CARD
                        })
                        .corner_radius(CornerRadius::same(255))
                        .inner_margin(egui::Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("{} {}", icon::LIGHTNING, k.label()))
                                    .size(12.0),
                            );
                        });
                }
            });
        }
        None => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("…").color(TEXT_DIM));
            });
        }
    }
}

fn video(app: &mut AstroApp, ui: &mut egui::Ui) {
    let v = &mut app.profile.video;
    row(ui, tr("canvas_landscape"), |ui| {
        egui::ComboBox::from_id_salt("land")
            .selected_text(format!("{}×{}", v.landscape.0, v.landscape.1))
            .show_ui(ui, |ui| {
                for r in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
                    ui.selectable_value(&mut v.landscape, r, format!("{}×{}", r.0, r.1));
                }
            });
    });
    row(ui, tr("frame_rate"), |ui| {
        for f in [24, 30, 60] {
            if pill_button(ui, &format!("{f}"), v.fps == f, vec2(52.0, 28.0)).clicked() {
                v.fps = f;
            }
        }
    });
    ui.add_space(8.0);
    row(ui, tr("vertical_enabled"), |ui| {
        toggle(ui, &mut v.vertical_enabled);
    });
    row(ui, tr("canvas_portrait"), |ui| {
        egui::ComboBox::from_id_salt("port")
            .selected_text(format!("{}×{}", v.portrait.0, v.portrait.1))
            .show_ui(ui, |ui| {
                for r in [(720, 1280), (1080, 1920)] {
                    ui.selectable_value(&mut v.portrait, r, format!("{}×{}", r.0, r.1));
                }
            });
    });
    app.engine.shared.write().video = app.profile.video.clone();
}

fn output(app: &mut AstroApp, ui: &mut egui::Ui) {
    let detected = app.engine.detected.lock().clone();
    row(ui, tr("recording_folder"), |ui| {
        ui.label(
            RichText::new(app.recordings_dir.display().to_string())
                .color(TEXT_DIM)
                .size(12.0),
        );
        if ui
            .button(format!("{} {}", icon::FOLDER_OPEN, tr("browse")))
            .clicked()
        {
            if let Some(p) = rfd::FileDialog::new()
                .set_directory(&app.recordings_dir)
                .pick_folder()
            {
                app.profile.record.folder = p.to_string_lossy().into_owned();
                app.recordings_dir = p;
            }
        }
    });
    let r = &mut app.profile.record;
    row(ui, tr("format"), |ui| {
        for (c, l) in [(Container::Mp4, "MP4"), (Container::Mkv, "MKV")] {
            if pill_button(ui, l, r.container == c, vec2(64.0, 28.0)).clicked() {
                r.container = c;
            }
        }
    });
    ui.label(
        RichText::new(tr("format_note"))
            .color(TEXT_FAINT)
            .size(11.5),
    );
    row(ui, tr("encoder"), |ui| {
        encoder_combo(ui, "rec-enc", &mut r.encoder, &detected)
    });
    row(ui, tr("codec"), |ui| {
        for (c, l) in [
            (Codec::H264, "H.264"),
            (Codec::Hevc, "HEVC"),
            (Codec::Av1, "AV1"),
        ] {
            if pill_button(ui, l, r.codec == c, vec2(64.0, 28.0)).clicked() {
                r.codec = c;
            }
        }
    });
    row(ui, tr("preset"), |ui| {
        for p in [Preset::Fast, Preset::Balanced, Preset::Quality] {
            if pill_button(ui, preset_label(p), r.preset == p, vec2(96.0, 28.0)).clicked() {
                r.preset = p;
            }
        }
    });
    row(ui, tr("quality"), |ui| {
        ui.add(egui::Slider::new(&mut r.quality, 14..=32));
    });
    row(ui, tr("audio_bitrate"), |ui| {
        egui::ComboBox::from_id_salt("rec-ab")
            .selected_text(r.audio_kbps.to_string())
            .show_ui(ui, |ui| {
                for k in [128, 160, 192, 256, 320] {
                    ui.selectable_value(&mut r.audio_kbps, k, k.to_string());
                }
            });
    });
    row(ui, tr("record_tracks"), |ui| {
        for t in 0..astro_core::audio::TRACKS {
            let mut on = r.tracks & (1 << t) != 0;
            if ui.checkbox(&mut on, format!("{}", t + 1)).changed() {
                if on {
                    r.tracks |= 1 << t;
                } else {
                    r.tracks &= !(1 << t);
                }
            }
        }
    });
    row(ui, tr("vertical_record"), |ui| {
        toggle(ui, &mut r.record_vertical);
    });
    row(ui, tr("replay_seconds"), |ui| {
        ui.add(egui::Slider::new(&mut r.replay_seconds, 5..=600));
    });
}

fn stream(app: &mut AstroApp, ui: &mut egui::Ui) {
    let detected = app.engine.detected.lock().clone();
    let s = &mut app.profile.stream;
    row(ui, tr("encoder"), |ui| {
        encoder_combo(ui, "st-enc", &mut s.encoder, &detected)
    });
    row(ui, tr("preset"), |ui| {
        for p in [Preset::Fast, Preset::Balanced, Preset::Quality] {
            if pill_button(ui, preset_label(p), s.preset == p, vec2(96.0, 28.0)).clicked() {
                s.preset = p;
            }
        }
    });
    row(ui, &format!("{} (16:9)", tr("bitrate")), |ui| {
        ui.add(
            egui::DragValue::new(&mut s.bitrate_kbps)
                .range(500..=50_000)
                .speed(50)
                .suffix(" kbps"),
        );
    });
    row(ui, &format!("{} (9:16)", tr("bitrate")), |ui| {
        ui.add(
            egui::DragValue::new(&mut s.vertical_bitrate_kbps)
                .range(500..=50_000)
                .speed(50)
                .suffix(" kbps"),
        );
    });
    row(ui, tr("audio_bitrate"), |ui| {
        egui::ComboBox::from_id_salt("st-ab")
            .selected_text(s.audio_kbps.to_string())
            .show_ui(ui, |ui| {
                for k in [96, 128, 160, 192, 256, 320] {
                    ui.selectable_value(&mut s.audio_kbps, k, k.to_string());
                }
            });
    });
    row(ui, tr("keyframe"), |ui| {
        ui.add(
            egui::DragValue::new(&mut s.keyint_s)
                .range(1..=10)
                .suffix(" s"),
        );
    });
    // Platform limits.
    let kbps = s.bitrate_kbps;
    for d in app.profile.destinations.iter().filter(|d| d.enabled) {
        if let Some(max) = d.platform.max_bitrate_kbps() {
            if kbps > max && d.canvas == Canvas::Landscape {
                ui.label(
                    RichText::new(format!("{} {}: max {max} kbps", icon::WARNING, d.name))
                        .color(YELLOW)
                        .size(12.0),
                );
            }
        }
    }
}

fn destinations(app: &mut AstroApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new(format!("{} {}", icon::LOCK, tr("key_local")))
            .color(TEXT_DIM)
            .size(12.0),
    );
    ui.add_space(8.0);
    let statuses = app.engine.relay_statuses();
    let live = app.engine.is_streaming();
    let mut hot = Vec::new();
    let mut remove = None;
    let vertical = app.profile.video.vertical_enabled;
    for (i, d) in app.profile.destinations.iter_mut().enumerate() {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.painter().circle_filled(
                    ui.cursor().min + vec2(6.0, 12.0),
                    6.0,
                    rgb(d.platform.color()),
                );
                ui.add_space(16.0);
                ui.add(
                    egui::TextEdit::singleline(&mut d.name)
                        .desired_width(160.0)
                        .font(FontId::new(14.0, bold())),
                );
                ui.label(RichText::new(d.platform.label()).color(TEXT_DIM));
                if let Some(st) = statuses.iter().find(|s| s.id == d.id) {
                    let (txt, c) = match &st.state {
                        crate::engine::output::RelayState::Live => (
                            format!("{} {:.0} kb/s", tr("connected"), st.bitrate_kbps),
                            GREEN,
                        ),
                        crate::engine::output::RelayState::Connecting => {
                            (tr("connecting").to_string(), YELLOW)
                        }
                        crate::engine::output::RelayState::Reconnecting { attempt, reason } => (
                            format!(
                                "{} #{attempt} {}",
                                tr("reconnecting"),
                                reason.chars().take(40).collect::<String>()
                            ),
                            LIVE,
                        ),
                        crate::engine::output::RelayState::Stopped => {
                            (tr("stopped").to_string(), TEXT_DIM)
                        }
                    };
                    ui.label(
                        RichText::new(format!("{} {txt}", icon::CIRCLE))
                            .color(c)
                            .size(12.0),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, icon::TRASH, tr("delete"), false).clicked() {
                        remove = Some(i);
                    }
                    if toggle(ui, &mut d.enabled).changed() && live {
                        hot.push((d.id, d.enabled));
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(110.0, 22.0),
                    egui::Label::new(RichText::new(tr("server")).color(TEXT_DIM)),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut d.server)
                        .desired_width(f32::INFINITY)
                        .hint_text("rtmp://…"),
                );
            });
            ui.horizontal(|ui| {
                ui.add_sized(
                    vec2(110.0, 22.0),
                    egui::Label::new(RichText::new(tr("stream_key")).color(TEXT_DIM)),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut d.key)
                        .password(true)
                        .desired_width(f32::INFINITY),
                );
            });
            if vertical {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        vec2(110.0, 22.0),
                        egui::Label::new(RichText::new(tr("canvas")).color(TEXT_DIM)),
                    );
                    if pill_button(ui, "16:9", d.canvas == Canvas::Landscape, vec2(60.0, 26.0))
                        .clicked()
                    {
                        d.canvas = Canvas::Landscape;
                    }
                    if pill_button(ui, "9:16", d.canvas == Canvas::Portrait, vec2(60.0, 26.0))
                        .clicked()
                    {
                        d.canvas = Canvas::Portrait;
                    }
                });
            }
            if let Err(k) = d.validate() {
                ui.label(
                    RichText::new(format!("{} {}", icon::WARNING, tr(k)))
                        .color(YELLOW)
                        .size(11.5),
                );
            }
        });
        ui.add_space(6.0);
    }
    if let Some(i) = remove {
        let d = app.profile.destinations.remove(i);
        if live {
            hot.push((d.id, false));
        }
    }
    for (id, on) in hot {
        let profile = app.profile.clone();
        if let Err(e) = app.engine.set_destination_live(&profile, id, on) {
            app.engine.notify(e, true);
        }
    }
    ui.add_space(4.0);
    section_title(ui, tr("add_destination"));
    if primary_button(
        ui,
        tr("add_all_platforms"),
        icon::GLOBE,
        vec2(330.0, 34.0),
        (ACCENT, ACCENT2),
    )
    .clicked()
    {
        for p in [
            Platform::Twitch,
            Platform::YouTube,
            Platform::Kick,
            Platform::TikTok,
        ] {
            if !app.profile.destinations.iter().any(|d| d.platform == p) {
                let mut d = Destination::new(p);
                d.name = unique(&app.profile.destinations, p.label());
                app.profile.destinations.push(d);
            }
        }
        // TikTok streams the vertical canvas.
        app.profile.video.vertical_enabled = true;
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for p in Platform::ALL {
            let (rect, resp) = ui.allocate_exact_size(vec2(116.0, 36.0), egui::Sense::click());
            let hover = ui
                .ctx()
                .animate_bool_with_time(resp.id, resp.hovered(), 0.1);
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(R_MD),
                lerp(CARD, CARD_HOVER, hover),
            );
            ui.painter()
                .circle_filled(rect.left_center() + vec2(16.0, 0.0), 5.0, rgb(p.color()));
            ui.painter().text(
                rect.left_center() + vec2(28.0, 0.0),
                egui::Align2::LEFT_CENTER,
                p.label(),
                FontId::new(13.0, semibold()),
                TEXT,
            );
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                let mut d = Destination::new(p);
                if p == Platform::TikTok && !app.profile.video.vertical_enabled {
                    app.profile.video.vertical_enabled = true;
                }
                d.name = unique(&app.profile.destinations, p.label());
                app.profile.destinations.push(d);
            }
        }
    });
}

fn unique(list: &[Destination], base: &str) -> String {
    let mut name = base.to_string();
    let mut n = 1;
    while list.iter().any(|d| d.name == name) {
        n += 1;
        name = format!("{base} {n}");
    }
    name
}

fn command_label(c: &Command) -> String {
    match c {
        Command::ToggleRecording => format!("{} {}", icon::RECORD, tr("record")),
        Command::ToggleStream => format!("{} {}", icon::BROADCAST, tr("go_live")),
        Command::ToggleReplayBuffer => {
            format!("{} {}", icon::CLOCK_COUNTER_CLOCKWISE, tr("replay_buffer"))
        }
        Command::SaveReplay => format!("{} {}", icon::CLOCK_COUNTER_CLOCKWISE, tr("save_replay")),
        Command::Transition => format!("{} {}", icon::ARROWS_LEFT_RIGHT, tr("transition")),
        Command::ToggleStudioMode => tr("studio_mode").to_string(),
        Command::SetMute { source, .. } => {
            format!("{} {} — {source}", icon::SPEAKER_SLASH, tr("mute"))
        }
        Command::SwitchScene { scene } => format!("{} {scene}", icon::SQUARES_FOUR),
        Command::RunAction { action } => format!("{} {action}", icon::PUZZLE_PIECE),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn hotkeys(app: &mut AstroApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Ctrl / Shift / Alt + F1…F12, A…Z, 0…9")
            .color(TEXT_DIM)
            .size(12.0),
    );
    ui.add_space(6.0);
    let mut remove = None;
    let scenes: Vec<String> = app
        .engine
        .shared
        .read()
        .collection
        .scenes
        .iter()
        .map(|s| s.name.clone())
        .collect();
    for (i, h) in app.profile.hotkeys.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut h.keys)
                    .desired_width(150.0)
                    .font(FontId::new(13.0, semibold())),
            );
            let ok = crate::services::hotkeys::parse(&h.keys).is_some();
            ui.label(
                RichText::new(if ok { icon::CHECK } else { icon::WARNING }).color(if ok {
                    GREEN
                } else {
                    YELLOW
                }),
            );
            ui.label(command_label(&h.command));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, icon::TRASH, tr("delete"), false).clicked() {
                    remove = Some(i);
                }
            });
        });
    }
    if let Some(i) = remove {
        app.profile.hotkeys.remove(i);
    }
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        let mut add = |cmd: Command| {
            app.profile.hotkeys.push(astro_core::control::Hotkey {
                keys: String::new(),
                command: cmd,
            });
        };
        if ui.button(format!("+ {}", tr("record"))).clicked() {
            add(Command::ToggleRecording);
        }
        if ui.button(format!("+ {}", tr("go_live"))).clicked() {
            add(Command::ToggleStream);
        }
        if ui.button(format!("+ {}", tr("transition"))).clicked() {
            add(Command::Transition);
        }
        if ui.button(format!("+ {}", tr("save_replay"))).clicked() {
            add(Command::SaveReplay);
        }
        for s in scenes {
            if ui.button(format!("+ {s}")).clicked() {
                add(Command::SwitchScene { scene: s.clone() });
            }
        }
    });
}

fn alerts(app: &mut AstroApp, ui: &mut egui::Ui) {
    ui.label(RichText::new(tr("alerts_note")).color(TEXT_DIM).size(12.0));
    ui.add_space(8.0);
    row(ui, tr("twitch_channel"), |ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.profile.alerts.twitch_channel)
                .hint_text("astrosoftwaremoon"),
        );
    });
    if !app.profile.alerts.twitch_channel.trim().is_empty() {
        let st = app.services.twitch_status();
        ui.label(
            RichText::new(format!("{} {st}", icon::CIRCLE))
                .color(TEXT_DIM)
                .size(12.0),
        );
    }
    let mut secs = app.profile.alerts.duration_ms as f32 / 1000.0;
    row(ui, tr("alert_duration"), |ui| {
        if ui.add(egui::Slider::new(&mut secs, 2.0..=15.0)).changed() {
            app.profile.alerts.duration_ms = (secs * 1000.0) as u32;
        }
    });
    row(ui, tr("min_amount"), |ui| {
        ui.add(egui::DragValue::new(&mut app.profile.alerts.min_amount).range(0..=100_000));
    });
    ui.add_space(8.0);
    section_title(ui, tr("template"));
    ui.label(
        RichText::new(tr("template_hint"))
            .color(TEXT_FAINT)
            .size(11.5),
    );
    let mut test = None;
    for k in AlertKind::ALL {
        if k == AlertKind::Custom {
            continue;
        }
        ui.horizontal(|ui| {
            let a = &mut app.profile.alerts;
            let mut on = !a.disabled.contains(&k);
            if toggle(ui, &mut on).changed() {
                if on {
                    a.disabled.retain(|x| *x != k);
                } else {
                    a.disabled.push(k);
                }
            }
            ui.add_sized(vec2(120.0, 22.0), egui::Label::new(tr(k.key())));
            let idx = match a.templates.iter().position(|(kk, _)| *kk == k) {
                Some(i) => i,
                None => {
                    a.templates.push((k, String::new()));
                    a.templates.len() - 1
                }
            };
            let sample = astro_core::alerts::AlertEvent::new(k, "{user}", Some(5), None)
                .headline(i18n::lang());
            ui.add(
                egui::TextEdit::singleline(&mut a.templates[idx].1)
                    .hint_text(sample)
                    .desired_width(260.0),
            );
            if icon_button(ui, icon::PLAY, tr("test_alert"), false).clicked() {
                test = Some(k);
            }
        });
    }
    // Don't store empty templates.
    app.profile
        .alerts
        .templates
        .retain(|(_, t)| !t.trim().is_empty());
    if let Some(k) = test {
        app.execute(Command::ShowAlert {
            kind: k,
            user: "AstroFan".into(),
            amount: Some(5),
            message: Some("GG!".into()),
        });
    }
    ui.add_space(12.0);
    section_title(ui, tr("control_server"));
    row(ui, tr("enabled"), |ui| {
        toggle(ui, &mut app.profile.control.enabled);
    });
    row(ui, tr("allow_lan"), |ui| {
        toggle(ui, &mut app.profile.control.allow_lan);
    });
    if let Some(url) = app.services.panel_url() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&url).color(ACCENT).size(12.0));
            if ui
                .button(format!("{} {}", icon::ARROW_SQUARE_OUT, tr("open_panel")))
                .clicked()
            {
                crate::services::open_url(&url);
            }
        });
    }
}

fn plugins(app: &mut AstroApp, ui: &mut egui::Ui) {
    ui.label(RichText::new(tr("plugins_note")).color(TEXT_DIM).size(12.0));
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui
            .button(format!(
                "{} {}",
                icon::FOLDER_OPEN,
                tr("open_plugins_folder")
            ))
            .clicked()
        {
            let dir = app.store.plugins_dir();
            let _ = std::fs::create_dir_all(&dir);
            crate::services::open_url(&dir.to_string_lossy());
        }
        if ui
            .button(format!(
                "{} {}",
                icon::ARROW_COUNTER_CLOCKWISE,
                tr("reload")
            ))
            .clicked()
        {
            app.services.reconfigure(&app.profile);
        }
    });
    ui.add_space(8.0);
    for p in app.services.plugin_list() {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon::PUZZLE_PIECE).color(ACCENT).size(18.0));
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(format!("{} {}", p.name, p.version))
                            .font(FontId::new(14.0, bold())),
                    );
                    if !p.description.is_empty() {
                        ui.label(RichText::new(&p.description).color(TEXT_DIM).size(12.0));
                    }
                    if let Some(e) = &p.error {
                        ui.label(
                            RichText::new(format!("{} {e}", icon::WARNING))
                                .color(YELLOW)
                                .size(12.0),
                        );
                    } else if p.running {
                        ui.label(
                            RichText::new(format!("{} {}", icon::CIRCLE, tr("running")))
                                .color(GREEN)
                                .size(12.0),
                        );
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut on = app.profile.plugins.contains(&p.id);
                    if toggle(ui, &mut on).changed() {
                        if on {
                            app.profile.plugins.push(p.id.clone());
                        } else {
                            app.profile.plugins.retain(|x| x != &p.id);
                        }
                    }
                });
            });
        });
        ui.add_space(6.0);
    }
}

fn ai_page(app: &mut AstroApp, ui: &mut egui::Ui) {
    use astro_core::settings::AiProvider;
    row(ui, tr("enabled"), |ui| {
        toggle(ui, &mut app.profile.ai.enabled);
    });
    row(ui, tr("ai_provider"), |ui| {
        ui.vertical(|ui| {
            for p in AiProvider::ALL {
                let on = app.profile.ai.provider == p;
                if pill_button(ui, p.label(), on, vec2(260.0, 28.0)).clicked() && !on {
                    let ai = &mut app.profile.ai;
                    ai.provider = p;
                    ai.base_url = p.default_url().into();
                    ai.model = p.default_model().into();
                    ai.api_key.clear();
                }
            }
        });
    });
    let ai = &mut app.profile.ai;
    let p = ai.provider;
    row(ui, tr("model"), |ui| {
        let hint = match p {
            AiProvider::Ollama => "llama3.2, qwen2.5, mistral…",
            AiProvider::OpenAi => "gpt-…",
            AiProvider::Anthropic => "claude-opus-5-5",
            AiProvider::Compatible => "model id",
        };
        ui.add(
            egui::TextEdit::singleline(&mut ai.model)
                .hint_text(hint)
                .desired_width(260.0),
        );
    });
    if p != AiProvider::Anthropic {
        row(ui, tr("base_url"), |ui| {
            ui.add(egui::TextEdit::singleline(&mut ai.base_url).desired_width(260.0));
        });
    }
    if p != AiProvider::Ollama {
        row(ui, tr("api_key"), |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut ai.api_key)
                    .password(true)
                    .desired_width(260.0),
            );
        });
    }
    if p == AiProvider::Anthropic {
        ui.label(
            RichText::new(tr("ai_claude_auth"))
                .color(TEXT_FAINT)
                .size(11.5),
        );
    }
    row(ui, tr("context_lines"), |ui| {
        ui.add(egui::Slider::new(&mut ai.context_lines, 5..=200));
    });
    ui.label(RichText::new(tr("persona")).color(TEXT_DIM));
    ui.add(
        egui::TextEdit::multiline(&mut ai.persona)
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .hint_text(
                "Eres el copiloto de un streamer de juegos de carreras. Sé breve y divertido.",
            ),
    );
    let (icon_, note, color) = if p.is_local() {
        (icon::SHIELD_CHECK, tr("ai_privacy_local"), GREEN)
    } else {
        (icon::INFO, tr("ai_privacy_cloud"), TEXT_DIM)
    };
    ui.label(
        RichText::new(format!("{icon_} {note}"))
            .color(color)
            .size(12.0),
    );
    ui.add_space(6.0);
    if primary_button(
        ui,
        tr("ai_test"),
        icon::SPARKLE,
        vec2(140.0, 32.0),
        (ACCENT, ACCENT2),
    )
    .clicked()
    {
        let q = if i18n::lang() == Lang::Es {
            "Saluda al chat en una frase."
        } else {
            "Say hi to chat in one sentence."
        };
        app.show_chat = true;
        if let Err(e) = app.ask_ai(q) {
            app.engine.notify(e, true);
        }
    }
}

fn profiles(app: &mut AstroApp, ui: &mut egui::Ui) {
    section_title(ui, tr("collection"));
    let current = app.engine.shared.read().collection.name.clone();
    ui.horizontal(|ui| {
        let mut chosen = None;
        egui::ComboBox::from_id_salt("collections")
            .selected_text(&current)
            .show_ui(ui, |ui| {
                for n in app.store.list_collections() {
                    if ui.selectable_label(n == current, &n).clicked() {
                        chosen = Some(n);
                    }
                }
            });
        if let Some(n) = chosen.filter(|n| *n != current) {
            if let Some(c) = app.store.load_collection(&n) {
                app.autosave_now();
                app.engine.shared.write().collection = c;
                app.settings.collection = n;
                let _ = app.store.save_settings(&app.settings);
                app.selected = None;
            }
        }
        if ui
            .button(format!("{} {}", icon::EXPORT, tr("export")))
            .clicked()
        {
            let c = app.engine.shared.read().collection.clone();
            if let Some(p) = rfd::FileDialog::new()
                .set_file_name(format!("{}.astrocollection.json", c.name))
                .save_file()
            {
                let _ = std::fs::write(p, c.to_json());
            }
        }
        if ui
            .button(format!("{} {}", icon::DOWNLOAD_SIMPLE, tr("import")))
            .clicked()
        {
            if let Some(p) = rfd::FileDialog::new()
                .add_filter("JSON", &["json"])
                .pick_file()
            {
                match std::fs::read_to_string(&p)
                    .map_err(|e| e.to_string())
                    .and_then(|t| astro_core::model::SceneCollection::from_json(&t))
                {
                    Ok(c) => {
                        app.autosave_now();
                        app.settings.collection = c.name.clone();
                        let _ = app.store.save_collection(&c);
                        let _ = app.store.save_settings(&app.settings);
                        app.engine.shared.write().collection = c;
                        app.selected = None;
                    }
                    Err(e) => app.engine.notify(e, true),
                }
            }
        }
    });
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.new_name)
                .hint_text(tr("name"))
                .desired_width(180.0),
        );
        if ui.button(format!("+ {}", tr("new"))).clicked() && !app.new_name.trim().is_empty() {
            app.autosave_now();
            let mut c = astro_core::model::SceneCollection::empty(app.new_name.trim());
            c.audio = app.engine.shared.read().collection.audio.clone();
            let _ = app.store.save_collection(&c);
            app.settings.collection = c.name.clone();
            let _ = app.store.save_settings(&app.settings);
            app.engine.shared.write().collection = c;
            app.new_name.clear();
        }
    });
    ui.add_space(14.0);
    section_title(ui, tr("profile"));
    ui.horizontal(|ui| {
        let current = app.profile.name.clone();
        let mut chosen = None;
        egui::ComboBox::from_id_salt("profiles")
            .selected_text(&current)
            .show_ui(ui, |ui| {
                for n in app.store.list_profiles() {
                    if ui.selectable_label(n == current, &n).clicked() {
                        chosen = Some(n);
                    }
                }
            });
        if let Some(n) = chosen.filter(|n| *n != current) {
            if let Some(p) = app.store.load_profile(&n) {
                app.autosave_now();
                app.profile = p;
                app.settings.profile = n;
                let _ = app.store.save_settings(&app.settings);
            }
        }
        if ui
            .button(format!("{} {}", icon::EXPORT, tr("export")))
            .clicked()
        {
            let json = app.profile.export_json(app.export_keys);
            if let Some(p) = rfd::FileDialog::new()
                .set_file_name(format!("{}.astroprofile.json", app.profile.name))
                .save_file()
            {
                let _ = std::fs::write(p, json);
            }
        }
        if ui
            .button(format!("{} {}", icon::DOWNLOAD_SIMPLE, tr("import")))
            .clicked()
        {
            if let Some(p) = rfd::FileDialog::new()
                .add_filter("JSON", &["json"])
                .pick_file()
            {
                match std::fs::read_to_string(&p)
                    .map_err(|e| e.to_string())
                    .and_then(|t| astro_core::settings::Profile::from_json(&t))
                {
                    Ok(p) => {
                        app.autosave_now();
                        app.settings.profile = p.name.clone();
                        app.profile = p;
                        let _ = app.store.save_settings(&app.settings);
                    }
                    Err(e) => app.engine.notify(e, true),
                }
            }
        }
    });
    ui.horizontal(|ui| {
        toggle(ui, &mut app.export_keys);
        ui.label(tr("export_keys"));
    });
}

fn about(app: &mut AstroApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(64.0, 64.0), egui::Sense::hover());
        logo(ui.painter(), r.center(), 60.0);
        ui.vertical(|ui| {
            ui.label(RichText::new("AstroStream").font(FontId::new(24.0, bold())));
            ui.label(RichText::new(format!("v{} · MIT", astro_core::VERSION)).color(TEXT_DIM));
            ui.label(
                RichText::new(format!(
                    "{} {} ms",
                    tr("startup_time"),
                    app.startup.as_millis()
                ))
                .color(TEXT_DIM)
                .size(12.0),
            );
        });
    });
    ui.add_space(12.0);
    card_frame().show(ui, |ui| {
        ui.label(
            RichText::new(format!("{}  {}", icon::SHIELD_CHECK, tr("about")))
                .font(FontId::new(14.0, bold()))
                .color(GREEN),
        );
        ui.label(tr("privacy_text"));
    });
    ui.add_space(8.0);
    ui.hyperlink_to(
        "github.com/AstroSoftwareMoon/AstroStream",
        "https://github.com/AstroSoftwareMoon/AstroStream",
    );
    ui.label(RichText::new("Inter font © The Inter Project Authors (OFL 1.1) · Phosphor Icons (MIT) · RNNoise (BSD)").color(TEXT_FAINT).size(11.0));
}

impl AstroApp {
    pub fn autosave_now(&mut self) {
        let c = self.engine.shared.read().collection.clone();
        let _ = self.store.save_collection(&c);
        let _ = self.store.save_profile(&self.profile);
    }
}
