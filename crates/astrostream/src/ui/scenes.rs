//! Left column: scenes and the sources of the edited scene.

use super::theme::*;
use super::AstroApp;
use astro_core::i18n::tr;
use astro_core::model::{AlertStyle, Id, Source, SourceKind, TextStyle};
use eframe::egui::{self, vec2, Color32, CornerRadius, FontId, RichText, Sense};
use egui_phosphor::regular as icon;

pub fn kind_icon(k: &SourceKind) -> &'static str {
    match k {
        SourceKind::Screen { .. } => icon::MONITOR,
        SourceKind::Window { .. } => icon::APP_WINDOW,
        SourceKind::Camera { .. } => icon::VIDEO_CAMERA,
        SourceKind::Image { .. } => icon::IMAGE,
        SourceKind::Text { .. } => icon::TEXT_T,
        SourceKind::Color { .. } => icon::PALETTE,
        SourceKind::Media { .. } => icon::FILM_STRIP,
        SourceKind::Browser { .. } => icon::GLOBE,
        SourceKind::Alerts { .. } => icon::BELL,
        SourceKind::Captions { .. } => icon::CLOSED_CAPTIONING,
    }
}

impl AstroApp {
    /// The scene the editor works on (preview in studio mode).
    pub fn edited_scene(&self) -> Id {
        let s = self.engine.shared.read();
        if s.studio_mode {
            s.collection.preview
        } else {
            s.collection.program
        }
    }

    pub fn add_source(&mut self, src: Source, size: (u32, u32)) {
        let scene = self.edited_scene();
        let canvases = self.canvases();
        let item = self
            .engine
            .shared
            .write()
            .collection
            .add_source_to_scene(scene, src, size, canvases);
        self.selected = item;
        self.show_props = true;
        self.mark_collection_dirty();
        self.engine.tick(&self.profile, true);
    }

    fn unique_name(&self, base: &str) -> String {
        let s = self.engine.shared.read();
        let mut n = 1;
        let mut name = base.to_string();
        while s.collection.sources.iter().any(|x| x.name == name) {
            n += 1;
            name = format!("{base} {n}");
        }
        name
    }

    fn add_source_menu(&mut self, ui: &mut egui::Ui) {
        self.caches.refresh(false);
        ui.set_min_width(240.0);
        let item = |ui: &mut egui::Ui, ic: &str, label: &str| ui.button(format!("{ic}   {label}"));

        ui.menu_button(format!("{}   {}", icon::MONITOR, tr("kind_screen")), |ui| {
            for d in self.caches.displays.clone() {
                if ui.button(&d.name).clicked() {
                    let name = self.unique_name(tr("kind_screen"));
                    self.add_source(
                        Source::new(
                            name,
                            SourceKind::Screen {
                                display: d.id.clone(),
                            },
                        ),
                        (d.w, d.h),
                    );
                    ui.close();
                }
            }
            if self.caches.displays.is_empty() {
                ui.label(RichText::new(tr("not_available")).color(TEXT_DIM));
            }
        });
        if crate::platform::supports_window_capture() {
            ui.menu_button(
                format!("{}   {}", icon::APP_WINDOW, tr("kind_window")),
                |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(360.0)
                        .show(ui, |ui| {
                            for w in self.caches.windows.clone() {
                                let label: String = w.title.chars().take(48).collect();
                                if ui.button(label).clicked() {
                                    let name = self
                                        .unique_name(&w.title.chars().take(24).collect::<String>());
                                    self.add_source(
                                        Source::new(
                                            name,
                                            SourceKind::Window {
                                                window: w.id.clone(),
                                            },
                                        ),
                                        (w.w, w.h),
                                    );
                                    ui.close();
                                }
                            }
                        });
                },
            );
        }
        ui.menu_button(
            format!("{}   {}", icon::VIDEO_CAMERA, tr("kind_camera")),
            |ui| {
                for c in self.caches.cameras.clone() {
                    if ui.button(&c.name).clicked() {
                        let name = self.unique_name(&c.name);
                        self.add_source(
                            Source::new(
                                name,
                                SourceKind::Camera {
                                    device: c.id.clone(),
                                    width: 1280,
                                    height: 720,
                                    fps: 30,
                                },
                            ),
                            (1280, 720),
                        );
                        ui.close();
                    }
                }
                if self.caches.cameras.is_empty() {
                    ui.label(RichText::new(tr("not_available")).color(TEXT_DIM));
                }
            },
        );
        ui.separator();
        if item(ui, icon::TEXT_T, tr("kind_text")).clicked() {
            let style = TextStyle::default();
            let text = "AstroStream".to_string();
            let f = crate::engine::text::render_text(&text, &style);
            let name = self.unique_name(tr("kind_text"));
            self.add_source(
                Source::new(name, SourceKind::Text { text, style }),
                (f.w, f.h),
            );
            ui.close();
        }
        if item(ui, icon::IMAGE, tr("kind_image")).clicked() {
            ui.close();
            if let Some(p) = rfd::FileDialog::new()
                .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp", "bmp"])
                .pick_file()
            {
                let size = image::image_dimensions(&p).unwrap_or((640, 360));
                let name = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let name = self.unique_name(&name);
                self.add_source(
                    Source::new(
                        name,
                        SourceKind::Image {
                            path: p.to_string_lossy().into_owned(),
                        },
                    ),
                    size,
                );
            }
        }
        if item(ui, icon::FILM_STRIP, tr("kind_media")).clicked() {
            ui.close();
            if let Some(p) = rfd::FileDialog::new()
                .add_filter("Video", &["mp4", "mkv", "mov", "webm", "gif", "avi", "m4v"])
                .pick_file()
            {
                let path = p.to_string_lossy().into_owned();
                let size = crate::ffmpeg::probe_size(&path).unwrap_or((1280, 720));
                let name = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let name = self.unique_name(&name);
                self.add_source(
                    Source::new(
                        name,
                        SourceKind::Media {
                            path,
                            looping: true,
                        },
                    ),
                    size,
                );
            }
        }
        if item(ui, icon::PALETTE, tr("kind_color")).clicked() {
            let name = self.unique_name(tr("kind_color"));
            let (w, h) = self.profile.video.landscape;
            self.add_source(
                Source::new(
                    name,
                    SourceKind::Color {
                        color: [24, 18, 40, 255],
                        width: w,
                        height: h,
                    },
                ),
                (w, h),
            );
            ui.close();
        }
        if item(ui, icon::GLOBE, tr("kind_browser")).clicked() {
            let name = self.unique_name(tr("kind_browser"));
            self.add_source(
                Source::new(
                    name,
                    SourceKind::Browser {
                        url: "https://example.com".into(),
                        width: 1280,
                        height: 720,
                    },
                ),
                (1280, 720),
            );
            ui.close();
        }
        ui.separator();
        if item(ui, icon::BELL, tr("kind_alerts")).clicked() {
            let name = self.unique_name(tr("kind_alerts"));
            self.add_source(
                Source::new(
                    name,
                    SourceKind::Alerts {
                        style: AlertStyle::default(),
                    },
                ),
                (800, 300),
            );
            ui.close();
        }
        if item(ui, icon::CLOSED_CAPTIONING, tr("kind_captions")).clicked() {
            let name = self.unique_name(tr("kind_captions"));
            let mic = self
                .engine
                .shared
                .read()
                .collection
                .audio
                .iter()
                .find(|a| matches!(a.kind, astro_core::audio::AudioKind::Input { .. }))
                .map(|a| a.id);
            self.add_source(
                Source::new(
                    name,
                    SourceKind::Captions {
                        audio_source: mic,
                        style: TextStyle {
                            size: 44.0,
                            outline: false,
                            ..Default::default()
                        },
                    },
                ),
                (1600, 200),
            );
            ui.close();
        }
    }
}

fn header(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        section_title(ui, title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
    });
}

pub fn show(app: &mut AstroApp, ui: &mut egui::Ui) {
    let (tk, td) = app.transition();
    let (scenes, program, preview, studio, transitioning) = {
        let s = app.engine.shared.read();
        (
            s.collection
                .scenes
                .iter()
                .map(|x| (x.id, x.name.clone(), x.color))
                .collect::<Vec<_>>(),
            s.collection.program,
            s.collection.preview,
            s.studio_mode,
            s.transition.as_ref().map(|t| t.to),
        )
    };

    egui::Frame::new()
        .fill(PANEL)
        .corner_radius(CornerRadius::same(R_LG))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            header(ui, tr("scenes"), |ui| {
                if icon_button(ui, icon::PLUS, tr("add_scene"), false).clicked() {
                    let n = scenes.len() + 1;
                    let id = app
                        .engine
                        .shared
                        .write()
                        .collection
                        .add_scene(format!("{} {n}", tr("scenes").trim_end_matches('s')));
                    app.rename = Some((id, format!("{} {n}", tr("scenes").trim_end_matches('s'))));
                    app.mark_collection_dirty();
                }
            });
            egui::ScrollArea::vertical()
                .id_salt("scenes")
                .max_height(ui.available_height() * 0.42)
                .show(ui, |ui| {
                    for (i, (id, name, color)) in scenes.iter().enumerate() {
                        let is_program = *id == program;
                        let is_preview = studio && *id == preview;
                        if app.rename.as_ref().is_some_and(|(rid, _)| rid == id) {
                            let mut done = false;
                            if let Some((_, text)) = app.rename.as_mut() {
                                let r = ui.add(
                                    egui::TextEdit::singleline(text).desired_width(f32::INFINITY),
                                );
                                r.request_focus();
                                if r.lost_focus() {
                                    done = true;
                                }
                            }
                            if done {
                                if let Some((rid, text)) = app.rename.take() {
                                    if let Some(sc) =
                                        app.engine.shared.write().collection.scene_mut(rid)
                                    {
                                        if !text.trim().is_empty() {
                                            sc.name = text.trim().to_string();
                                        }
                                    }
                                    app.mark_collection_dirty();
                                }
                            }
                            continue;
                        }
                        let (rect, resp) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                        let hover = ui
                            .ctx()
                            .animate_bool_with_time(resp.id, resp.hovered(), 0.12);
                        let sel = ui.ctx().animate_bool_with_time(
                            resp.id.with("s"),
                            is_program || is_preview,
                            0.2,
                        );
                        let fill = lerp(lerp(PANEL, CARD_HOVER, hover), CARD_ACTIVE, sel);
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(R_MD), fill);
                        if sel > 0.0 {
                            let bar = egui::Rect::from_min_size(
                                rect.min + vec2(0.0, 8.0),
                                vec2(3.0, rect.height() - 16.0),
                            );
                            ui.painter().rect_filled(
                                bar,
                                CornerRadius::same(2),
                                rgb(*color).gamma_multiply(sel),
                            );
                        }
                        ui.painter().circle_filled(
                            rect.left_center() + vec2(18.0, 0.0),
                            5.0,
                            rgb(*color),
                        );
                        ui.painter().text(
                            rect.left_center() + vec2(32.0, 0.0),
                            egui::Align2::LEFT_CENTER,
                            name,
                            FontId::new(13.5, if is_program { bold() } else { semibold() }),
                            if is_program || is_preview {
                                TEXT
                            } else {
                                lerp(TEXT_DIM, TEXT, hover)
                            },
                        );
                        let mut x = rect.right() - 10.0;
                        let badge = |ui: &egui::Ui, x: &mut f32, text: &str, c: Color32| {
                            let g = ui.painter().layout_no_wrap(
                                text.to_string(),
                                FontId::new(10.0, bold()),
                                Color32::WHITE,
                            );
                            let w = g.size().x + 12.0;
                            let r = egui::Rect::from_min_size(
                                egui::pos2(*x - w, rect.center().y - 9.0),
                                vec2(w, 18.0),
                            );
                            ui.painter().rect_filled(r, CornerRadius::same(255), c);
                            ui.painter()
                                .galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
                            *x -= w + 6.0;
                        };
                        if is_program {
                            badge(
                                ui,
                                &mut x,
                                if app.engine.is_streaming() {
                                    tr("live")
                                } else {
                                    tr("program")
                                },
                                if app.engine.is_streaming() {
                                    LIVE
                                } else {
                                    ACCENT
                                },
                            );
                        }
                        if is_preview && !is_program {
                            badge(ui, &mut x, tr("preview"), GREEN.gamma_multiply(0.8));
                        }
                        if transitioning == Some(*id) {
                            badge(ui, &mut x, "…", ACCENT2);
                        }
                        if i < 9 {
                            ui.painter().text(
                                egui::pos2(x, rect.center().y),
                                egui::Align2::RIGHT_CENTER,
                                format!("{}", i + 1),
                                FontId::new(11.0, semibold()),
                                TEXT_FAINT.gamma_multiply(hover),
                            );
                        }
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            app.engine.select_scene(*id, tk, td);
                            app.selected = None;
                        }
                        if resp.double_clicked() {
                            app.rename = Some((*id, name.clone()));
                        }
                        resp.context_menu(|ui| {
                            if ui
                                .button(format!("{}  {}", icon::PENCIL_SIMPLE, tr("rename")))
                                .clicked()
                            {
                                app.rename = Some((*id, name.clone()));
                                ui.close();
                            }
                            if ui
                                .button(format!("{}  {}", icon::COPY, tr("duplicate")))
                                .clicked()
                            {
                                app.engine.shared.write().collection.duplicate_scene(*id);
                                app.mark_collection_dirty();
                                ui.close();
                            }
                            if ui
                                .button(format!("{}  {}", icon::ARROW_UP, tr("move_up")))
                                .clicked()
                            {
                                let mut s = app.engine.shared.write();
                                if i > 0 {
                                    s.collection.scenes.swap(i, i - 1);
                                }
                                drop(s);
                                app.mark_collection_dirty();
                                ui.close();
                            }
                            if ui
                                .button(format!("{}  {}", icon::ARROW_DOWN, tr("move_down")))
                                .clicked()
                            {
                                let mut s = app.engine.shared.write();
                                if i + 1 < s.collection.scenes.len() {
                                    s.collection.scenes.swap(i, i + 1);
                                }
                                drop(s);
                                app.mark_collection_dirty();
                                ui.close();
                            }
                            ui.separator();
                            if ui
                                .button(
                                    RichText::new(format!("{}  {}", icon::TRASH, tr("delete")))
                                        .color(LIVE),
                                )
                                .clicked()
                            {
                                let mut s = app.engine.shared.write();
                                s.collection.remove_scene(*id);
                                s.collection.prune_unused_sources();
                                drop(s);
                                app.mark_collection_dirty();
                                ui.close();
                            }
                        });
                        ui.add_space(2.0);
                    }
                });

            // Keyboard: 1-9 switch scenes when no text field has focus.
            if !ui.ctx().egui_wants_keyboard_input() {
                let pressed = ui.input(|i| {
                    (0..9).find(|n| {
                        let key = egui::Key::from_name(&format!("{}", n + 1));
                        key.is_some_and(|k| i.key_pressed(k))
                    })
                });
                if let Some(n) = pressed {
                    if let Some((id, _, _)) = scenes.get(n) {
                        app.engine.select_scene(*id, tk, td);
                    }
                }
                if studio && ui.input(|i| i.key_pressed(egui::Key::Space)) {
                    app.engine.transition_to_preview(tk, td);
                }
                if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
                    if let Some(sel) = app.selected.take() {
                        remove_item(app, sel);
                    }
                }
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            sources_list(app, ui);
        });
}

fn remove_item(app: &mut AstroApp, item: Id) {
    let scene = app.edited_scene();
    let mut s = app.engine.shared.write();
    if let Some(sc) = s.collection.scene_mut(scene) {
        sc.items.retain(|i| i.id != item);
    }
    s.collection.prune_unused_sources();
    drop(s);
    app.mark_collection_dirty();
}

/// (item, source, name, icon, visible, locked, status) of one list row.
type SourceRow = (Id, Id, String, &'static str, bool, bool, Option<String>);

fn sources_list(app: &mut AstroApp, ui: &mut egui::Ui) {
    let scene = app.edited_scene();
    let items: Vec<SourceRow> = {
        let s = app.engine.shared.read();
        s.collection
            .scene(scene)
            .map(|sc| {
                sc.items
                    .iter()
                    .rev()
                    .filter_map(|it| {
                        let src = s.collection.source(it.source)?;
                        Some((
                            it.id,
                            it.source,
                            src.name.clone(),
                            kind_icon(&src.kind),
                            it.landscape.visible || it.portrait.visible,
                            it.locked,
                            app.engine.sources.status(src.id),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    header(ui, tr("sources"), |ui| {
        let r = icon_button(ui, icon::PLUS, tr("add_source"), false);
        egui::Popup::menu(&r).show(|ui| app.add_source_menu(ui));
    });
    if items.is_empty() {
        ui.add_space(12.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(icon::SPARKLE).size(26.0).color(ACCENT));
            ui.label(RichText::new(tr("no_sources")).color(TEXT_DIM));
            ui.add_space(6.0);
            let r = primary_button(
                ui,
                tr("add_source"),
                icon::PLUS,
                vec2(150.0, 32.0),
                (ACCENT, ACCENT2),
            );
            egui::Popup::menu(&r).show(|ui| app.add_source_menu(ui));
        });
        return;
    }
    let count = items.len();
    egui::ScrollArea::vertical()
        .id_salt("sources")
        .show(ui, |ui| {
            for (pos, (item, _src, name, ic, visible, locked, status)) in
                items.into_iter().enumerate()
            {
                let selected = app.selected == Some(item);
                let (rect, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                let hover = ui
                    .ctx()
                    .animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                let sel = ui
                    .ctx()
                    .animate_bool_with_time(resp.id.with("s"), selected, 0.15);
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(R_SM),
                    lerp(
                        lerp(PANEL, CARD_HOVER, hover),
                        ACCENT.gamma_multiply(0.16),
                        sel,
                    ),
                );
                ui.painter().text(
                    rect.left_center() + vec2(14.0, 0.0),
                    egui::Align2::CENTER_CENTER,
                    ic,
                    FontId::proportional(15.0),
                    if selected { ACCENT } else { TEXT_DIM },
                );
                let name_color = if visible { TEXT } else { TEXT_FAINT };
                let label: String = name.chars().take(22).collect();
                ui.painter().text(
                    rect.left_center() + vec2(30.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    label,
                    FontId::new(13.0, FontFamilyExt::body()),
                    name_color,
                );
                if status.is_some() {
                    ui.painter().text(
                        rect.right_center() - vec2(64.0, 0.0),
                        egui::Align2::CENTER_CENTER,
                        icon::WARNING,
                        FontId::proportional(13.0),
                        YELLOW,
                    );
                }
                // Inline toggles.
                let eye_rect = egui::Rect::from_center_size(
                    rect.right_center() - vec2(16.0, 0.0),
                    vec2(24.0, 24.0),
                );
                let lock_rect = egui::Rect::from_center_size(
                    rect.right_center() - vec2(40.0, 0.0),
                    vec2(24.0, 24.0),
                );
                let eye = ui.interact(eye_rect, resp.id.with("eye"), Sense::click());
                let lock = ui.interact(lock_rect, resp.id.with("lock"), Sense::click());
                ui.painter().text(
                    eye_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    if visible { icon::EYE } else { icon::EYE_SLASH },
                    FontId::proportional(15.0),
                    if eye.hovered() {
                        TEXT
                    } else if visible {
                        TEXT_DIM
                    } else {
                        TEXT_FAINT
                    },
                );
                if locked || hover > 0.0 {
                    ui.painter().text(
                        lock_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        if locked { icon::LOCK } else { icon::LOCK_OPEN },
                        FontId::proportional(14.0),
                        if locked {
                            ACCENT
                        } else {
                            TEXT_FAINT.gamma_multiply(hover)
                        },
                    );
                }
                if eye.clicked() {
                    let mut s = app.engine.shared.write();
                    if let Some(it) = s
                        .collection
                        .scene_mut(scene)
                        .and_then(|sc| sc.items.iter_mut().find(|i| i.id == item))
                    {
                        it.landscape.visible = !visible;
                        it.portrait.visible = !visible;
                    }
                    drop(s);
                    app.mark_collection_dirty();
                } else if lock.clicked() {
                    let mut s = app.engine.shared.write();
                    if let Some(it) = s
                        .collection
                        .scene_mut(scene)
                        .and_then(|sc| sc.items.iter_mut().find(|i| i.id == item))
                    {
                        it.locked = !locked;
                    }
                    drop(s);
                    app.mark_collection_dirty();
                } else if resp.clicked() {
                    app.selected = Some(item);
                    app.show_props = true;
                }
                let resp = match &status {
                    Some(s) => resp.on_hover_text(s),
                    None => resp,
                };
                resp.context_menu(|ui| {
                    // `pos` counts from the top of the list = top of the stack.
                    let move_item = |app: &mut AstroApp, up: bool| {
                        let mut s = app.engine.shared.write();
                        if let Some(sc) = s.collection.scene_mut(scene) {
                            if let Some(i) = sc.items.iter().position(|x| x.id == item) {
                                let j = if up { i + 1 } else { i.wrapping_sub(1) };
                                if j < sc.items.len() {
                                    sc.items.swap(i, j);
                                }
                            }
                        }
                        drop(s);
                        app.mark_collection_dirty();
                    };
                    if pos > 0
                        && ui
                            .button(format!("{}  {}", icon::ARROW_UP, tr("move_up")))
                            .clicked()
                    {
                        move_item(app, true);
                        ui.close();
                    }
                    if pos + 1 < count
                        && ui
                            .button(format!("{}  {}", icon::ARROW_DOWN, tr("move_down")))
                            .clicked()
                    {
                        move_item(app, false);
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .button(
                            RichText::new(format!("{}  {}", icon::TRASH, tr("delete"))).color(LIVE),
                        )
                        .clicked()
                    {
                        remove_item(app, item);
                        if app.selected == Some(item) {
                            app.selected = None;
                        }
                        ui.close();
                    }
                });
                ui.add_space(1.0);
            }
        });
}

/// Small helper so body text uses the proportional family.
struct FontFamilyExt;
impl FontFamilyExt {
    fn body() -> egui::FontFamily {
        egui::FontFamily::Proportional
    }
}
