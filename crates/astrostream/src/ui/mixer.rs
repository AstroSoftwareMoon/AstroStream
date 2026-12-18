//! Bottom: audio mixer strips and the per-source filters window.

use super::theme::*;
use super::AstroApp;
use astro_core::audio::{
    AudioKind, AudioSource, CompressorSettings, EqSettings, GateSettings, MonitorMode, TRACKS,
};
use astro_core::i18n::tr;
use eframe::egui::{self, vec2, CornerRadius, FontId, RichText, Sense};
use egui_phosphor::regular as icon;

pub fn show(app: &mut AstroApp, ui: &mut egui::Ui) {
    let sources = app.engine.shared.read().collection.audio.clone();
    egui::Frame::new()
        .fill(PANEL)
        .corner_radius(CornerRadius::same(R_LG))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                section_title(ui, tr("mixer"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = icon_button(ui, icon::PLUS, tr("add_audio"), false);
                    egui::Popup::menu(&r).show(|ui| add_audio_menu(app, ui));
                });
            });
            egui::ScrollArea::horizontal()
                .id_salt("mixer-scroll")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let mut changed = None;
                        for s in &sources {
                            if let Some(n) = strip(app, ui, s) {
                                changed = Some(n);
                            }
                        }
                        if let Some(n) = changed {
                            let mut sh = app.engine.shared.write();
                            if let Some(a) = sh.collection.audio.iter_mut().find(|a| a.id == n.id) {
                                *a = n;
                            }
                            drop(sh);
                            app.mark_collection_dirty();
                        }
                        master(app, ui);
                    });
                });
        });
}

fn strip(app: &mut AstroApp, ui: &mut egui::Ui, s: &AudioSource) -> Option<AudioSource> {
    let mut n = s.clone();
    let stats = app.engine.audio.stats(s.id);
    let err = app.engine.audio.error(s.id);
    card_frame().show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_width(250.0);
            ui.horizontal(|ui| {
                let ic = match s.kind {
                    AudioKind::Input { .. } => icon::MICROPHONE,
                    AudioKind::Desktop { .. } => icon::SPEAKER_HIGH,
                };
                ui.label(RichText::new(ic).size(16.0).color(if s.muted {
                    TEXT_FAINT
                } else {
                    ACCENT
                }));
                let name: String = s.name.chars().take(18).collect();
                ui.label(RichText::new(name).font(FontId::new(13.0, semibold())));
                if s.filters.noise_suppression {
                    ui.label(RichText::new(icon::SPARKLE).size(12.0).color(ACCENT2))
                        .on_hover_text(tr("noise_suppression"));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, icon::SLIDERS, tr("filters"), false).clicked() {
                        app.filters_for = Some(s.id);
                    }
                    if icon_button(
                        ui,
                        icon::HEADPHONES,
                        tr("monitor"),
                        s.monitor != MonitorMode::Off,
                    )
                    .clicked()
                    {
                        n.monitor = if s.monitor == MonitorMode::Off {
                            MonitorMode::MonitorAndOutput
                        } else {
                            MonitorMode::Off
                        };
                    }
                    let mute_icon = if s.muted {
                        icon::SPEAKER_SLASH
                    } else {
                        icon::SPEAKER_HIGH
                    };
                    let r = icon_button(
                        ui,
                        mute_icon,
                        if s.muted { tr("unmute") } else { tr("mute") },
                        false,
                    );
                    if s.muted {
                        ui.painter().rect_filled(
                            r.rect,
                            CornerRadius::same(R_SM),
                            LIVE.gamma_multiply(0.25),
                        );
                        ui.painter().text(
                            r.rect.center(),
                            egui::Align2::CENTER_CENTER,
                            mute_icon,
                            FontId::proportional(16.0),
                            LIVE,
                        );
                    }
                    if r.clicked() {
                        n.muted = !s.muted;
                    }
                });
            });
            if let Some(e) = &err {
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        icon::WARNING,
                        e.chars().take(60).collect::<String>()
                    ))
                    .size(11.0)
                    .color(YELLOW),
                );
            } else {
                meter(ui, 226.0, &stats.reading, s.muted);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().slider_width = 168.0;
                ui.add(egui::Slider::new(&mut n.volume_db, -60.0..=12.0).show_value(false));
                ui.label(
                    RichText::new(format!("{:+.1} dB", n.volume_db))
                        .size(11.5)
                        .color(TEXT_DIM),
                );
            });
        })
    });
    (n != *s).then_some(n)
}

fn master(app: &mut AstroApp, ui: &mut egui::Ui) {
    let readings = app.engine.audio.track_stats(0);
    card_frame().fill(CARD_ACTIVE).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_width(200.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon::WAVEFORM).size(16.0).color(ACCENT2));
                ui.label(RichText::new(tr("master")).font(FontId::new(13.0, semibold())));
            });
            meter(ui, 176.0, &readings, false);
            ui.label(
                RichText::new(format!(
                    "{:.1} dBFS",
                    readings[0].peak_db.max(readings[1].peak_db).max(-60.0)
                ))
                .size(11.5)
                .color(TEXT_DIM),
            );
        })
    });
}

fn add_audio_menu(app: &mut AstroApp, ui: &mut egui::Ui) {
    app.caches.refresh(false);
    ui.set_min_width(240.0);
    ui.menu_button(
        format!("{}   {}", icon::MICROPHONE, tr("microphone")),
        |ui| {
            let mut devices = vec![String::new()];
            devices.extend(app.caches.inputs.clone());
            for d in devices {
                let label = if d.is_empty() {
                    tr("default_device").to_string()
                } else {
                    d.clone()
                };
                if ui.button(label).clicked() {
                    let name = if d.is_empty() {
                        tr("microphone").to_string()
                    } else {
                        d.chars().take(24).collect()
                    };
                    let mut sh = app.engine.shared.write();
                    let bit = sh.collection.audio.len() + 1;
                    let mut a = AudioSource::microphone(name, d.clone());
                    a.tracks = 1 | (1 << bit.min(TRACKS - 1));
                    sh.collection.audio.push(a);
                    drop(sh);
                    app.mark_collection_dirty();
                    ui.close();
                }
            }
        },
    );
    if crate::platform::supports_desktop_audio()
        && ui
            .button(format!("{}   {}", icon::SPEAKER_HIGH, tr("desktop_audio")))
            .clicked()
    {
        let mut sh = app.engine.shared.write();
        let bit = sh.collection.audio.len() + 1;
        sh.collection.audio.push(AudioSource::new(
            tr("desktop_audio"),
            AudioKind::Desktop {
                device: String::new(),
            },
            bit,
        ));
        drop(sh);
        app.mark_collection_dirty();
        ui.close();
    }
}

fn db_slider(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) -> bool {
    ui.horizontal(|ui| {
        ui.add_sized(
            vec2(90.0, 20.0),
            egui::Label::new(RichText::new(label).color(TEXT_DIM)),
        );
        ui.add(egui::Slider::new(v, range).suffix(suffix)).changed()
    })
    .inner
}

pub fn filters_window(app: &mut AstroApp, ctx: &egui::Context) {
    let Some(id) = app.filters_for else { return };
    let Some(src) = app
        .engine
        .shared
        .read()
        .collection
        .audio
        .iter()
        .find(|a| a.id == id)
        .cloned()
    else {
        app.filters_for = None;
        return;
    };
    let mut s = src.clone();
    let stats = app.engine.audio.stats(id);
    let mut open = true;
    let mut delete = false;
    egui::Window::new(
        RichText::new(format!("{}  {} — {}", icon::SLIDERS, tr("filters"), s.name))
            .font(FontId::new(15.0, bold())),
    )
    .id(egui::Id::unique("filters"))
    .open(&mut open)
    .collapsible(false)
    .resizable(false)
    .default_width(420.0)
    .show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label(tr("name"));
            ui.text_edit_singleline(&mut s.name);
        });
        if let AudioKind::Input { device } = &mut s.kind {
            let mut devices = vec![String::new()];
            devices.extend(app.caches.inputs.clone());
            egui::ComboBox::from_label(tr("device"))
                .selected_text(if device.is_empty() {
                    tr("default_device").to_string()
                } else {
                    device.clone()
                })
                .show_ui(ui, |ui| {
                    for d in devices {
                        let l = if d.is_empty() {
                            tr("default_device").to_string()
                        } else {
                            d.clone()
                        };
                        ui.selectable_value(device, d, l);
                    }
                });
        }
        meter(ui, 380.0, &stats.reading, s.muted);
        ui.add_space(8.0);

        db_slider(ui, tr("gain"), &mut s.filters.gain_db, -20.0..=30.0, " dB");
        ui.add_space(4.0);
        toggle_row(
            ui,
            tr("noise_suppression"),
            &mut s.filters.noise_suppression,
        );
        ui.add_space(4.0);

        let mut gate = s.filters.gate.is_some();
        if toggle_row(ui, tr("noise_gate"), &mut gate).changed() {
            s.filters.gate = gate.then(GateSettings::default);
        }
        if let Some(g) = &mut s.filters.gate {
            ui.indent("gate", |ui| {
                db_slider(ui, tr("open"), &mut g.open_db, -80.0..=0.0, " dB");
                db_slider(ui, tr("close"), &mut g.close_db, -80.0..=0.0, " dB");
                db_slider(ui, tr("release"), &mut g.release_ms, 10.0..=1000.0, " ms");
                ui.label(
                    RichText::new(if stats.gate_open {
                        format!("{} {}", icon::CIRCLE, tr("open"))
                    } else {
                        format!("{} {}", icon::CIRCLE, tr("close"))
                    })
                    .color(if stats.gate_open { GREEN } else { TEXT_FAINT })
                    .size(11.5),
                );
            });
        }
        let mut eq = s.filters.eq.is_some();
        if toggle_row(ui, tr("equalizer"), &mut eq).changed() {
            s.filters.eq = eq.then(EqSettings::default);
        }
        if let Some(e) = &mut s.filters.eq {
            ui.indent("eq", |ui| {
                db_slider(ui, tr("low"), &mut e.low_db, -15.0..=15.0, " dB");
                db_slider(ui, tr("mid"), &mut e.mid_db, -15.0..=15.0, " dB");
                db_slider(ui, tr("high"), &mut e.high_db, -15.0..=15.0, " dB");
            });
        }
        let mut comp = s.filters.compressor.is_some();
        if toggle_row(ui, tr("compressor"), &mut comp).changed() {
            s.filters.compressor = comp.then(CompressorSettings::default);
        }
        if let Some(c) = &mut s.filters.compressor {
            ui.indent("comp", |ui| {
                db_slider(ui, tr("threshold"), &mut c.threshold_db, -60.0..=0.0, " dB");
                db_slider(ui, tr("ratio"), &mut c.ratio, 1.0..=20.0, ":1");
                db_slider(ui, tr("attack"), &mut c.attack_ms, 1.0..=100.0, " ms");
                db_slider(ui, tr("release"), &mut c.release_ms, 10.0..=1000.0, " ms");
                db_slider(ui, tr("makeup"), &mut c.makeup_db, 0.0..=24.0, " dB");
                let red = stats.comp_reduction_db;
                let (r, _) = ui.allocate_exact_size(vec2(300.0, 6.0), Sense::hover());
                ui.painter()
                    .rect_filled(r, CornerRadius::same(3), CARD_ACTIVE);
                let w = (-red / 24.0).clamp(0.0, 1.0) * r.width();
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(r.min, vec2(w, r.height())),
                    CornerRadius::same(3),
                    YELLOW,
                );
            });
        }
        ui.add_space(8.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(tr("monitor"));
            egui::ComboBox::from_id_salt("monitor-mode")
                .selected_text(match s.monitor {
                    MonitorMode::Off => tr("monitor_off"),
                    MonitorMode::MonitorAndOutput => tr("monitor_and_output"),
                    MonitorMode::MonitorOnly => tr("monitor_only"),
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut s.monitor, MonitorMode::Off, tr("monitor_off"));
                    ui.selectable_value(
                        &mut s.monitor,
                        MonitorMode::MonitorAndOutput,
                        tr("monitor_and_output"),
                    );
                    ui.selectable_value(
                        &mut s.monitor,
                        MonitorMode::MonitorOnly,
                        tr("monitor_only"),
                    );
                });
        });
        ui.horizontal(|ui| {
            ui.label(tr("tracks"));
            for t in 0..TRACKS {
                let mut on = s.tracks & (1 << t) != 0;
                if ui.checkbox(&mut on, format!("{}", t + 1)).changed() {
                    if on {
                        s.tracks |= 1 << t;
                    } else {
                        s.tracks &= !(1 << t);
                    }
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("sync_offset"));
            ui.add(
                egui::DragValue::new(&mut s.sync_offset_ms)
                    .range(0..=2000)
                    .suffix(" ms"),
            );
        });
        ui.add_space(6.0);
        if ui
            .button(RichText::new(format!("{} {}", icon::TRASH, tr("delete"))).color(LIVE))
            .clicked()
        {
            delete = true;
        }
    });
    if delete {
        app.engine
            .shared
            .write()
            .collection
            .audio
            .retain(|a| a.id != id);
        app.filters_for = None;
        app.mark_collection_dirty();
        return;
    }
    if s != src {
        let mut sh = app.engine.shared.write();
        if let Some(a) = sh.collection.audio.iter_mut().find(|a| a.id == id) {
            *a = s;
        }
        drop(sh);
        app.mark_collection_dirty();
    }
    if !open {
        app.filters_for = None;
    }
}
