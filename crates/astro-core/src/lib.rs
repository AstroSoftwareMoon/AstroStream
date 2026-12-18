//! # astro-core
//!
//! Platform-independent core of AstroStream: the scene model, layout math,
//! the audio engine (filters, meters, clock-locked resampling, track mixer),
//! ffmpeg pipelines for capture / recording / streaming, streaming
//! destinations, native alerts, the control & plugin protocol, settings and
//! translations. No UI and no OS-specific code lives here, so all of it is
//! unit-tested on every platform.

pub mod alerts;
pub mod audio;
pub mod captions;
pub mod capture;
pub mod chat;
pub mod control;
pub mod encode;
pub mod i18n;
pub mod layout;
pub mod model;
pub mod plugin;
pub mod services;
pub mod settings;

/// AstroStream version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
