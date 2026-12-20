//! Pure synchronous domain types, protocol contracts, and config schema for Finsh.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors returned by pure domain validation helpers.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// A server URL was empty or missing an `http://` / `https://` scheme.
    #[error("invalid server url: {0}")]
    InvalidServerUrl(String),
}

/// Unique identifier for a configured Jellyfin server.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ServerId(pub String);

/// Unique identifier for a Jellyfin user account.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UserId(pub String);

/// Unique identifier for a Jellyfin media item.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ItemId(pub String);

/// Connection profile for a Jellyfin server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerProfile {
    /// Stable local identifier.
    pub id: ServerId,
    /// Display name reported by the server or set by the user.
    pub name: String,
    /// Normalized base URL without a trailing slash.
    pub base_url: String,
}

impl ServerProfile {
    /// Creates a normalized [`ServerProfile`] after validating the base URL scheme.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::InvalidServerUrl`] if `base_url` does not start with
    /// `http://` or `https://` or has an empty host.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        base_url: impl AsRef<str>,
    ) -> Result<Self, CoreError> {
        let trimmed = base_url.as_ref().trim().trim_end_matches('/');
        let has_valid_scheme = trimmed.starts_with("https://") || trimmed.starts_with("http://");
        let after_scheme = trimmed
            .strip_prefix("https://")
            .or_else(|| trimmed.strip_prefix("http://"))
            .unwrap_or("");
        if !has_valid_scheme || after_scheme.is_empty() {
            return Err(CoreError::InvalidServerUrl(base_url.as_ref().to_owned()));
        }
        Ok(Self {
            id: ServerId(id.into()),
            name: name.into(),
            base_url: trimmed.to_owned(),
        })
    }
}

/// Active authenticated session summary safe to expose to UI layers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummary {
    /// Connected server.
    pub server: ServerProfile,
    /// Authenticated Jellyfin user ID.
    pub user_id: UserId,
    /// Display username.
    pub username: String,
}

/// Top-level Jellyfin library collection type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryKind {
    /// Feature films.
    Movies,
    /// Television series.
    Shows,
    /// Audio albums and artists.
    Music,
    /// Live TV and recordings.
    LiveTv,
    /// Books, home videos, or mixed libraries.
    Other,
}

/// A top-level Jellyfin library view shown in navigation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryView {
    /// Jellyfin collection item ID.
    pub id: ItemId,
    /// Library display title.
    pub name: String,
    /// Classified library kind.
    pub kind: LibraryKind,
}

/// Media item category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    /// Standalone movie.
    Movie,
    /// TV series container.
    Series,
    /// Season container.
    Season,
    /// Individual TV episode.
    Episode,
    /// Music album.
    Album,
    /// Audio track.
    Audio,
    /// Any other Jellyfin item type.
    Other,
}

/// Lightweight media card model shared between engine, cache, and UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaItem {
    /// Jellyfin item ID.
    pub id: ItemId,
    /// Display title.
    pub title: String,
    /// Optional subtitle (e.g. series name or year).
    pub subtitle: Option<String>,
    /// Media category.
    pub kind: MediaKind,
    /// Release year if known.
    pub year: Option<u16>,
    /// Total duration in milliseconds if known.
    pub runtime_ms: Option<u64>,
    /// Current resume position in milliseconds.
    pub resume_ms: u64,
    /// Primary poster/thumb image tag for cache-busted URLs.
    pub primary_image_tag: Option<String>,
    /// Backdrop image tag for hero banners.
    pub backdrop_image_tag: Option<String>,
}

/// Audio or subtitle stream metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackInfo {
    /// Stream index reported by Jellyfin.
    pub index: u32,
    /// Human-readable display title (e.g. "English (ASS)").
    pub title: String,
    /// ISO language code if available.
    pub language: Option<String>,
    /// Codec identifier (e.g. `aac`, `opus`, `ass`, `pgssub`).
    pub codec: String,
    /// Whether this track is marked default by the container.
    pub is_default: bool,
}

/// High-level playback transport state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackStatus {
    /// Nothing loaded.
    Idle,
    /// Resolving stream or buffering initial segments.
    Buffering,
    /// Actively playing.
    Playing,
    /// Paused by the user.
    Paused,
    /// Finished playing cleanly.
    Ended,
}

/// Snapshot of the current playback session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackState {
    /// Item currently loaded, if any.
    pub item_id: Option<ItemId>,
    /// Transport status.
    pub status: PlaybackStatus,
    /// Playback position in milliseconds.
    pub position_ms: u64,
    /// Total duration in milliseconds.
    pub duration_ms: u64,
    /// Selected audio stream index, if any.
    pub audio_track_index: Option<u32>,
    /// Selected subtitle stream index, if any.
    pub subtitle_track_index: Option<u32>,
}

impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            item_id: None,
            status: PlaybackStatus::Idle,
            position_ms: 0,
            duration_ms: 0,
            audio_track_index: None,
            subtitle_track_index: None,
        }
    }
}

/// Client capability profile sent to Jellyfin during `PlaybackInfo` negotiation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceProfile {
    /// Human-readable profile name (e.g. `Finsh Linux`, `Finsh Web`).
    pub name: String,
    /// Containers supported for direct play.
    pub direct_play_containers: Vec<String>,
    /// Video codecs supported for direct play.
    pub video_codecs: Vec<String>,
    /// Audio codecs supported for direct play.
    pub audio_codecs: Vec<String>,
    /// Subtitle formats rendered client-side without server burn-in.
    pub subtitle_formats: Vec<String>,
    /// Maximum streaming bitrate in bits per second (`None` = unlimited).
    pub max_bitrate_bps: Option<u64>,
}

impl DeviceProfile {
    /// Baseline conservative HLS/MP4 profile for M2 `<Video>` playback.
    pub fn baseline(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            direct_play_containers: vec!["mp4".to_owned(), "m4v".to_owned()],
            video_codecs: vec!["h264".to_owned(), "hevc".to_owned()],
            audio_codecs: vec!["aac".to_owned(), "mp3".to_owned(), "flac".to_owned()],
            subtitle_formats: vec!["vtt".to_owned(), "srt".to_owned()],
            max_bitrate_bps: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_profile_normalizes_trailing_slash() {
        let profile = ServerProfile::new("srv-1", "Home", "https://media.example.com/ ")
            .expect("valid https url");
        assert_eq!(profile.base_url, "https://media.example.com");
    }

    #[test]
    fn server_profile_rejects_missing_scheme() {
        let err = ServerProfile::new("srv-1", "Home", "media.example.com:8096")
            .expect_err("scheme required");
        assert!(matches!(err, CoreError::InvalidServerUrl(_)));
    }
}
