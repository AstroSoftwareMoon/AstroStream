//! The AstroStream window.

mod chat;
mod mixer;
mod preview;
mod props;
mod scenes;
mod settings;
pub mod theme;

use crate::engine::Engine;
use crate::services::Services;
use astro_core::control::{
    resolve, ActionInfo, AudioInfo, Command, Event, Reply, SceneInfo, StateSnapshot,
};
use astro_core::i18n::{self, tr};
use astro_core::model::{Canvas, Id, SourceKind, TransitionKind};
use astro_core::settings::{AppSettings, Profile, Store};
use eframe::egui::{self, vec2, Color32, CornerRadius, FontId, RichText};
use egui_phosphor::regular as icon;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use theme::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Landscape,
    Portrait,
    Both,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    General,
    Video,
    Output,
    Stream,
    Destinations,
    Hotkeys,
    Alerts,
    Plugins,
    Ai,
    Profiles,
    About,
}

/// Interactive drag in the preview.
#[derive(Clone, Copy)]
pub struct Drag {
    pub item: Id,
    pub canvas: Canvas,
    pub handle: Option<astro_core::layout::Handle>,
    pub start_rect: astro_core::model::Rect,
    pub start_pointer: (f32, f32),
}

pub struct CpuMonitor {
    sys: sysinfo::System,
    pid: sysinfo::Pid,
    last: Instant,
    pub percent: f32,
}

impl CpuMonitor {
    fn new() -> Self {
        Self {
            sys: sysinfo::System::new(),
            pid: sysinfo::get_current_pid().unwrap_or(sysinfo::Pid::from(0)),
            last: Instant::now() - Duration::from_secs(5),
            percent: 0.0,
        }
    }
    fn tick(&mut self) {
        if self.last.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last = Instant::now();
        self.sys
            .refresh_processes(sysinfo::ProcessesToUpdate::Some(&[self.pid]), true);
        if let Some(p) = self.sys.process(self.pid) {
            let cores = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1) as f32;
            self.percent = p.cpu_usage() / cores;
        }
    }
}

/// (program texture, preview texture, size) of one canvas.
pub type CanvasTextures = (egui::TextureId, egui::TextureId, (u32, u32));

pub struct Textures {
    pub ids: [Option<CanvasTextures>; 2],
    pub generation: u64,
}

pub struct AstroApp {
    pub store: Store,
    pub settings: AppSettings,
    pub profile: Profile,
    pub engine: Engine,
    pub services: Services,
    pub textures: Textures,
    pub selected: Option<Id>,
    pub view: ViewMode,
    pub drag: Option<Drag>,
    pub guides: (Vec<f32>, Vec<f32>),
    pub show_settings: bool,
    pub page: Page,
    pub rename: Option<(Id, String)>,
    pub filters_for: Option<Id>,
    pub show_props: bool,
    pub startup: Duration,
    started_at: Instant,
    first_frame: bool,
    pub cpu: CpuMonitor,
    dirty_collection: Option<Instant>,
    dirty_profile: Option<Instant>,
    last_snapshot: String,
    last_caption: String,
    fps_counter: (u64, Instant, f32),
    pub recordings_dir: PathBuf,
    pub caches: Caches,
    pub export_keys: bool,
    pub new_name: String,
    pub show_chat: bool,
    pub chat_input: String,
    pub chat_seen: u64,
    pub ctx: egui::Context,
}

/// Device lists, refreshed on demand (enumeration can be slowish).
#[derive(Default)]
pub struct Caches {
    pub displays: Vec<crate::platform::DisplayInfo>,
    pub windows: Vec<crate::platform::WindowInfo>,
    pub cameras: Vec<crate::platform::CameraInfo>,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub refreshed: Option<Instant>,
}

impl Caches {
    pub fn refresh(&mut self, force: bool) {
        if !force
            && self
                .refreshed
                .is_some_and(|t| t.elapsed() < Duration::from_secs(5))
        {
            return;
        }
        self.displays = crate::platform::displays();
        self.windows = crate::platform::windows();
        self.cameras = crate::platform::cameras();
        self.inputs = crate::platform::audio_inputs();
        self.outputs = crate::platform::audio_outputs();
        self.refreshed = Some(Instant::now());
    }
}

pub fn default_recordings_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|u| u.video_dir().map(|p| p.to_path_buf()))
        .or_else(|| directories::UserDirs::new().map(|u| u.home_dir().join("Videos")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("AstroStream")
}

impl AstroApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        store: Store,
        settings: AppSettings,
        profile: Profile,
        collection: astro_core::model::SceneCollection,
        started_at: Instant,
    ) -> Self {
        theme::install(&cc.egui_ctx);
        let engine = Engine::new(collection, &profile, settings.studio_mode);
        if let Some(rs) = cc.wgpu_render_state.as_ref() {
            crate::engine::render::spawn(
                rs.device.clone(),
                rs.queue.clone(),
                engine.shared.clone(),
                engine.slots.clone(),
                engine.outputs.clone(),
                engine.link.clone(),
                cc.egui_ctx.clone(),
            );
        }
        let recordings_dir = if profile.record.folder.trim().is_empty() {
            default_recordings_dir()
        } else {
            PathBuf::from(&profile.record.folder)
        };
        let services = Services::start(&profile, &store, cc.egui_ctx.clone());
        let mut app = Self {
            store,
            settings,
            profile,
            engine,
            services,
            textures: Textures {
                ids: [None, None],
                generation: 0,
            },
            selected: None,
            view: ViewMode::Landscape,
            drag: None,
            guides: (Vec::new(), Vec::new()),
            show_settings: false,
            page: Page::General,
            rename: None,
            filters_for: None,
            show_props: true,
            startup: Duration::ZERO,
            started_at,
            first_frame: true,
            cpu: CpuMonitor::new(),
            dirty_collection: None,
            dirty_profile: None,
            last_snapshot: String::new(),
            last_caption: String::new(),
            fps_counter: (0, Instant::now(), 0.0),
            recordings_dir,
            caches: Caches::default(),
            export_keys: false,
            new_name: String::new(),
            show_chat: true,
            chat_input: String::new(),
            chat_seen: 0,
            ctx: cc.egui_ctx.clone(),
        };
        app.engine.tick(&app.profile, true);
        if !app.settings.first_run_done {
            app.engine.notify(
                format!("{} — {}", tr("welcome_title"), tr("welcome_body")),
                false,
            );
            app.settings.first_run_done = true;
            let _ = app.store.save_settings(&app.settings);
        }
        app
    }

    pub fn mark_collection_dirty(&mut self) {
        self.dirty_collection.get_or_insert_with(Instant::now);
    }
    pub fn mark_profile_dirty(&mut self) {
        self.dirty_profile.get_or_insert_with(Instant::now);
    }

    fn autosave(&mut self, force: bool) {
        let due = |d: Option<Instant>| {
            d.is_some_and(|t| force || t.elapsed() > Duration::from_millis(800))
        };
        if due(self.dirty_collection) {
            let c = self.engine.shared.read().collection.clone();
            if let Err(e) = self.store.save_collection(&c) {
                log::warn!("save collection: {e}");
            }
            self.dirty_collection = None;
        }
        if due(self.dirty_profile) {
            if let Err(e) = self.store.save_profile(&self.profile) {
                log::warn!("save profile: {e}");
            }
            self.engine.shared.write().video = self.profile.video.clone();
            self.services.reconfigure(&self.profile);
            self.dirty_profile = None;
        }
    }

    pub fn canvas_size(&self, c: Canvas) -> (u32, u32) {
        match c {
            Canvas::Landscape => self.profile.video.landscape,
            Canvas::Portrait => self.profile.video.portrait,
        }
    }

    pub fn canvases(&self) -> [(u32, u32); 2] {
        [self.profile.video.landscape, self.profile.video.portrait]
    }

    pub fn transition(&self) -> (TransitionKind, u32) {
        let t = self.engine.shared.read().collection.transition;
        (t.kind, t.duration_ms)
    }

    pub fn toggle_record(&mut self) {
        if self.engine.is_recording() {
            self.engine.stop_recording();
            self.services.emit(Event::RecordingStopped {
                path: self.recordings_dir.display().to_string(),
            });
        } else {
            match self
                .engine
                .start_recording(&self.profile, self.recordings_dir.clone())
            {
                Ok(()) => self.services.emit(Event::RecordingStarted {
                    path: self.recordings_dir.display().to_string(),
                }),
                Err(e) => self.engine.notify(e, true),
            }
        }
    }

    pub fn toggle_replay(&mut self) {
        if self.engine.is_replay_active() {
            self.engine.stop_replay();
        } else {
            match self.engine.start_replay(&self.profile) {
                Ok(()) => self.engine.notify(tr("replay_started"), false),
                Err(e) => self.engine.notify(e, true),
            }
        }
    }

    pub fn toggle_stream(&mut self) {
        if self.engine.is_streaming() {
            self.engine.stop_stream();
            self.engine.notify(tr("stream_ended"), false);
            self.services.emit(Event::StreamStopped);
        } else {
            match self.engine.start_stream(&self.profile) {
                Ok(()) => {
                    self.engine.notify(tr("stream_started"), false);
                    self.services.emit(Event::StreamStarted);
                }
                Err(e) => {
                    self.engine.notify(e, true);
                    if self.profile.destinations.is_empty() {
                        self.show_settings = true;
                        self.page = Page::Destinations;
                    }
                }
            }
        }
    }

    pub fn set_studio_mode(&mut self, on: bool) {
        {
            let mut s = self.engine.shared.write();
            s.studio_mode = on;
            if on {
                s.collection.preview = s.collection.program;
            }
        }
        self.settings.studio_mode = on;
        let _ = self.store.save_settings(&self.settings);
    }

    pub fn snapshot(&self) -> StateSnapshot {
        let s = self.engine.shared.read();
        let name_of = |id: Id| {
            s.collection
                .scene(id)
                .map(|x| x.name.clone())
                .unwrap_or_default()
        };
        StateSnapshot {
            api: astro_core::control::API_VERSION,
            version: astro_core::VERSION.into(),
            scenes: s
                .collection
                .scenes
                .iter()
                .map(|x| SceneInfo {
                    id: x.id,
                    name: x.name.clone(),
                    color: x.color,
                })
                .collect(),
            program: name_of(s.collection.program),
            preview: name_of(s.collection.preview),
            studio_mode: s.studio_mode,
            streaming: self.engine.is_streaming(),
            recording: self.engine.is_recording(),
            stream_seconds: self
                .engine
                .streams
                .first()
                .map(|x| x.started.elapsed().as_secs())
                .unwrap_or(0),
            record_seconds: self
                .engine
                .recordings
                .first()
                .map(|x| x.started.elapsed().as_secs())
                .unwrap_or(0),
            audio: s
                .collection
                .audio
                .iter()
                .map(|a| AudioInfo {
                    id: a.id,
                    name: a.name.clone(),
                    muted: a.muted,
                    volume_db: a.volume_db,
                    level_db: self.engine.audio.stats(a.id).reading[0].peak_db,
                })
                .collect(),
            actions: self
                .services
                .actions()
                .into_iter()
                .map(|(plugin, id, label)| ActionInfo { id, label, plugin })
                .collect(),
            chat: self.services.chat.last(40),
            destinations: {
                let st = self.engine.relay_statuses();
                self.profile
                    .destinations
                    .iter()
                    .map(|d| {
                        let s = st.iter().find(|s| s.id == d.id);
                        use crate::engine::output::RelayState::*;
                        astro_core::control::DestinationInfo {
                            id: d.id,
                            name: d.name.clone(),
                            platform: d.platform.label().into(),
                            enabled: d.enabled,
                            state: match s.map(|s| &s.state) {
                                None => "off",
                                Some(Connecting) => "connecting",
                                Some(Live) => "live",
                                Some(Reconnecting { .. }) => "reconnecting",
                                Some(Stopped) => "stopped",
                            }
                            .into(),
                            bitrate_kbps: s.map(|s| s.bitrate_kbps).unwrap_or(0.0),
                        }
                    })
                    .collect()
            },
        }
    }

    /// Executes a command from hotkeys, the web panel, the API or plugins.
    pub fn execute(&mut self, cmd: Command) -> Reply {
        let (tk, td) = self.transition();
        let find_scene = |app: &Self, r: &str| {
            let s = app.engine.shared.read();
            resolve(
                r,
                s.collection.scenes.iter().map(|x| (x.id, x.name.as_str())),
            )
        };
        match cmd {
            Command::SwitchScene { scene } => match find_scene(self, &scene) {
                Some(id) => self.engine.select_scene(id, tk, td),
                None => return Reply::err(format!("unknown scene {scene}")),
            },
            Command::PreviewScene { scene } => match find_scene(self, &scene) {
                Some(id) => self.engine.shared.write().collection.preview = id,
                None => return Reply::err(format!("unknown scene {scene}")),
            },
            Command::Transition => {
                if self.engine.shared.read().studio_mode {
                    self.engine.transition_to_preview(tk, td);
                }
            }
            Command::StartStream if !self.engine.is_streaming() => self.toggle_stream(),
            Command::StopStream if self.engine.is_streaming() => self.toggle_stream(),
            Command::ToggleStream => self.toggle_stream(),
            Command::StartRecording if !self.engine.is_recording() => self.toggle_record(),
            Command::StopRecording if self.engine.is_recording() => self.toggle_record(),
            Command::ToggleRecording => self.toggle_record(),
            Command::ToggleReplayBuffer => self.toggle_replay(),
            Command::SaveReplay => {
                if let Err(e) = self.engine.save_replay(self.recordings_dir.clone()) {
                    self.engine.notify(e.clone(), true);
                    return Reply::err(e);
                }
            }
            Command::StartStream
            | Command::StopStream
            | Command::StartRecording
            | Command::StopRecording => {}
            Command::ToggleStudioMode => {
                let on = !self.engine.shared.read().studio_mode;
                self.set_studio_mode(on);
            }
            Command::SetMute { source, muted } => {
                let mut s = self.engine.shared.write();
                let id = resolve(
                    &source,
                    s.collection.audio.iter().map(|a| (a.id, a.name.as_str())),
                );
                let Some(a) = id.and_then(|id| s.collection.audio.iter_mut().find(|a| a.id == id))
                else {
                    return Reply::err(format!("unknown audio source {source}"));
                };
                a.muted = muted.unwrap_or(!a.muted);
                drop(s);
                self.mark_collection_dirty();
            }
            Command::SetVolume { source, volume_db } => {
                let mut s = self.engine.shared.write();
                let id = resolve(
                    &source,
                    s.collection.audio.iter().map(|a| (a.id, a.name.as_str())),
                );
                let Some(a) = id.and_then(|id| s.collection.audio.iter_mut().find(|a| a.id == id))
                else {
                    return Reply::err(format!("unknown audio source {source}"));
                };
                a.volume_db = volume_db.clamp(-60.0, 12.0);
                drop(s);
                self.mark_collection_dirty();
            }
            Command::SetSourceVisible {
                source,
                scene,
                visible,
            } => {
                let mut s = self.engine.shared.write();
                let c = &mut s.collection;
                let scene_id = match scene {
                    Some(r) => resolve(&r, c.scenes.iter().map(|x| (x.id, x.name.as_str()))),
                    None => Some(c.program),
                };
                let src = resolve(&source, c.sources.iter().map(|x| (x.id, x.name.as_str())));
                let (Some(scene_id), Some(src)) = (scene_id, src) else {
                    return Reply::err("unknown scene or source");
                };
                if let Some(sc) = c.scene_mut(scene_id) {
                    for it in sc.items.iter_mut().filter(|i| i.source == src) {
                        let v = visible.unwrap_or(!it.landscape.visible);
                        it.landscape.visible = v;
                        it.portrait.visible = v;
                    }
                }
                drop(s);
                self.mark_collection_dirty();
            }
            Command::SetText { source, text } => {
                let mut s = self.engine.shared.write();
                let id = resolve(
                    &source,
                    s.collection.sources.iter().map(|x| (x.id, x.name.as_str())),
                );
                match id.and_then(|id| s.collection.source_mut(id)) {
                    Some(src) => match &mut src.kind {
                        SourceKind::Text { text: t, .. } => *t = text,
                        _ => return Reply::err("not a text source"),
                    },
                    None => return Reply::err(format!("unknown source {source}")),
                }
            }
            Command::SetImage { source, path } => {
                let mut s = self.engine.shared.write();
                let id = resolve(
                    &source,
                    s.collection.sources.iter().map(|x| (x.id, x.name.as_str())),
                );
                match id.and_then(|id| s.collection.source_mut(id)) {
                    Some(src) => match &mut src.kind {
                        SourceKind::Image { path: p } => *p = path,
                        _ => return Reply::err("not an image source"),
                    },
                    None => return Reply::err(format!("unknown source {source}")),
                }
            }
            Command::ShowAlert {
                kind,
                user,
                amount,
                message,
            } => {
                let e = astro_core::alerts::AlertEvent::new(kind, user, amount, message);
                // Filters (disabled kinds, minimum bits/raid size) and templates.
                if let Some(e) = self.profile.alerts.prepare(e) {
                    self.services.chat.push(astro_core::chat::ChatLine {
                        kind: astro_core::chat::ChatKind::Alert,
                        platform: "astrostream".into(),
                        channel: String::new(),
                        user: e.user.clone(),
                        color: None,
                        badges: Vec::new(),
                        text: e.headline(i18n::lang()),
                        at_ms: astro_core::chat::now_ms(),
                    });
                    self.engine.push_alert(e.clone());
                    self.services.emit(Event::Alert { alert: e });
                }
            }
            Command::SetDestination { destination, live } => {
                let id = resolve(
                    &destination,
                    self.profile
                        .destinations
                        .iter()
                        .map(|d| (d.id, d.name.as_str())),
                );
                let Some(id) = id else {
                    return Reply::err(format!("unknown destination {destination}"));
                };
                let currently = if self.engine.is_streaming() {
                    self.engine.relay_statuses().iter().any(|s| s.id == id)
                } else {
                    self.profile
                        .destinations
                        .iter()
                        .any(|d| d.id == id && d.enabled)
                };
                let on = live.unwrap_or(!currently);
                if let Some(d) = self.profile.destinations.iter_mut().find(|d| d.id == id) {
                    d.enabled = on;
                }
                self.mark_profile_dirty();
                let profile = self.profile.clone();
                if let Err(e) = self.engine.set_destination_live(&profile, id, on) {
                    return Reply::err(e);
                }
            }
            Command::AskAssistant { prompt } => {
                if let Err(e) = self.ask_ai(&prompt) {
                    return Reply::err(e);
                }
            }
            Command::RunAction { action } => {
                if !self.services.run_action(&action) {
                    return Reply::err(format!("unknown action {action}"));
                }
            }
            Command::GetState => {
                return Reply {
                    ok: true,
                    error: None,
                    state: Some(self.snapshot()),
                }
            }
        }
        self.engine.tick(&self.profile, true);
        Reply::ok()
    }

    fn sync_textures(&mut self, frame: &eframe::Frame) {
        let gen = self
            .engine
            .link
            .views_gen
            .load(std::sync::atomic::Ordering::SeqCst);
        if gen == self.textures.generation {
            return;
        }
        let Some(rs) = frame.wgpu_render_state() else {
            return;
        };
        let views = self.engine.link.views.lock().clone();
        let mut renderer = rs.renderer.write();
        for (i, v) in views.iter().enumerate() {
            match (v, self.textures.ids[i]) {
                (Some(v), Some((p, pv, _))) => {
                    renderer.update_egui_texture_from_wgpu_texture(
                        &rs.device,
                        &v.program,
                        eframe::wgpu::FilterMode::Linear,
                        p,
                    );
                    renderer.update_egui_texture_from_wgpu_texture(
                        &rs.device,
                        &v.preview,
                        eframe::wgpu::FilterMode::Linear,
                        pv,
                    );
                    self.textures.ids[i] = Some((p, pv, v.size));
                }
                (Some(v), None) => {
                    let p = renderer.register_native_texture(
                        &rs.device,
                        &v.program,
                        eframe::wgpu::FilterMode::Linear,
                    );
                    let pv = renderer.register_native_texture(
                        &rs.device,
                        &v.preview,
                        eframe::wgpu::FilterMode::Linear,
                    );
                    self.textures.ids[i] = Some((p, pv, v.size));
                }
                (None, Some((p, pv, _))) => {
                    renderer.free_texture(&p);
                    renderer.free_texture(&pv);
                    self.textures.ids[i] = None;
                }
                (None, None) => {}
            }
        }
        self.textures.generation = gen;
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let studio = self.engine.shared.read().studio_mode;
        ui.horizontal_centered(|ui| {
            ui.add_space(4.0);
            let (r, _) = ui.allocate_exact_size(vec2(30.0, 30.0), egui::Sense::hover());
            logo(ui.painter(), r.center(), 28.0);
            ui.label(RichText::new("AstroStream").font(FontId::new(18.0, bold())));
            ui.add_space(10.0);
            {
                let s = self.engine.shared.read();
                let name = s.collection.name.clone();
                let program = s
                    .collection
                    .scene(s.collection.program)
                    .map(|x| (x.name.clone(), x.color));
                drop(s);
                ui.label(
                    RichText::new(format!("{}  {}", icon::SQUARES_FOUR, name)).color(TEXT_DIM),
                );
                if let Some((n, c)) = program {
                    ui.label(RichText::new("·").color(TEXT_FAINT));
                    ui.label(RichText::new(format!("{} {}", icon::CIRCLE, n)).color(rgb(c)));
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                if icon_button_sized(ui, icon::GEAR_SIX, tr("settings"), self.show_settings, 34.0)
                    .clicked()
                {
                    self.show_settings = !self.show_settings;
                }
                let unread = self.services.chat.total().saturating_sub(self.chat_seen);
                let r = icon_button_sized(ui, icon::CHATS_CIRCLE, tr("chat"), self.show_chat, 34.0);
                if unread > 0 && !self.show_chat {
                    let c = r.rect.right_top() + vec2(-6.0, 6.0);
                    ui.painter().circle_filled(c, 7.0, ACCENT);
                    ui.painter().text(
                        c,
                        egui::Align2::CENTER_CENTER,
                        if unread > 9 {
                            "9+".to_string()
                        } else {
                            unread.to_string()
                        },
                        FontId::new(9.0, bold()),
                        Color32::WHITE,
                    );
                }
                if r.clicked() {
                    self.show_chat = !self.show_chat;
                }
                ui.add_space(4.0);

                // Go live
                let live = self.engine.is_streaming();
                let label = if live {
                    let secs = self
                        .engine
                        .stream_started()
                        .map(|t| t.elapsed().as_secs())
                        .unwrap_or(0);
                    format!("{}  {}", tr("live"), clock(secs))
                } else {
                    tr("go_live").to_string()
                };
                let colors = if live {
                    (LIVE, Color32::from_rgb(200, 20, 60))
                } else {
                    (ACCENT, ACCENT2)
                };
                if primary_button(ui, &label, icon::BROADCAST, vec2(150.0, 36.0), colors)
                    .on_hover_text(if live {
                        tr("end_stream")
                    } else {
                        tr("go_live")
                    })
                    .clicked()
                {
                    self.toggle_stream();
                }
                // Multistream: every destination, its status and a live switch.
                let dests = &self.profile.destinations;
                let live_n = self.engine.relay_statuses().len();
                let enabled_n = dests.iter().filter(|d| d.enabled).count();
                let chip = if live {
                    format!("{live_n}")
                } else {
                    format!("{enabled_n}")
                };
                let r = pill_button(
                    ui,
                    &format!("{} {chip}", icon::GLOBE),
                    false,
                    vec2(60.0, 36.0),
                )
                .on_hover_text(tr("destinations"));
                egui::Popup::menu(&r)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| self.multistream_menu(ui));
                ui.add_space(6.0);

                // Record
                let rec = self.engine.is_recording();
                let rec_label = if rec {
                    format!(
                        "{}  {}",
                        icon::STOP,
                        clock(self.engine.recordings[0].started.elapsed().as_secs())
                    )
                } else {
                    format!("{}  {}", icon::RECORD, tr("record"))
                };
                let (rect, resp) = ui.allocate_exact_size(vec2(120.0, 36.0), egui::Sense::click());
                let hover = ui
                    .ctx()
                    .animate_bool_with_time(resp.id, resp.hovered(), 0.12);
                ui.painter().rect(
                    rect,
                    CornerRadius::same(255),
                    if rec {
                        LIVE.gamma_multiply(0.18)
                    } else {
                        lerp(CARD, CARD_HOVER, hover)
                    },
                    egui::Stroke::new(1.0, if rec { LIVE } else { BORDER }),
                    egui::StrokeKind::Inside,
                );
                if rec {
                    let t = ui.input(|i| i.time) as f32;
                    let pulse = 0.5 + 0.5 * (t * 4.0).sin();
                    ui.painter().circle_filled(
                        rect.left_center() + vec2(16.0, 0.0),
                        4.0 + pulse,
                        LIVE,
                    );
                }
                ui.painter().text(
                    rect.center() + vec2(if rec { 6.0 } else { 0.0 }, 0.0),
                    egui::Align2::CENTER_CENTER,
                    rec_label,
                    FontId::new(13.5, bold()),
                    if rec { Color32::WHITE } else { TEXT },
                );
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.toggle_record();
                }
                ui.add_space(6.0);

                // Replay buffer: click to arm, click again to save the clip.
                let armed = self.engine.is_replay_active();
                let r = pill_button(
                    ui,
                    &format!(
                        "{} {}",
                        icon::CLOCK_COUNTER_CLOCKWISE,
                        if armed { tr("save") } else { "" }
                    ),
                    armed,
                    vec2(if armed { 84.0 } else { 40.0 }, 36.0),
                )
                .on_hover_text(if armed {
                    format!(
                        "{} ({} s) — {}",
                        tr("save_replay"),
                        self.profile.record.replay_seconds,
                        tr("right_click_stop")
                    )
                } else {
                    tr("replay_buffer").to_string()
                });
                if r.clicked() {
                    if armed {
                        let _ = self.execute(Command::SaveReplay);
                    } else {
                        self.toggle_replay();
                    }
                }
                if r.secondary_clicked() && armed {
                    self.toggle_replay();
                }
                ui.add_space(10.0);

                // Mode chips
                let vertical = self.profile.video.vertical_enabled;
                if pill_button(
                    ui,
                    &format!("{} 9:16", icon::DEVICE_MOBILE),
                    vertical,
                    vec2(76.0, 30.0),
                )
                .on_hover_text(tr("vertical_enabled"))
                .clicked()
                {
                    self.profile.video.vertical_enabled = !vertical;
                    self.engine.shared.write().video.vertical_enabled = !vertical;
                    self.view = if !vertical {
                        ViewMode::Both
                    } else {
                        ViewMode::Landscape
                    };
                    self.mark_profile_dirty();
                }
                if pill_button(
                    ui,
                    &format!("{} {}", icon::SQUARES_FOUR, tr("studio_mode")),
                    studio,
                    vec2(132.0, 30.0),
                )
                .clicked()
                {
                    self.set_studio_mode(!studio);
                }
                ui.add_space(8.0);
                self.stats_pill(ui);
            });
        });
    }

    fn multistream_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(380.0);
        ui.label(RichText::new(tr("destinations")).font(FontId::new(15.0, bold())));
        ui.add_space(4.0);
        let statuses = self.engine.relay_statuses();
        let live = self.engine.is_streaming();
        let mut toggles = Vec::new();
        for d in &self.profile.destinations {
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(vec2(12.0, 20.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(dot.center(), 5.0, rgb(d.platform.color()));
                ui.label(RichText::new(&d.name).font(FontId::new(13.5, semibold())));
                let kbps = d.bitrate_kbps.unwrap_or(match d.canvas {
                    Canvas::Landscape => self.profile.stream.bitrate_kbps,
                    Canvas::Portrait => self.profile.stream.vertical_bitrate_kbps,
                });
                let canvas = if d.canvas == Canvas::Landscape {
                    "16:9"
                } else {
                    "9:16"
                };
                ui.label(
                    RichText::new(format!("{canvas} · {kbps} kbps"))
                        .color(TEXT_FAINT)
                        .size(11.5),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let st = statuses.iter().find(|s| s.id == d.id);
                    let mut on = if live { st.is_some() } else { d.enabled };
                    if toggle(ui, &mut on).changed() {
                        toggles.push((d.id, on));
                    }
                    if let Some(st) = st {
                        use crate::engine::output::RelayState::*;
                        let (t, c) = match &st.state {
                            Live => (
                                format!(
                                    "{:.0} kb/s · {}",
                                    st.bitrate_kbps,
                                    clock(st.since.elapsed().as_secs())
                                ),
                                GREEN,
                            ),
                            Connecting => (tr("connecting").into(), YELLOW),
                            Reconnecting { attempt, .. } => {
                                (format!("{} #{attempt}", tr("reconnecting")), LIVE)
                            }
                            Stopped => (tr("stopped").into(), TEXT_DIM),
                        };
                        let resp = ui.label(
                            RichText::new(format!("{} {t}", icon::CIRCLE))
                                .color(c)
                                .size(11.5),
                        );
                        if let Reconnecting { reason, .. } = &st.state {
                            resp.on_hover_text(reason);
                        }
                    }
                });
            });
        }
        if self.profile.destinations.is_empty() {
            ui.label(RichText::new(tr("err_no_destinations")).color(TEXT_DIM));
        }
        ui.separator();
        if ui
            .button(format!("{} {}", icon::PLUS, tr("add_destination")))
            .clicked()
        {
            self.show_settings = true;
            self.page = Page::Destinations;
            ui.close();
        }
        for (id, on) in toggles {
            if let Some(d) = self.profile.destinations.iter_mut().find(|d| d.id == id) {
                d.enabled = on;
            }
            self.mark_profile_dirty();
            if live {
                if let Err(e) = self.engine.set_destination_live(&self.profile, id, on) {
                    self.engine.notify(e, true);
                }
            }
        }
    }

    fn stats_pill(&mut self, ui: &mut egui::Ui) {
        self.cpu.tick();
        let frames = self
            .engine
            .link
            .frames
            .load(std::sync::atomic::Ordering::Relaxed);
        let (last, t, fps) = &mut self.fps_counter;
        if t.elapsed() >= Duration::from_secs(1) {
            *fps = (frames - *last) as f32 / t.elapsed().as_secs_f32();
            *last = frames;
            *t = Instant::now();
        }
        let fps = *fps;
        let lagged: u64 = self
            .engine
            .recordings
            .iter()
            .map(|r| r.stats.lock().lagged_frames)
            .chain(
                self.engine
                    .streams
                    .iter()
                    .map(|s| s.stats.lock().lagged_frames),
            )
            .sum();
        let mut text = format!(
            "{} {:.0}%   {} {:.0} fps",
            icon::CPU,
            self.cpu.percent,
            icon::MONITOR,
            fps
        );
        if let Some(s) = self.engine.streams.first() {
            let kbps = s.stats.lock().bitrate_kbps;
            text.push_str(&format!("   {} {:.0} kb/s", icon::WIFI_HIGH, kbps));
        }
        if lagged > 0 {
            text.push_str(&format!("   {} {}", lagged, tr("dropped")));
        }
        egui::Frame::new()
            .fill(CARD)
            .corner_radius(CornerRadius::same(255))
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.label(RichText::new(text).color(TEXT_DIM).size(12.0));
            })
            .response
            .on_hover_text(format!(
                "{} {:.1} ms · {} {} ms",
                tr("cpu"),
                self.engine
                    .link
                    .frame_us
                    .load(std::sync::atomic::Ordering::Relaxed) as f32
                    / 1000.0,
                tr("startup_time"),
                self.startup.as_millis()
            ));
    }

    fn toasts(&mut self, ctx: &egui::Context) {
        let mut notices = self.engine.notices.lock();
        notices.retain(|n| n.at.elapsed() < Duration::from_secs(if n.error { 9 } else { 5 }));
        if notices.is_empty() {
            return;
        }
        let list = notices.clone();
        drop(notices);
        egui::Area::new(egui::Id::unique("toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-18.0, -200.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                for n in list.iter().rev().take(4) {
                    let age = n.at.elapsed().as_secs_f32();
                    let life = if n.error { 9.0 } else { 5.0 };
                    let a = (age / 0.25)
                        .min(1.0)
                        .min((life - age) / 0.4)
                        .clamp(0.0, 1.0);
                    egui::Frame::new()
                        .fill(CARD.gamma_multiply(a))
                        .stroke(egui::Stroke::new(
                            1.0,
                            if n.error { LIVE } else { ACCENT }.gamma_multiply(a),
                        ))
                        .corner_radius(CornerRadius::same(R_MD))
                        .inner_margin(egui::Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.set_max_width(380.0);
                            ui.label(
                                RichText::new(format!(
                                    "{}  {}",
                                    if n.error {
                                        icon::WARNING
                                    } else {
                                        icon::SPARKLE
                                    },
                                    n.text
                                ))
                                .color(TEXT.gamma_multiply(a)),
                            );
                        });
                    ui.add_space(6.0);
                }
                ui.ctx().request_repaint_after(Duration::from_millis(60));
            });
    }

    fn handle_program_events(&mut self) {
        let caption = self.engine.captions.lock().clone();
        if caption != self.last_caption {
            if !caption.is_empty() {
                self.services.emit(Event::Caption {
                    text: caption.clone(),
                });
            }
            self.last_caption = caption;
        }
        let changed = {
            let mut s = self.engine.shared.write();
            std::mem::take(&mut s.program_changed)
        };
        let name = {
            let s = self.engine.shared.read();
            s.collection
                .scene(s.collection.program)
                .map(|x| x.name.clone())
                .unwrap_or_default()
        };
        if changed || name != self.last_snapshot {
            if !self.last_snapshot.is_empty() || changed {
                self.services.emit(Event::SceneChanged {
                    scene: name.clone(),
                });
            }
            self.last_snapshot = name;
            self.mark_collection_dirty();
        }
    }
}

impl eframe::App for AstroApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.first_frame {
            self.first_frame = false;
            self.startup = self.started_at.elapsed();
            log::info!("first frame after {} ms", self.startup.as_millis());
            if std::env::var_os("ASTRO_EXIT_AFTER_START").is_some() {
                println!("startup_ms={}", self.startup.as_millis());
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        let visible = !ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        self.engine
            .link
            .ui_visible
            .store(visible, std::sync::atomic::Ordering::Relaxed);
        self.sync_textures(frame);

        // External commands (hotkeys, web panel, API, plugins, Twitch).
        for (cmd, reply) in self.services.poll() {
            let r = self.execute(cmd);
            if let Some(tx) = reply {
                let _ = tx.send(r);
            }
        }
        let snapshot = self.snapshot();
        self.services.publish_state(snapshot);

        self.engine.tick(&self.profile, false);
        self.handle_program_events();

        egui::Panel::top("top")
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(12, 10)),
            )
            .exact_size(58.0)
            .show_separator_line(false)
            .show(ui, |ui| self.top_bar(ui));

        egui::Panel::bottom("mixer")
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin {
                left: 12,
                right: 12,
                top: 4,
                bottom: 12,
            }))
            .resizable(false)
            .exact_size(176.0)
            .show_separator_line(false)
            .show(ui, |ui| mixer::show(self, ui));

        egui::Panel::left("left")
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin {
                left: 12,
                right: 6,
                top: 4,
                bottom: 4,
            }))
            .resizable(false)
            .exact_size(264.0)
            .show_separator_line(false)
            .show(ui, |ui| scenes::show(self, ui));

        let mut show_chat = self.show_chat;
        egui::Panel::right("chat")
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin {
                left: 6,
                right: 12,
                top: 4,
                bottom: 4,
            }))
            .resizable(false)
            .exact_size(310.0)
            .show_separator_line(false)
            .show_collapsible(ui, &mut show_chat, |ui| chat::show(self, ui));
        self.show_chat = show_chat;

        let mut show_props = self.show_props && self.selected.is_some();
        egui::Panel::right("props")
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin {
                left: 6,
                right: 12,
                top: 4,
                bottom: 4,
            }))
            .resizable(false)
            .exact_size(300.0)
            .show_separator_line(false)
            .show_collapsible(ui, &mut show_props, |ui| props::show(self, ui));

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(6, 4)),
            )
            .show(ui, |ui| preview::show(self, ui));

        if self.show_settings {
            settings::show(self, &ctx);
        }
        if self.filters_for.is_some() {
            mixer::filters_window(self, &ctx);
        }
        self.toasts(&ctx);
        self.autosave(false);
        if self.engine.is_recording() || self.engine.is_streaming() {
            ctx.request_repaint_after(Duration::from_millis(250));
        } else {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn on_exit(&mut self) {
        self.autosave(true);
        self.services.shutdown();
        self.engine.shutdown();
        // Give ffmpeg a moment to finalise recordings.
        std::thread::sleep(Duration::from_millis(300));
    }
}
