//! Right column: properties of the selected source.

use super::theme::*;
use super::AstroApp;
use astro_core::i18n::tr;
use astro_core::layout::{fill_rect, fit_rect};
use astro_core::model::{BackgroundMode, Canvas, Rect, SourceKind, TextStyle};
use eframe::egui::{self, vec2, Color32, CornerRadius, RichText};
use egui_phosphor::regular as icon;

fn color_edit(ui: &mut egui::Ui, c: &mut [u8; 4]) -> bool {
    let mut col = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
    let changed = egui::color_picker::color_edit_button_srgba(
        ui,
        &mut col,
        egui::color_picker::Alpha::OnlyBlend,
    )
    .changed();
    if changed {
        *c = col.to_srgba_unmultiplied();
    }
    changed
}

fn text_style_ui(ui: &mut egui::Ui, st: &mut TextStyle) -> bool {
    let mut ch = false;
    ui.horizontal(|ui| {
        ui.label(tr("size"));
        ch |= ui
            .add(egui::Slider::new(&mut st.size, 12.0..=200.0).integer())
            .changed();
    });
    ui.horizontal(|ui| {
        ui.label(tr("color"));
        ch |= color_edit(ui, &mut st.color);
        ui.add_space(12.0);
        ui.label(tr("background"));
        ch |= color_edit(ui, &mut st.background);
    });
    ui.horizontal(|ui| {
        ch |= toggle(ui, &mut st.bold).changed();
        ui.label(tr("bold"));
        ui.add_space(10.0);
        ch |= toggle(ui, &mut st.outline).changed();
        ui.label(tr("outline"));
    });
    ch
}

pub fn show(app: &mut AstroApp, ui: &mut egui::Ui) {
    let Some(sel) = app.selected else { return };
    let scene_id = app.edited_scene();
    let (mut item, mut source) = {
        let s = app.engine.shared.read();
        let Some(item) = s
            .collection
            .scene(scene_id)
            .and_then(|sc| sc.items.iter().find(|i| i.id == sel))
            .cloned()
        else {
            drop(s);
            app.selected = None;
            return;
        };
        let Some(source) = s.collection.source(item.source).cloned() else {
            return;
        };
        (item, source)
    };
    let orig_item = item.clone();
    let orig_source = source.clone();
    let native = app
        .engine
        .slots
        .get(source.id)
        .and_then(|s| s.size())
        .or_else(|| source.kind.nominal_size())
        .unwrap_or((1280, 720));

    egui::Frame::new()
        .fill(PANEL)
        .corner_radius(CornerRadius::same(R_LG))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(super::scenes::kind_icon(&source.kind))
                        .size(20.0)
                        .color(ACCENT),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut source.name)
                        .desired_width(ui.available_width() - 40.0)
                        .font(egui::FontId::new(15.0, bold())),
                );
                if icon_button(ui, icon::X, tr("close_btn"), false).clicked() {
                    app.selected = None;
                }
            });
            if let Some(st) = app.engine.sources.status(source.id) {
                ui.label(
                    RichText::new(format!("{} {st}", icon::WARNING))
                        .color(YELLOW)
                        .size(12.0),
                );
            }
            ui.add_space(6.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                section_title(ui, tr("properties"));
                kind_ui(app, ui, &mut source.kind);
                ui.add_space(10.0);

                section_title(ui, tr("position"));
                let canvases: Vec<Canvas> = if app.profile.video.vertical_enabled {
                    vec![Canvas::Landscape, Canvas::Portrait]
                } else {
                    vec![Canvas::Landscape]
                };
                for c in canvases {
                    let (cw, chh) = app.canvas_size(c);
                    let (cw, chh) = (cw as f32, chh as f32);
                    let (sw, sh) = (native.0 as f32, native.1 as f32);
                    ui.horizontal(|ui| {
                        let l = item.layout_mut(c);
                        toggle(ui, &mut l.visible);
                        ui.label(
                            RichText::new(if c == Canvas::Landscape {
                                "16:9"
                            } else {
                                "9:16"
                            })
                            .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_button(ui, icon::CROSSHAIR, tr("center"), false).clicked() {
                                l.rect.x = (cw - l.rect.w) / 2.0;
                                l.rect.y = (chh - l.rect.h) / 2.0;
                            }
                            if icon_button(ui, icon::CORNERS_OUT, tr("fill"), false).clicked() {
                                l.rect = fill_rect(sw, sh, cw, chh);
                            }
                            if icon_button(ui, icon::FRAME_CORNERS, tr("fit"), false).clicked() {
                                l.rect = fit_rect(sw, sh, cw, chh);
                            }
                        });
                    });
                    let l = item.layout_mut(c);
                    ui.horizontal(|ui| {
                        let Rect { x, y, w, h } = &mut l.rect;
                        ui.add(egui::DragValue::new(x).prefix("x ").speed(1.0));
                        ui.add(egui::DragValue::new(y).prefix("y ").speed(1.0));
                        ui.add(
                            egui::DragValue::new(w)
                                .prefix("w ")
                                .speed(1.0)
                                .range(4.0..=16000.0),
                        );
                        ui.add(
                            egui::DragValue::new(h)
                                .prefix("h ")
                                .speed(1.0)
                                .range(4.0..=16000.0),
                        );
                    });
                }
                ui.add_space(6.0);
                ui.label(RichText::new(tr("crop")).color(TEXT_DIM));
                ui.horizontal(|ui| {
                    let c = &mut item.crop;
                    ui.add(
                        egui::DragValue::new(&mut c.left)
                            .prefix("L ")
                            .range(0..=native.0),
                    );
                    ui.add(
                        egui::DragValue::new(&mut c.top)
                            .prefix("T ")
                            .range(0..=native.1),
                    );
                    ui.add(
                        egui::DragValue::new(&mut c.right)
                            .prefix("R ")
                            .range(0..=native.0),
                    );
                    ui.add(
                        egui::DragValue::new(&mut c.bottom)
                            .prefix("B ")
                            .range(0..=native.1),
                    );
                });
                ui.add_space(10.0);

                section_title(ui, tr("filters"));
                ui.horizontal(|ui| {
                    ui.label(tr("opacity"));
                    ui.add(
                        egui::Slider::new(&mut source.filters.opacity, 0.0..=1.0).show_value(false),
                    );
                });
                ui.horizontal(|ui| {
                    toggle(ui, &mut source.filters.mirror);
                    ui.label(tr("mirror"));
                });
                if matches!(
                    source.kind,
                    SourceKind::Camera { .. } | SourceKind::Image { .. }
                ) {
                    ui.add_space(8.0);
                    section_title(ui, tr("virtual_bg"));
                    let cur = match &source.filters.background {
                        None => 0,
                        Some(BackgroundMode::Remove) => 1,
                        Some(BackgroundMode::Blur { .. }) => 2,
                        Some(BackgroundMode::Image { .. }) => 3,
                    };
                    let labels = [
                        tr("vbg_off"),
                        tr("vbg_remove"),
                        tr("vbg_blur"),
                        tr("vbg_image"),
                    ];
                    let mut choice = cur;
                    egui::ComboBox::from_id_salt("vbg")
                        .selected_text(labels[cur])
                        .show_ui(ui, |ui| {
                            for (i, l) in labels.iter().enumerate() {
                                ui.selectable_value(&mut choice, i, *l);
                            }
                        });
                    if choice != cur {
                        source.filters.background = match choice {
                            1 => Some(BackgroundMode::Remove),
                            2 => Some(BackgroundMode::Blur { strength: 12 }),
                            3 => rfd::FileDialog::new()
                                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                                .pick_file()
                                .map(|p| BackgroundMode::Image {
                                    path: p.to_string_lossy().into_owned(),
                                }),
                            _ => None,
                        };
                    }
                    if let Some(BackgroundMode::Blur { strength }) = &mut source.filters.background
                    {
                        ui.add(egui::Slider::new(strength, 2..=40).text(tr("size")));
                    }
                    ui.label(RichText::new(tr("vbg_note")).color(TEXT_DIM).size(11.5));
                }
            });
        });

    if item != orig_item || source != orig_source {
        let mut s = app.engine.shared.write();
        if let Some(it) = s
            .collection
            .scene_mut(scene_id)
            .and_then(|sc| sc.items.iter_mut().find(|i| i.id == sel))
        {
            *it = item;
        }
        if let Some(src) = s.collection.source_mut(source.id) {
            *src = source;
        }
        drop(s);
        app.mark_collection_dirty();
        app.engine.tick(&app.profile, true);
    }
}

fn kind_ui(app: &mut AstroApp, ui: &mut egui::Ui, kind: &mut SourceKind) {
    match kind {
        SourceKind::Screen { display } => {
            app.caches.refresh(false);
            let current = app
                .caches
                .displays
                .iter()
                .find(|d| &d.id == display)
                .map(|d| d.name.clone())
                .unwrap_or_else(|| display.clone());
            egui::ComboBox::from_label(tr("display"))
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for d in app.caches.displays.clone() {
                        ui.selectable_value(display, d.id.clone(), d.name);
                    }
                });
        }
        SourceKind::Window { window } => {
            app.caches.refresh(false);
            let current: String = app
                .caches
                .windows
                .iter()
                .find(|w| &w.id == window)
                .map(|w| w.title.clone())
                .unwrap_or_else(|| window.clone())
                .chars()
                .take(30)
                .collect();
            egui::ComboBox::from_label(tr("window"))
                .selected_text(current)
                .width(200.0)
                .show_ui(ui, |ui| {
                    for w in app.caches.windows.clone() {
                        ui.selectable_value(
                            window,
                            w.id.clone(),
                            w.title.chars().take(40).collect::<String>(),
                        );
                    }
                });
            if ui
                .small_button(format!(
                    "{} {}",
                    icon::ARROW_COUNTER_CLOCKWISE,
                    tr("refresh")
                ))
                .clicked()
            {
                app.caches.refresh(true);
            }
        }
        SourceKind::Camera {
            device,
            width,
            height,
            fps,
        } => {
            app.caches.refresh(false);
            let current = app
                .caches
                .cameras
                .iter()
                .find(|c| &c.id == device)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| device.clone());
            egui::ComboBox::from_label(tr("device"))
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for c in app.caches.cameras.clone() {
                        ui.selectable_value(device, c.id.clone(), c.name);
                    }
                });
            let mut res = (*width, *height);
            egui::ComboBox::from_label(tr("resolution"))
                .selected_text(format!("{}×{}", res.0, res.1))
                .show_ui(ui, |ui| {
                    for r in [
                        (640, 480),
                        (1280, 720),
                        (1920, 1080),
                        (2560, 1440),
                        (3840, 2160),
                    ] {
                        ui.selectable_value(&mut res, r, format!("{}×{}", r.0, r.1));
                    }
                });
            (*width, *height) = res;
            egui::ComboBox::from_label(tr("fps"))
                .selected_text(fps.to_string())
                .show_ui(ui, |ui| {
                    for f in [15, 24, 30, 60] {
                        ui.selectable_value(fps, f, f.to_string());
                    }
                });
        }
        SourceKind::Image { path } | SourceKind::Media { path, .. } => {
            ui.horizontal(|ui| {
                let name = std::path::Path::new(path.as_str())
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                ui.label(RichText::new(name).color(TEXT_DIM));
                if ui.button(tr("browse")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_file() {
                        *path = p.to_string_lossy().into_owned();
                    }
                }
            });
            if let SourceKind::Media { looping, .. } = kind {
                ui.horizontal(|ui| {
                    toggle(ui, looping);
                    ui.label(tr("loop"));
                });
            }
        }
        SourceKind::Text { text, style } => {
            ui.add(
                egui::TextEdit::multiline(text)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            text_style_ui(ui, style);
        }
        SourceKind::Color {
            color,
            width,
            height,
        } => {
            ui.horizontal(|ui| {
                ui.label(tr("color"));
                color_edit(ui, color);
            });
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(width).prefix("w ").range(1..=7680));
                ui.add(egui::DragValue::new(height).prefix("h ").range(1..=7680));
            });
        }
        SourceKind::Browser { url, width, height } => {
            ui.label(tr("url"));
            ui.add(egui::TextEdit::singleline(url).desired_width(f32::INFINITY));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(width).prefix("w ").range(64..=3840));
                ui.add(egui::DragValue::new(height).prefix("h ").range(64..=2160));
            });
        }
        SourceKind::Alerts { style } => {
            ui.horizontal(|ui| {
                ui.label(tr("color"));
                color_edit(ui, &mut style.accent);
            });
            ui.horizontal(|ui| {
                let label = style
                    .image
                    .as_deref()
                    .and_then(|p| std::path::Path::new(p).file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| tr("kind_image").to_string());
                if ui.button(format!("{} {label}", icon::IMAGE)).clicked() {
                    style.image = rfd::FileDialog::new()
                        .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"])
                        .pick_file()
                        .map(|p| p.to_string_lossy().into_owned());
                }
                if style.image.is_some() && icon_button(ui, icon::X, "", false).clicked() {
                    style.image = None;
                }
            });
            ui.horizontal(|ui| {
                toggle(ui, &mut style.sound_enabled);
                ui.label(tr("alert_sound"));
            });
            if style.sound_enabled {
                ui.horizontal(|ui| {
                    let label = style
                        .sound
                        .as_deref()
                        .and_then(|p| std::path::Path::new(p).file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| tr("builtin_chime").to_string());
                    if ui.button(format!("{} {label}", icon::MUSIC_NOTE)).clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("Audio", &["wav", "mp3", "ogg", "flac", "m4a"])
                            .pick_file()
                        {
                            style.sound = Some(p.to_string_lossy().into_owned());
                        }
                    }
                    if style.sound.is_some() && icon_button(ui, icon::X, "", false).clicked() {
                        style.sound = None;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("volume"));
                    ui.add(egui::Slider::new(&mut style.volume_db, -40.0..=6.0).suffix(" dB"));
                });
            }
            if primary_button(
                ui,
                tr("test_alert"),
                icon::BELL,
                vec2(150.0, 30.0),
                (ACCENT, ACCENT2),
            )
            .clicked()
            {
                app.execute(astro_core::control::Command::ShowAlert {
                    kind: astro_core::alerts::AlertKind::Subscribe,
                    user: "AstroFan".into(),
                    amount: None,
                    message: Some("¡Hola desde AstroStream!".into()),
                });
            }
            ui.label(RichText::new(tr("alerts_note")).color(TEXT_DIM).size(11.5));
        }
        SourceKind::Captions {
            audio_source,
            style,
        } => {
            let audio: Vec<(u64, String)> = app
                .engine
                .shared
                .read()
                .collection
                .audio
                .iter()
                .map(|a| (a.id, a.name.clone()))
                .collect();
            let current = audio
                .iter()
                .find(|(id, _)| Some(*id) == *audio_source)
                .map(|(_, n)| n.clone())
                .unwrap_or_else(|| "—".into());
            egui::ComboBox::from_label(tr("microphone"))
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for (id, n) in audio {
                        ui.selectable_value(audio_source, Some(id), n);
                    }
                });
            text_style_ui(ui, style);
            ui.label(
                RichText::new(tr("captions_note"))
                    .color(TEXT_DIM)
                    .size(11.5),
            );
        }
    }
}
