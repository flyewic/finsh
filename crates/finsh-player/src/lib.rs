//! Media player abstraction, device profile builders, mock player, and zero-FFI external `mpv` IPC launcher.

#[cfg(not(target_arch = "wasm32"))]
mod external_mpv;
#[cfg(target_os = "linux")]
mod mpv_gl;

#[cfg(not(target_arch = "wasm32"))]
pub use external_mpv::{ExternalMpv, ExternalMpvStatus, is_external_mpv_available};
#[cfg(target_os = "linux")]
pub use mpv_gl::{MpvGlEvent, MpvGlPlayer, init_mpv_locale, is_embedded_mpv_available};

/// On non-Linux platforms, embedded `libmpv` OpenGL rendering is not yet wired.
#[cfg(not(target_os = "linux"))]
#[must_use]
pub fn is_embedded_mpv_available() -> bool {
    false
}

/// On `wasm32`, out-of-process `mpv` is never available.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn is_external_mpv_available() -> bool {
    false
}

use finsh_core::{ItemId, PlaybackState, PlaybackStatus};
use thiserror::Error;

/// Errors returned by media player backends.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PlayerError {
    /// No media item is currently loaded.
    #[error("no media loaded")]
    NotLoaded,
    /// Underlying playback engine error.
    #[error("player error: {0}")]
    Backend(String),
}

/// Resolved playback source ready to hand to a native or web player backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackSource {
    /// Jellyfin item ID being played.
    pub item_id: ItemId,
    /// Stream URL (direct play or HLS playlist).
    pub stream_url: String,
    /// Initial resume position in milliseconds.
    pub start_position_ms: u64,
    /// Expected total duration in milliseconds.
    pub duration_ms: u64,
}

/// Platform-agnostic media player contract.
pub trait MediaPlayer {
    /// Loads a [`PlaybackSource`] and begins playback.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError`] if the backend cannot open the source.
    fn load(&mut self, source: PlaybackSource) -> Result<(), PlayerError>;

    /// Pauses active playback.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::NotLoaded`] when idle.
    fn pause(&mut self) -> Result<(), PlayerError>;

    /// Resumes paused playback.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::NotLoaded`] when idle.
    fn resume(&mut self) -> Result<(), PlayerError>;

    /// Seeks to an absolute timestamp in milliseconds.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerError::NotLoaded`] when idle.
    fn seek_ms(&mut self, position_ms: u64) -> Result<(), PlayerError>;

    /// Stops playback and returns to [`PlaybackStatus::Idle`].
    fn stop(&mut self);

    /// Returns the current [`PlaybackState`] snapshot.
    fn state(&self) -> PlaybackState;
}

/// Deterministic in-memory [`MediaPlayer`] for headless engine tests.
#[derive(Debug, Default, Clone)]
pub struct MockPlayer {
    state: PlaybackState,
}

impl MockPlayer {
    /// Creates an idle [`MockPlayer`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl MediaPlayer for MockPlayer {
    fn load(&mut self, source: PlaybackSource) -> Result<(), PlayerError> {
        self.state = PlaybackState {
            item_id: Some(source.item_id),
            status: PlaybackStatus::Playing,
            position_ms: source.start_position_ms,
            duration_ms: source.duration_ms,
            audio_track_index: None,
            subtitle_track_index: None,
        };
        Ok(())
    }

    fn pause(&mut self) -> Result<(), PlayerError> {
        if self.state.item_id.is_none() {
            return Err(PlayerError::NotLoaded);
        }
        self.state.status = PlaybackStatus::Paused;
        Ok(())
    }

    fn resume(&mut self) -> Result<(), PlayerError> {
        if self.state.item_id.is_none() {
            return Err(PlayerError::NotLoaded);
        }
        self.state.status = PlaybackStatus::Playing;
        Ok(())
    }

    fn seek_ms(&mut self, position_ms: u64) -> Result<(), PlayerError> {
        if self.state.item_id.is_none() {
            return Err(PlayerError::NotLoaded);
        }
        self.state.position_ms = position_ms.min(self.state.duration_ms);
        Ok(())
    }

    fn stop(&mut self) {
        self.state = PlaybackState::default();
    }

    fn state(&self) -> PlaybackState {
        self.state.clone()
    }
}
