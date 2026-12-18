//! Chat panel: every connected chat in one feed, alerts inline, and the AI
//! co-host with one-click actions.

use super::theme::*;
use super::{AstroApp, Page};
use crate::services::ai::{self, QuickAction, StreamContext};
use astro_core::chat::{color_for, ChatKind, ChatLine};
use astro_core::i18n::{self, tr};
use eframe::egui::{self, vec2, Color32, CornerRadius, FontId, RichText};
use egui_phosphor::regular as icon;

impl AstroApp {
    /// Sends a question to the assistant with the current stream context.
    pub fn ask_ai(&mut self, prompt: &str) -> Result<(), String> {
        let s = self.profile.ai.clone();
        if !s.enabled {
            return Err(tr("ai_disabled").into());
        }
        if s.provider.needs_key()
            && s.api_key.trim().is_empty()
            && s.provider != astro_core::settings::AiProvider::Anthropic
        {
            return Err(tr("ai_need_key").into());
        }
        let ctx = StreamContext {
            scene: {
                let sh = self.engine.shared.read();
                sh.collection
                    .scene(sh.collection.program)
                    .map(|x| x.name.clone())
                    .unwrap_or_default()
            },
            live_seconds: self.engine.stream_started().map(|t| t.elapsed().as_secs()),
            transcript: self.services.chat.transcript(s.context_lines.clamp(5, 200)),
        };
        let system = ai::system_prompt(&s, &ctx, i18n::lang());
        let mut me = ChatLine::system(prompt.to_string());
        me.platform = "you".into();
        me.user = tr("you").into();
        me.kind = ChatKind::Message;
        self.services.chat.push(me);
        self.services.ai_busy += 1;
        ai::spawn_ask(
            s,
            system,
            prompt.to_string(),
            self.services.chat_sender(),
            self.ctx.clone(),
        );
        Ok(())
    }
}

fn badge_icon(b: &str) -> Option<(&'static str, Color32)> {
    Some(match b {
        "broadcaster" => (icon::BROADCAST, LIVE),
        "mod" => (icon::SHIELD_CHECK, GREEN),
        "vip" => (icon::DIAMOND, ACCENT),
        "sub" => (icon::STAR, YELLOW),
        _ => return None,
    })
}

fn platform_color(p: &str) -> Color32 {
    match p {
        "twitch" => Color32::from_rgb(145, 70, 255),
        "kick" => Color32::from_rgb(83, 252, 24),
        "youtube" => Color32::from_rgb(255, 0, 51),
        "tiktok" => Color32::from_rgb(37, 244, 238),
        _ => TEXT_FAINT,
    }
}

fn line_ui(ui: &mut egui::Ui, l: &ChatLine) {
    match l.kind {
        ChatKind::Message => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if l.platform != "you" {
                    let (r, _) = ui.allocate_exact_size(vec2(6.0, 14.0), egui::Sense::hover());
                    ui.painter()
                        .circle_filled(r.center(), 3.0, platform_color(&l.platform));
                }
                for b in &l.badges {
                    if let Some((ic, c)) = badge_icon(b) {
                        ui.label(RichText::new(ic).color(c).size(12.0));
                    }
                }
                let c = l.color.unwrap_or_else(|| color_for(&l.user));
                let name_color = if l.platform == "you" { TEXT } else { rgb(c) };
                ui.label(
                    RichText::new(format!("{}:", l.user))
                        .font(FontId::new(13.0, semibold()))
                        .color(name_color),
                );
                ui.label(RichText::new(&l.text).size(13.0).color(TEXT));
            });
        }
        ChatKind::Alert => {
            egui::Frame::new()
                .fill(ACCENT.gamma_multiply(0.14))
                .stroke(egui::Stroke::new(1.0, ACCENT.gamma_multiply(0.5)))
                .corner_radius(CornerRadius::same(R_SM))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(format!("{}  {}", icon::BELL, l.text))
                            .font(FontId::new(13.0, semibold())),
                    );
                });
        }
        ChatKind::Assistant => {
            egui::Frame::new()
                .fill(ACCENT2.gamma_multiply(0.14))
                .stroke(egui::Stroke::new(1.0, ACCENT2.gamma_multiply(0.45)))
                .corner_radius(CornerRadius::same(R_MD))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(format!("{}  {}", icon::SPARKLE, l.user))
                            .font(FontId::new(12.0, bold()))
                            .color(ACCENT2),
                    );
                    ui.label(RichText::new(&l.text).size(13.0));
                    if ui
                        .small_button(format!("{} {}", icon::COPY, tr("copy")))
                        .clicked()
                    {
                        ui.ctx().copy_text(l.text.clone());
                    }
                });
        }
        ChatKind::System => {
            ui.label(
                RichText::new(&l.text)
                    .size(11.5)
                    .color(TEXT_FAINT)
                    .italics(),
            );
        }
    }
}

pub fn show(app: &mut AstroApp, ui: &mut egui::Ui) {
    app.chat_seen = app.services.chat.total();
    egui::Frame::new()
        .fill(PANEL)
        .corner_radius(CornerRadius::same(R_LG))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(ui.available_height());
            ui.horizontal(|ui| {
                section_title(ui, tr("chat"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, icon::X, tr("close_btn"), false).clicked() {
                        app.show_chat = false;
                    }
                    if icon_button(ui, icon::GEAR_SIX, tr("settings"), false).clicked() {
                        app.show_settings = true;
                        app.page = Page::Alerts;
                    }
                });
            });
            let status = app.services.twitch_status();
            if !status.is_empty() {
                ui.label(
                    RichText::new(format!("{} {status}", icon::CIRCLE))
                        .size(11.0)
                        .color(TEXT_FAINT),
                );
            }

            // Assistant area at the bottom; the feed takes the rest.
            let ai_h = if app.profile.ai.enabled { 128.0 } else { 44.0 };
            let feed_h = (ui.available_height() - ai_h).max(80.0);
            egui::ScrollArea::vertical()
                .id_salt("chat-feed")
                .max_height(feed_h)
                .min_scrolled_height(feed_h)
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if app.services.chat.is_empty() {
                        ui.add_space(16.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(icon::CHATS_CIRCLE).size(28.0).color(ACCENT));
                            ui.label(RichText::new(tr("chat_empty")).color(TEXT_DIM));
                        });
                    }
                    for l in app.services.chat.iter() {
                        line_ui(ui, l);
                        ui.add_space(2.0);
                    }
                    if app.services.ai_busy > 0 {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new(tr("ai_thinking")).color(ACCENT2).size(12.0));
                        });
                    }
                });
            ui.separator();
            if !app.profile.ai.enabled {
                if pill_button(
                    ui,
                    &format!("{} {}", icon::SPARKLE, tr("ai_setup")),
                    false,
                    vec2(ui.available_width(), 30.0),
                )
                .clicked()
                {
                    app.show_settings = true;
                    app.page = Page::Ai;
                }
                return;
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for a in QuickAction::ALL {
                    if pill_button(ui, tr(a.label_key()), false, vec2(128.0, 26.0)).clicked() {
                        if let Err(e) = app.ask_ai(a.prompt(i18n::lang())) {
                            app.engine.notify(e, true);
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut app.chat_input)
                        .hint_text(format!("{} {}", icon::SPARKLE, tr("ai_ask")))
                        .desired_width(ui.available_width() - 40.0),
                );
                let send = icon_button(ui, icon::PAPER_PLANE_RIGHT, tr("ai_ask"), false).clicked()
                    || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                if send && !app.chat_input.trim().is_empty() {
                    let q = std::mem::take(&mut app.chat_input);
                    if let Err(e) = app.ask_ai(q.trim()) {
                        app.engine.notify(e, true);
                    }
                    r.request_focus();
                }
            });
        });
}
