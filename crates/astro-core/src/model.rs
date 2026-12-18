//! Scene collection model: sources, scenes, scene items and their layouts on
//! the landscape (16:9) and portrait (9:16) canvases.
//!
//! Everything here is plain data with `serde` support so a whole collection
//! can be exported to (and imported from) a single JSON file.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

/// Stable identifier for sources, scenes and scene items.
pub type Id = u64;

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// Returns a new unique id. Ids are seeded from the clock so they stay unique
/// across sessions without a central counter in the file format.
pub fn new_id() -> Id {
    let seed = NEXT_ID.load(Ordering::Relaxed);
    if seed == 0 {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_micros() as u64)
            .unwrap_or(1);
        let _ = NEXT_ID.compare_exchange(0, t << 8, Ordering::SeqCst, Ordering::SeqCst);
    }
    NEXT_ID.fetch_add(1, Ordering::SeqCst)
}

/// The two output canvases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Canvas {
    /// 16:9 canvas (Twitch, YouTube, Kick, recordings).
    Landscape,
    /// 9:16 canvas (TikTok, Reels, Shorts).
    Portrait,
}

impl Canvas {
    pub const ALL: [Canvas; 2] = [Canvas::Landscape, Canvas::Portrait];
    pub fn index(self) -> usize {
        match self {
            Canvas::Landscape => 0,
            Canvas::Portrait => 1,
        }
    }
}

/// Axis-aligned rectangle in canvas pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px <= self.x + self.w && py <= self.y + self.h
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }
}

/// Cropping in source pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Crop {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

/// Where and whether an item is shown on one canvas.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ItemLayout {
    pub rect: Rect,
    pub visible: bool,
}

/// Background removal (virtual background) settings for camera sources.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BackgroundMode {
    /// Keep the person, make the background transparent.
    Remove,
    /// Keep the person, blur the background.
    Blur { strength: u32 },
    /// Keep the person, put an image behind.
    Image { path: String },
}

/// Per-source video filters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct VideoFilters {
    /// Local ML background removal (no green screen needed).
    #[serde(default)]
    pub background: Option<BackgroundMode>,
    /// Opacity 0..=1.
    #[serde(default = "one")]
    pub opacity: f32,
    /// Horizontal mirror (common for webcams).
    #[serde(default)]
    pub mirror: bool,
}

fn one() -> f32 {
    1.0
}

/// Text overlay style.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    pub size: f32,
    pub color: [u8; 4],
    pub background: [u8; 4],
    pub outline: bool,
    pub bold: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            size: 64.0,
            color: [255, 255, 255, 255],
            background: [0, 0, 0, 0],
            outline: true,
            bold: true,
        }
    }
}

/// Alert box appearance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlertStyle {
    pub accent: [u8; 4],
    pub duration_ms: u32,
    /// Optional image shown above the text.
    pub image: Option<String>,
    /// Optional sound file (wav/mp3/ogg); the built-in chime when None.
    pub sound: Option<String>,
    /// Play a sound with each alert (heard on stream and in recordings).
    #[serde(default = "yes")]
    pub sound_enabled: bool,
    /// Alert sound volume in dB.
    #[serde(default)]
    pub volume_db: f32,
}

fn yes() -> bool {
    true
}

impl Default for AlertStyle {
    fn default() -> Self {
        Self {
            accent: [255, 20, 147, 255],
            duration_ms: 5000,
            image: None,
            sound: None,
            sound_enabled: true,
            volume_db: -6.0,
        }
    }
}

/// What a source is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum SourceKind {
    /// A whole monitor.
    Screen {
        display: String,
    },
    /// A single window (by title / id string from the platform enumerator).
    Window {
        window: String,
    },
    /// Webcam or capture card (anything exposed as a video device).
    Camera {
        device: String,
        width: u32,
        height: u32,
        fps: u32,
    },
    Image {
        path: String,
    },
    Text {
        text: String,
        style: TextStyle,
    },
    Color {
        color: [u8; 4],
        width: u32,
        height: u32,
    },
    /// Video / animated file, optionally looped.
    Media {
        path: String,
        looping: bool,
    },
    /// Web page rendered off-screen by a local headless Chromium/Edge.
    Browser {
        url: String,
        width: u32,
        height: u32,
    },
    /// Native alert box (followers, subs, raids…), no browser involved.
    Alerts {
        style: AlertStyle,
    },
    /// Live captions generated locally from an audio source.
    Captions {
        audio_source: Option<Id>,
        style: TextStyle,
    },
}

impl SourceKind {
    /// Short machine name, used for icons and translations.
    pub fn kind_name(&self) -> &'static str {
        match self {
            SourceKind::Screen { .. } => "screen",
            SourceKind::Window { .. } => "window",
            SourceKind::Camera { .. } => "camera",
            SourceKind::Image { .. } => "image",
            SourceKind::Text { .. } => "text",
            SourceKind::Color { .. } => "color",
            SourceKind::Media { .. } => "media",
            SourceKind::Browser { .. } => "browser",
            SourceKind::Alerts { .. } => "alerts",
            SourceKind::Captions { .. } => "captions",
        }
    }

    /// Size the source reports before its first frame arrives.
    pub fn nominal_size(&self) -> Option<(u32, u32)> {
        match self {
            SourceKind::Camera { width, height, .. } => Some((*width, *height)),
            SourceKind::Color { width, height, .. } => Some((*width, *height)),
            SourceKind::Browser { width, height, .. } => Some((*width, *height)),
            SourceKind::Alerts { .. } => Some((800, 300)),
            SourceKind::Captions { .. } => Some((1600, 200)),
            _ => None,
        }
    }
}

/// A video source shared by any number of scenes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub id: Id,
    pub name: String,
    pub kind: SourceKind,
    #[serde(default)]
    pub filters: VideoFilters,
}

impl Source {
    pub fn new(name: impl Into<String>, kind: SourceKind) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            kind,
            filters: VideoFilters {
                opacity: 1.0,
                ..Default::default()
            },
        }
    }
}

/// A source placed in a scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneItem {
    pub id: Id,
    pub source: Id,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub crop: Crop,
    pub landscape: ItemLayout,
    pub portrait: ItemLayout,
}

impl SceneItem {
    pub fn layout(&self, canvas: Canvas) -> &ItemLayout {
        match canvas {
            Canvas::Landscape => &self.landscape,
            Canvas::Portrait => &self.portrait,
        }
    }
    pub fn layout_mut(&mut self, canvas: Canvas) -> &mut ItemLayout {
        match canvas {
            Canvas::Landscape => &mut self.landscape,
            Canvas::Portrait => &mut self.portrait,
        }
    }
}

/// A scene: an ordered stack of items (index 0 is drawn first, i.e. bottom).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub id: Id,
    pub name: String,
    /// Accent colour shown in the scene list.
    #[serde(default = "default_scene_color")]
    pub color: [u8; 3],
    pub items: Vec<SceneItem>,
}

fn default_scene_color() -> [u8; 3] {
    [255, 20, 147]
}

/// Palette used for new scenes, in the AstroTune gradient family.
pub const SCENE_COLORS: [[u8; 3]; 6] = [
    [255, 20, 147],
    [168, 0, 255],
    [0, 200, 220],
    [255, 140, 0],
    [60, 200, 120],
    [90, 110, 255],
];

impl Scene {
    pub fn new(name: impl Into<String>, color_index: usize) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            color: SCENE_COLORS[color_index % SCENE_COLORS.len()],
            items: Vec::new(),
        }
    }
}

/// Transition styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitionKind {
    Cut,
    Fade,
    SlideLeft,
    SlideUp,
    Wipe,
}

impl TransitionKind {
    pub const ALL: [TransitionKind; 5] = [
        TransitionKind::Cut,
        TransitionKind::Fade,
        TransitionKind::SlideLeft,
        TransitionKind::SlideUp,
        TransitionKind::Wipe,
    ];
    /// Numeric code shared with the compositor shader.
    pub fn code(self) -> u32 {
        match self {
            TransitionKind::Cut => 0,
            TransitionKind::Fade => 1,
            TransitionKind::SlideLeft => 2,
            TransitionKind::SlideUp => 3,
            TransitionKind::Wipe => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TransitionSettings {
    pub kind: TransitionKind,
    pub duration_ms: u32,
}

impl Default for TransitionSettings {
    fn default() -> Self {
        Self {
            kind: TransitionKind::Fade,
            duration_ms: 400,
        }
    }
}

/// Everything the user builds: sources, scenes and which scene is live.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneCollection {
    /// File format version, bumped only with a migration.
    pub format: u32,
    pub name: String,
    pub sources: Vec<Source>,
    pub scenes: Vec<Scene>,
    pub program: Id,
    pub preview: Id,
    #[serde(default)]
    pub transition: TransitionSettings,
    /// Mixer channels (microphones, desktop audio) of this collection.
    #[serde(default)]
    pub audio: Vec<crate::audio::AudioSource>,
}

pub const COLLECTION_FORMAT: u32 = 1;

impl SceneCollection {
    pub fn empty(name: impl Into<String>) -> Self {
        let scene = Scene::new("Scene 1", 0);
        let id = scene.id;
        Self {
            format: COLLECTION_FORMAT,
            name: name.into(),
            sources: Vec::new(),
            scenes: vec![scene],
            program: id,
            preview: id,
            transition: TransitionSettings::default(),
            audio: Vec::new(),
        }
    }

    pub fn source(&self, id: Id) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == id)
    }
    pub fn source_mut(&mut self, id: Id) -> Option<&mut Source> {
        self.sources.iter_mut().find(|s| s.id == id)
    }
    pub fn scene(&self, id: Id) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.id == id)
    }
    pub fn scene_mut(&mut self, id: Id) -> Option<&mut Scene> {
        self.scenes.iter_mut().find(|s| s.id == id)
    }

    /// Adds a scene and returns its id.
    pub fn add_scene(&mut self, name: impl Into<String>) -> Id {
        let scene = Scene::new(name, self.scenes.len());
        let id = scene.id;
        self.scenes.push(scene);
        id
    }

    /// Removes a scene. The last scene can't be removed.
    pub fn remove_scene(&mut self, id: Id) -> bool {
        if self.scenes.len() <= 1 {
            return false;
        }
        let Some(pos) = self.scenes.iter().position(|s| s.id == id) else {
            return false;
        };
        self.scenes.remove(pos);
        let fallback = self.scenes[pos.min(self.scenes.len() - 1)].id;
        if self.program == id {
            self.program = fallback;
        }
        if self.preview == id {
            self.preview = fallback;
        }
        true
    }

    /// Duplicates a scene (items reference the same sources).
    pub fn duplicate_scene(&mut self, id: Id) -> Option<Id> {
        let mut copy = self.scene(id)?.clone();
        copy.id = new_id();
        copy.name = format!("{} (2)", copy.name);
        for item in &mut copy.items {
            item.id = new_id();
        }
        let new = copy.id;
        let pos = self.scenes.iter().position(|s| s.id == id).unwrap_or(0);
        self.scenes.insert(pos + 1, copy);
        Some(new)
    }

    /// Adds a source to the pool and places it on top of `scene` filling both
    /// canvases sensibly. Returns the new item id.
    pub fn add_source_to_scene(
        &mut self,
        scene: Id,
        source: Source,
        size: (u32, u32),
        canvases: [(u32, u32); 2],
    ) -> Option<Id> {
        let source_id = source.id;
        if self.source(source_id).is_none() {
            self.sources.push(source);
        }
        self.add_existing_source(scene, source_id, size, canvases)
    }

    /// Places an existing source in a scene.
    pub fn add_existing_source(
        &mut self,
        scene: Id,
        source: Id,
        size: (u32, u32),
        canvases: [(u32, u32); 2],
    ) -> Option<Id> {
        let kind = self.source(source)?.kind.clone();
        let scene = self.scene_mut(scene)?;
        let (sw, sh) = (size.0.max(1) as f32, size.1.max(1) as f32);
        let place = |canvas: (u32, u32)| -> Rect {
            let (cw, ch) = (canvas.0 as f32, canvas.1 as f32);
            match kind {
                // Overlays keep their pixel size, anchored sensibly.
                SourceKind::Text { .. } | SourceKind::Alerts { .. } => {
                    let r = crate::layout::fit_rect(sw, sh, cw * 0.9, ch * 0.9);
                    Rect::new((cw - r.w) / 2.0, ch * 0.08, r.w, r.h)
                }
                SourceKind::Captions { .. } => {
                    let r = crate::layout::fit_rect(sw, sh, cw * 0.9, ch * 0.25);
                    Rect::new((cw - r.w) / 2.0, ch - r.h - ch * 0.05, r.w, r.h)
                }
                SourceKind::Camera { .. } if !scene.items.is_empty() => {
                    // A camera added over existing content goes to a corner.
                    let r = crate::layout::fit_rect(sw, sh, cw * 0.3, ch * 0.3);
                    Rect::new(cw - r.w - cw * 0.02, ch - r.h - ch * 0.03, r.w, r.h)
                }
                _ => crate::layout::fit_rect(sw, sh, cw, ch),
            }
        };
        let item = SceneItem {
            id: new_id(),
            source,
            locked: false,
            crop: Crop::default(),
            landscape: ItemLayout {
                rect: place(canvases[0]),
                visible: true,
            },
            portrait: ItemLayout {
                rect: place(canvases[1]),
                visible: true,
            },
        };
        let id = item.id;
        scene.items.push(item);
        Some(id)
    }

    /// Removes a source everywhere.
    pub fn remove_source(&mut self, id: Id) {
        self.sources.retain(|s| s.id != id);
        for scene in &mut self.scenes {
            scene.items.retain(|i| i.source != id);
        }
    }

    /// Removes sources not referenced by any scene.
    pub fn prune_unused_sources(&mut self) {
        let used: std::collections::HashSet<Id> = self
            .scenes
            .iter()
            .flat_map(|s| s.items.iter().map(|i| i.source))
            .collect();
        self.sources.retain(|s| used.contains(&s.id));
    }

    /// Ids of sources visible on either canvas in the given scenes.
    pub fn active_sources(&self, scenes: &[Id]) -> Vec<Id> {
        let mut out = Vec::new();
        for sid in scenes {
            if let Some(scene) = self.scene(*sid) {
                for item in &scene.items {
                    if (item.landscape.visible || item.portrait.visible)
                        && !out.contains(&item.source)
                    {
                        out.push(item.source);
                    }
                }
            }
        }
        out
    }

    /// Repairs references after import (dangling ids, missing scenes).
    pub fn validate(&mut self) {
        if self.scenes.is_empty() {
            self.scenes.push(Scene::new("Scene 1", 0));
        }
        let ids: Vec<Id> = self.sources.iter().map(|s| s.id).collect();
        for scene in &mut self.scenes {
            scene.items.retain(|i| ids.contains(&i.source));
        }
        if self.scene(self.program).is_none() {
            self.program = self.scenes[0].id;
        }
        if self.scene(self.preview).is_none() {
            self.preview = self.program;
        }
        // Make sure freshly generated ids never collide with imported ones.
        let max = self
            .sources
            .iter()
            .map(|s| s.id)
            .chain(self.scenes.iter().map(|s| s.id))
            .chain(
                self.scenes
                    .iter()
                    .flat_map(|s| s.items.iter().map(|i| i.id)),
            )
            .chain(self.audio.iter().map(|a| a.id))
            .max()
            .unwrap_or(0);
        let _ = new_id();
        NEXT_ID.fetch_max(max + 1, Ordering::SeqCst);
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("collection serializes")
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let mut c: SceneCollection =
            serde_json::from_str(text).map_err(|e| format!("invalid scene collection: {e}"))?;
        if c.format > COLLECTION_FORMAT {
            return Err(format!(
                "scene collection format {} is newer than this version supports ({})",
                c.format, COLLECTION_FORMAT
            ));
        }
        c.validate();
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANVASES: [(u32, u32); 2] = [(1920, 1080), (1080, 1920)];

    #[test]
    fn ids_are_unique() {
        let a = new_id();
        let b = new_id();
        assert_ne!(a, b);
    }

    #[test]
    fn add_and_remove_scenes() {
        let mut c = SceneCollection::empty("Test");
        let first = c.scenes[0].id;
        let s2 = c.add_scene("Two");
        c.program = s2;
        assert!(c.remove_scene(s2));
        assert_eq!(c.program, first);
        assert!(!c.remove_scene(first), "last scene must stay");
    }

    #[test]
    fn screen_fills_both_canvases() {
        let mut c = SceneCollection::empty("Test");
        let scene = c.scenes[0].id;
        let src = Source::new(
            "Screen",
            SourceKind::Screen {
                display: "0".into(),
            },
        );
        c.add_source_to_scene(scene, src, (1920, 1080), CANVASES)
            .unwrap();
        let item = &c.scenes[0].items[0];
        assert_eq!(item.landscape.rect, Rect::new(0.0, 0.0, 1920.0, 1080.0));
        // Portrait: 16:9 fitted into 9:16 → full width, centred vertically.
        assert_eq!(item.portrait.rect.w, 1080.0);
        assert!((item.portrait.rect.y - (1920.0 - 607.5) / 2.0).abs() < 0.01);
    }

    #[test]
    fn camera_over_content_goes_to_corner() {
        let mut c = SceneCollection::empty("Test");
        let scene = c.scenes[0].id;
        c.add_source_to_scene(
            scene,
            Source::new(
                "Screen",
                SourceKind::Screen {
                    display: "0".into(),
                },
            ),
            (1920, 1080),
            CANVASES,
        );
        c.add_source_to_scene(
            scene,
            Source::new(
                "Cam",
                SourceKind::Camera {
                    device: "x".into(),
                    width: 1280,
                    height: 720,
                    fps: 30,
                },
            ),
            (1280, 720),
            CANVASES,
        );
        let cam = &c.scenes[0].items[1].landscape.rect;
        assert!(cam.w < 1920.0 * 0.31);
        assert!(cam.right() <= 1920.0 && cam.bottom() <= 1080.0);
        assert!(cam.x > 1000.0 && cam.y > 500.0);
    }

    #[test]
    fn json_roundtrip_and_validation() {
        let mut c = SceneCollection::empty("Roundtrip");
        let scene = c.scenes[0].id;
        c.add_source_to_scene(
            scene,
            Source::new(
                "Hello",
                SourceKind::Text {
                    text: "Hola".into(),
                    style: TextStyle::default(),
                },
            ),
            (400, 80),
            CANVASES,
        );
        let json = c.to_json();
        let back = SceneCollection::from_json(&json).unwrap();
        assert_eq!(back, c);

        // Dangling item references are dropped on import.
        let mut broken = c.clone();
        broken.sources.clear();
        broken.program = 12345;
        let fixed = SceneCollection::from_json(&broken.to_json()).unwrap();
        assert!(fixed.scenes[0].items.is_empty());
        assert_eq!(fixed.program, fixed.scenes[0].id);
    }

    #[test]
    fn newer_format_is_rejected() {
        let mut c = SceneCollection::empty("Future");
        c.format = COLLECTION_FORMAT + 1;
        assert!(SceneCollection::from_json(&c.to_json()).is_err());
    }

    #[test]
    fn duplicate_scene_gets_new_item_ids() {
        let mut c = SceneCollection::empty("Dup");
        let scene = c.scenes[0].id;
        c.add_source_to_scene(
            scene,
            Source::new(
                "C",
                SourceKind::Color {
                    color: [1, 2, 3, 255],
                    width: 10,
                    height: 10,
                },
            ),
            (10, 10),
            CANVASES,
        );
        let copy = c.duplicate_scene(scene).unwrap();
        let a = &c.scene(scene).unwrap().items[0];
        let b = &c.scene(copy).unwrap().items[0];
        assert_ne!(a.id, b.id);
        assert_eq!(a.source, b.source);
    }

    #[test]
    fn active_sources_skips_hidden() {
        let mut c = SceneCollection::empty("A");
        let scene = c.scenes[0].id;
        let item = c
            .add_source_to_scene(
                scene,
                Source::new(
                    "S",
                    SourceKind::Screen {
                        display: "0".into(),
                    },
                ),
                (100, 100),
                CANVASES,
            )
            .unwrap();
        assert_eq!(c.active_sources(&[scene]).len(), 1);
        let it = c.scenes[0].items.iter_mut().find(|i| i.id == item).unwrap();
        it.landscape.visible = false;
        it.portrait.visible = false;
        assert!(c.active_sources(&[scene]).is_empty());
    }
}
