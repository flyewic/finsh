//! Pure synchronous domain types, protocol contracts, and config schema for Finsh.

use std::borrow::Cow;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Number of 100-nanosecond Jellyfin ticks per millisecond.
pub const TICKS_PER_MS: u64 = 10_000;

/// Converts Jellyfin 100-nanosecond ticks into milliseconds.
pub const fn ticks_to_ms(ticks: u64) -> u64 {
    ticks / TICKS_PER_MS
}

/// Converts milliseconds into Jellyfin 100-nanosecond ticks (saturating on overflow).
pub const fn ms_to_ticks(ms: u64) -> u64 {
    ms.saturating_mul(TICKS_PER_MS)
}

/// Errors returned by pure domain validation helpers.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// A server URL was empty or missing an `http://` / `https://` scheme.
    #[error("invalid server url: {0}")]
    InvalidServerUrl(String),
}

/// Unique identifier for a configured Jellyfin server.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct ServerId(pub String);

/// Unique identifier for a Jellyfin user account.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct UserId(pub String);

/// Unique identifier for a Jellyfin media item.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct ItemId(pub String);

/// Connection profile for a Jellyfin server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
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
        let raw = base_url.as_ref();
        if raw.chars().any(char::is_control) {
            return Err(CoreError::InvalidServerUrl(raw.to_owned()));
        }
        let trimmed = raw.trim().trim_end_matches('/');
        let Some(after_scheme) = trimmed
            .strip_prefix("https://")
            .or_else(|| trimmed.strip_prefix("http://"))
        else {
            return Err(CoreError::InvalidServerUrl(raw.to_owned()));
        };
        if after_scheme.is_empty()
            || trimmed
                .chars()
                .any(|ch| ch.is_whitespace() || matches!(ch, '?' | '#'))
        {
            return Err(CoreError::InvalidServerUrl(raw.to_owned()));
        }
        let authority = after_scheme.split('/').next().unwrap_or("");
        let host = if let Some(rest) = authority.strip_prefix('[') {
            let Some((ipv6, _)) = rest.split_once(']') else {
                return Err(CoreError::InvalidServerUrl(raw.to_owned()));
            };
            ipv6
        } else {
            authority.split(':').next().unwrap_or("")
        };
        if host.is_empty() {
            return Err(CoreError::InvalidServerUrl(raw.to_owned()));
        }
        Ok(Self {
            id: ServerId(id.into()),
            name: name.into(),
            base_url: trimmed.to_owned(),
        })
    }
}

/// Public server metadata returned by `GET /System/Info/Public`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerInfo {
    /// Server-reported unique ID.
    pub id: ServerId,
    /// Human-readable server name.
    pub name: String,
    /// Jellyfin server version string (e.g. `10.10.3`).
    pub version: String,
    /// Whether the server has Quick Connect enabled.
    pub quick_connect_enabled: bool,
}

/// Active Quick Connect authorization challenge.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct QuickConnectState {
    /// Opaque polling secret returned by `POST /QuickConnect/Initiate`.
    pub secret: String,
    /// Short human-readable code displayed to the user (e.g. `482913`).
    pub code: String,
    /// Whether the user has approved this challenge on another device.
    pub authenticated: bool,
}

impl std::fmt::Debug for QuickConnectState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QuickConnectState")
            .field("secret", &"[REDACTED]")
            .field("code", &self.code)
            .field("authenticated", &self.authenticated)
            .finish()
    }
}

/// Client identity metadata formatted into Jellyfin's `Authorization` header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientIdentity {
    /// Application name (e.g. `Finsh`).
    pub client: String,
    /// Device display name (e.g. `Linux Desktop`, `Web`).
    pub device: String,
    /// Stable per-installation device identifier.
    pub device_id: String,
    /// Application version string.
    pub version: String,
}

impl ClientIdentity {
    /// Formats a Jellyfin `Authorization: MediaBrowser ...` header value.
    pub fn authorization_header(&self, token: Option<&str>) -> String {
        let client = escape_header_value(&self.client);
        let device = escape_header_value(&self.device);
        let device_id = escape_header_value(&self.device_id);
        let version = escape_header_value(&self.version);
        match token {
            Some(tok) if !tok.is_empty() => {
                let escaped_token = escape_header_value(tok);
                format!(
                    "MediaBrowser Client=\"{client}\", Device=\"{device}\", DeviceId=\"{device_id}\", Version=\"{version}\", Token=\"{escaped_token}\""
                )
            }
            Some(_) | None => {
                format!(
                    "MediaBrowser Client=\"{client}\", Device=\"{device}\", DeviceId=\"{device_id}\", Version=\"{version}\""
                )
            }
        }
    }
}

fn escape_header_value(raw: &str) -> Cow<'_, str> {
    if !raw
        .chars()
        .any(|ch| ch == '\\' || ch == '"' || ch.is_control())
    {
        return Cow::Borrowed(raw);
    }
    let mut out = String::with_capacity(raw.len() + 4);
    for ch in raw.chars() {
        if ch.is_control() {
            continue;
        }
        if ch == '\\' || ch == '"' {
            out.push('\\');
        }
        out.push(ch);
    }
    Cow::Owned(out)
}

/// Active authenticated session summary safe to expose to UI layers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct SessionSummary {
    /// Connected server.
    pub server: ServerProfile,
    /// Authenticated Jellyfin user ID.
    pub user_id: UserId,
    /// Display username.
    pub username: String,
}

impl SessionSummary {
    /// Returns the composite vault key (`server_id:user_id`) isolating tokens per account.
    pub fn vault_key(&self) -> String {
        account_vault_key(&self.server.id, &self.user_id)
    }
}

/// Saved multi-server / multi-profile account entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AccountProfile {
    /// Target Jellyfin server.
    pub server: ServerProfile,
    /// Jellyfin user ID on that server.
    pub user_id: UserId,
    /// Display username.
    pub username: String,
    /// Optional user avatar image tag.
    pub avatar_tag: Option<String>,
}

impl AccountProfile {
    /// Returns the composite vault key (`server_id:user_id`).
    pub fn vault_key(&self) -> String {
        account_vault_key(&self.server.id, &self.user_id)
    }

    /// Converts this profile into a [`SessionSummary`].
    pub fn to_session_summary(&self) -> SessionSummary {
        SessionSummary {
            server: self.server.clone(),
            user_id: self.user_id.clone(),
            username: self.username.clone(),
        }
    }
}

/// Publicly visible user account returned by `GET /Users/Public` for profile-picker login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct PublicUser {
    /// Jellyfin user ID.
    pub id: UserId,
    /// Display username.
    pub name: String,
    /// Optional avatar image tag.
    pub primary_image_tag: Option<String>,
    /// Whether the account requires a password.
    pub has_password: bool,
}

/// Percent-encodes `%` and `:` so vault key segments cannot collide across namespaces.
pub fn encode_vault_key_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for ch in segment.chars() {
        match ch {
            '%' => out.push_str("%25"),
            ':' => out.push_str("%3A"),
            _ => out.push(ch),
        }
    }
    out
}

/// Formats the per-account vault key (`jf:<server_id>:<user_id>`) isolating tokens across
/// servers, users, and integration namespaces.
pub fn account_vault_key(server_id: &ServerId, user_id: &UserId) -> String {
    format!(
        "jf:{}:{}",
        encode_vault_key_segment(&server_id.0),
        encode_vault_key_segment(&user_id.0),
    )
}

/// Clamps and rounds a finite floating-point percentage score into `0..=100`.
///
/// Returns `None` for non-finite inputs (`NaN`, `±inf`).
pub fn clamp_score_0_100(score: f32) -> Option<u8> {
    if !score.is_finite() {
        return None;
    }
    #[expect(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "value is finite and clamped to 0.0..=100.0 before rounding"
    )]
    Some(score.clamp(0.0, 100.0).round() as u8)
}

/// Top-level Jellyfin library collection type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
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
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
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
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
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
    /// Movie or series collection (`BoxSet`).
    BoxSet,
    /// User playlist (`Playlist`).
    Playlist,
    /// Any other Jellyfin item type.
    Other,
}

/// Lightweight media card model shared between engine, cache, and UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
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
    #[cfg_attr(feature = "ts-export", ts(type = "number | null"))]
    pub runtime_ms: Option<u64>,
    /// Current resume position in milliseconds.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub resume_ms: u64,
    /// Whether the user has marked this item played.
    pub played: bool,
    /// Whether the user has favorited this item.
    pub is_favorite: bool,
    /// Number of unwatched episodes/items (for Series/Seasons).
    pub unplayed_count: Option<u32>,
    /// Season index number for Seasons and Episodes.
    pub season_number: Option<u32>,
    /// Episode index number for Episodes.
    pub episode_number: Option<u32>,
    /// Parent series ID for Seasons and Episodes.
    pub series_id: Option<ItemId>,
    /// Short synopsis / overview text (populated on episodes and details).
    pub overview: Option<String>,
    /// Primary poster/thumb image tag for cache-busted URLs.
    pub primary_image_tag: Option<String>,
    /// Backdrop image tag for hero banners.
    pub backdrop_image_tag: Option<String>,
}

/// Cast or crew credit attached to a media item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct PersonInfo {
    /// Jellyfin person ID (used for avatar image URLs).
    pub id: ItemId,
    /// Person display name.
    pub name: String,
    /// Character role (for actors) or job title.
    pub role: Option<String>,
    /// Credit kind (e.g. `Actor`, `Director`, `Writer`).
    pub kind: String,
    /// Primary portrait image tag, if available.
    pub primary_image_tag: Option<String>,
}

/// Trickplay sprite-sheet metadata for timeline scrubbing previews (Jellyfin 10.9+).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct TrickplayInfo {
    /// Media source ID this trickplay set belongs to.
    pub media_source_id: String,
    /// Single thumbnail width in pixels.
    pub width: u32,
    /// Single thumbnail height in pixels.
    pub height: u32,
    /// Number of thumbnail columns per sprite tile.
    pub tile_width: u32,
    /// Number of thumbnail rows per sprite tile.
    pub tile_height: u32,
    /// Total number of thumbnails across all tiles.
    pub thumbnail_count: u32,
    /// Milliseconds between consecutive thumbnails.
    pub interval_ms: u32,
}

/// Full item details shown on the Item Detail screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct ItemDetail {
    /// Core card fields.
    pub item: MediaItem,
    /// Plot synopsis / overview text.
    pub overview: Option<String>,
    /// Tagline if present.
    pub tagline: Option<String>,
    /// Content rating (e.g. `PG-13`, `TV-MA`).
    pub official_rating: Option<String>,
    /// Community rating out of 10 (e.g. `8.4`).
    pub community_rating: Option<f32>,
    /// Critic rating out of 100 (e.g. `92`).
    pub critic_rating: Option<u8>,
    /// Genre labels.
    pub genres: Vec<String>,
    /// Production studios.
    pub studios: Vec<String>,
    /// Cast and crew credits.
    pub people: Vec<PersonInfo>,
    /// Available audio tracks.
    pub audio_tracks: Vec<TrackInfo>,
    /// Available subtitle tracks.
    pub subtitle_tracks: Vec<TrackInfo>,
    /// Chapter markers, if available.
    pub chapters: Vec<ChapterInfo>,
    /// External metadata provider IDs (`Imdb`, `Tmdb`, `Tvdb`, `AniList`, etc.).
    #[cfg_attr(feature = "ts-export", ts(type = "Record<string, string>"))]
    pub provider_ids: BTreeMap<String, String>,
    /// Trickplay sprite-sheet metadata for timeline preview scrubbing, if available.
    pub trickplay: Option<TrickplayInfo>,
}

/// Sort field for library queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum LibrarySort {
    /// Alphabetical by sort name.
    Name,
    /// Most recently added to Jellyfin.
    DateCreated,
    /// Release date / premiere year.
    PremiereDate,
    /// Community rating.
    CommunityRating,
}

/// Sort direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    /// Ascending order.
    Ascending,
    /// Descending order.
    Descending,
}

/// Paginated library browse or search request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct LibraryQuery {
    /// Optional parent library/folder ID.
    #[serde(default)]
    pub parent_id: Option<ItemId>,
    /// Optional search term.
    #[serde(default)]
    pub search_term: Option<String>,
    /// Item types to include (empty = server default).
    #[serde(default)]
    pub include_item_types: Vec<MediaKind>,
    /// Optional genre filters.
    #[serde(default)]
    pub genres: Vec<String>,
    /// Optional watched-state filter (`Some(true)` = watched, `Some(false)` = unwatched).
    #[serde(default)]
    pub is_played: Option<bool>,
    /// Optional favorite filter (`Some(true)` = favorites only, `Some(false)` = non-favorites).
    #[serde(default)]
    pub is_favorite: Option<bool>,
    /// Sort field.
    #[serde(default = "default_library_sort")]
    pub sort_by: LibrarySort,
    /// Sort direction.
    #[serde(default = "default_sort_order")]
    pub sort_order: SortOrder,
    /// Zero-based pagination offset.
    #[serde(default)]
    pub start_index: u32,
    /// Maximum items to return in this page.
    #[serde(default = "default_library_limit")]
    pub limit: u32,
}

const fn default_library_sort() -> LibrarySort {
    LibrarySort::Name
}

const fn default_sort_order() -> SortOrder {
    SortOrder::Ascending
}

const fn default_library_limit() -> u32 {
    40
}

impl Default for LibraryQuery {
    fn default() -> Self {
        Self {
            parent_id: None,
            search_term: None,
            include_item_types: vec![MediaKind::Movie, MediaKind::Series, MediaKind::Album],
            genres: Vec::new(),
            is_played: None,
            is_favorite: None,
            sort_by: LibrarySort::Name,
            sort_order: SortOrder::Ascending,
            start_index: 0,
            limit: 40,
        }
    }
}

/// Paginated slice returned to UI views to keep bridge payloads bounded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct PagedResult<T> {
    /// Items in this page.
    pub items: Vec<T>,
    /// Total matching items on the server.
    pub total_count: u32,
    /// Zero-based start index of this slice.
    pub start_index: u32,
}

/// Per-library "Recently Added" row shown on the Home overview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct LibraryLatest {
    /// Source library metadata.
    pub library: LibraryView,
    /// Recently added items in this library.
    pub items: Vec<MediaItem>,
}

/// Home hub payload aggregating the primary rows shown on launch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct HomeHub {
    /// Top-level libraries.
    pub libraries: Vec<LibraryView>,
    /// Partially watched items.
    pub continue_watching: Vec<MediaItem>,
    /// Next unwatched episodes of active series.
    pub next_up: Vec<MediaItem>,
    /// Combined recently added items (backward-compatible summary).
    pub recently_added: Vec<MediaItem>,
    /// Per-library recently added rows (`Recently Added in Movies`, etc.).
    pub latest_by_library: Vec<LibraryLatest>,
}

/// Audio or subtitle stream metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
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
    /// Whether this track is an external sidecar file (not muxed inside the container).
    #[serde(default)]
    pub is_external: bool,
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
    /// When `true`, avoids direct play if the source contains embedded subtitle tracks
    /// so players that auto-render embedded subtitles (e.g. Linux GStreamer `playbin`)
    /// receive a stream-copied HLS remux without text tracks.
    #[serde(default)]
    pub strip_embedded_subtitles: bool,
    /// When `true`, the player renders embedded container subtitles (e.g. `libmpv`)
    /// so `SubtitleProfiles` may advertise `method: "Embed"`.
    #[serde(default)]
    pub supports_embedded_subtitles: bool,
}

/// Probed GStreamer demuxer and decoder capabilities on Linux.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent GStreamer plugin presence flags"
)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LinuxGStreamerCaps {
    /// `qtdemux` (MP4/M4V/MOV container demuxer, from `gst-plugins-good`).
    pub qtdemux: bool,
    /// `matroskademux` (MKV/WebM container demuxer, from `gst-plugins-good`).
    pub matroskademux: bool,
    /// `avdec_h265` / `vah265dec` (HEVC software/hardware decoder).
    pub hevc: bool,
    /// `vp9dec` / `avdec_vp9` / `vavp9dec` (VP9 decoder).
    pub vp9: bool,
    /// `dav1ddec` / `av1dec` / `vaav1dec` (AV1 decoder).
    pub av1: bool,
    /// `flacdec` (FLAC audio decoder, from `gst-plugins-good`).
    pub flac: bool,
    /// `avdec_ac3` / `a52dec` (Dolby Digital AC-3 decoder).
    pub ac3: bool,
    /// `avdec_eac3` (Dolby Digital Plus E-AC-3 decoder).
    pub eac3: bool,
    /// `avdec_dca` / `dtsdec` (DTS audio decoder).
    pub dts: bool,
    /// `avdec_truehd` (Dolby TrueHD decoder, from `gst-libav`).
    pub truehd: bool,
}

impl DeviceProfile {
    /// Builds a Linux GStreamer [`DeviceProfile`] matching only plugins actually installed.
    ///
    /// When `qtdemux` is missing (e.g. `gst-plugins-good` is not installed), this omits
    /// MP4/MKV direct play so Jellyfin remuxes/transcodes to MPEG-TS HLS (`hlsdemux` + `tsdemux`).
    pub fn for_linux(caps: LinuxGStreamerCaps) -> Self {
        let mut containers = Vec::new();
        if caps.qtdemux {
            containers.push("mp4".to_owned());
            containers.push("m4v".to_owned());
        }
        if caps.matroskademux {
            containers.push("mkv".to_owned());
            containers.push("webm".to_owned());
        }
        if containers.is_empty() {
            containers.push("ts".to_owned());
        }
        let mut video_codecs = vec!["h264".to_owned()];
        if caps.hevc {
            video_codecs.push("hevc".to_owned());
        }
        if caps.vp9 {
            video_codecs.push("vp9".to_owned());
        }
        if caps.av1 {
            video_codecs.push("av1".to_owned());
        }
        let mut audio_codecs = vec!["aac".to_owned(), "mp3".to_owned(), "opus".to_owned()];
        if caps.flac {
            audio_codecs.push("flac".to_owned());
        }
        if caps.ac3 {
            audio_codecs.push("ac3".to_owned());
        }
        if caps.eac3 {
            audio_codecs.push("eac3".to_owned());
        }
        if caps.dts {
            audio_codecs.push("dts".to_owned());
        }
        if caps.truehd {
            audio_codecs.push("truehd".to_owned());
        }
        Self {
            name: "Finsh Linux".to_owned(),
            direct_play_containers: containers,
            video_codecs,
            audio_codecs,
            subtitle_formats: vec![
                "vtt".to_owned(),
                "srt".to_owned(),
                "subrip".to_owned(),
                "ass".to_owned(),
                "ssa".to_owned(),
            ],
            max_bitrate_bps: None,
            strip_embedded_subtitles: true,
            supports_embedded_subtitles: false,
        }
    }

    /// Baseline conservative HLS/MP4 profile for M2 `<Video>` playback.
    pub fn baseline(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            direct_play_containers: vec!["mp4".to_owned(), "m4v".to_owned()],
            video_codecs: vec!["h264".to_owned(), "hevc".to_owned()],
            audio_codecs: vec!["aac".to_owned(), "mp3".to_owned(), "flac".to_owned()],
            subtitle_formats: vec![
                "vtt".to_owned(),
                "srt".to_owned(),
                "subrip".to_owned(),
                "ass".to_owned(),
                "ssa".to_owned(),
            ],
            max_bitrate_bps: None,
            strip_embedded_subtitles: false,
            supports_embedded_subtitles: false,
        }
    }

    /// Returns a tuned [`DeviceProfile`] for the given NSH target platform.
    pub fn for_platform(platform: &str) -> Self {
        match platform {
            "web" => Self {
                name: "Finsh Web".to_owned(),
                direct_play_containers: vec!["mp4".to_owned(), "webm".to_owned()],
                video_codecs: vec!["h264".to_owned(), "vp9".to_owned(), "av1".to_owned()],
                audio_codecs: vec!["aac".to_owned(), "opus".to_owned(), "mp3".to_owned()],
                subtitle_formats: vec!["vtt".to_owned()],
                max_bitrate_bps: Some(40_000_000),
                strip_embedded_subtitles: false,
                supports_embedded_subtitles: false,
            },
            "mpv" => Self {
                name: "Finsh mpv".to_owned(),
                direct_play_containers: vec![
                    "mkv".to_owned(),
                    "mp4".to_owned(),
                    "m4v".to_owned(),
                    "webm".to_owned(),
                    "mov".to_owned(),
                    "ts".to_owned(),
                ],
                video_codecs: vec![
                    "h264".to_owned(),
                    "hevc".to_owned(),
                    "av1".to_owned(),
                    "vp9".to_owned(),
                ],
                audio_codecs: vec![
                    "aac".to_owned(),
                    "ac3".to_owned(),
                    "eac3".to_owned(),
                    "opus".to_owned(),
                    "flac".to_owned(),
                    "truehd".to_owned(),
                    "dts".to_owned(),
                    "mp3".to_owned(),
                ],
                subtitle_formats: vec![
                    "ass".to_owned(),
                    "ssa".to_owned(),
                    "srt".to_owned(),
                    "subrip".to_owned(),
                    "vtt".to_owned(),
                    "pgssub".to_owned(),
                    "pgs".to_owned(),
                    "dvdsub".to_owned(),
                    "dvbsub".to_owned(),
                    "vobsub".to_owned(),
                ],
                max_bitrate_bps: None,
                strip_embedded_subtitles: false,
                supports_embedded_subtitles: true,
            },
            "ios" | "macos" => Self {
                name: format!("Finsh {platform}"),
                direct_play_containers: vec!["mp4".to_owned(), "m4v".to_owned(), "mov".to_owned()],
                video_codecs: vec!["h264".to_owned(), "hevc".to_owned()],
                audio_codecs: vec![
                    "aac".to_owned(),
                    "ac3".to_owned(),
                    "eac3".to_owned(),
                    "flac".to_owned(),
                    "alac".to_owned(),
                ],
                subtitle_formats: vec!["vtt".to_owned(), "srt".to_owned()],
                max_bitrate_bps: None,
                strip_embedded_subtitles: false,
                supports_embedded_subtitles: false,
            },
            _ => Self::baseline(format!("Finsh {platform}")),
        }
    }
}

/// How Jellyfin is delivering the resolved media stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum PlayMethod {
    /// Original file streamed directly without container remuxing or transcoding.
    DirectPlay,
    /// Original codecs remuxed into a compatible container/HLS playlist.
    DirectStream,
    /// Server-side video or audio transcode.
    Transcode,
}

/// Chapter marker within a media item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct ChapterInfo {
    /// Chapter title (e.g. `Intro`, `Chapter 1`).
    pub name: String,
    /// Start offset in milliseconds.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_ms: u64,
}

/// Played toggle action for `POST`/`DELETE /Users/{id}/PlayedItems/{itemId}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayedMark {
    /// Mark item as watched.
    Played,
    /// Mark item as unwatched.
    Unplayed,
}

/// Favorite toggle action for `POST`/`DELETE /Users/{id}/FavoriteItems/{itemId}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FavoriteMark {
    /// Add item to favorites.
    Favorite,
    /// Remove item from favorites.
    Unfavorite,
}

/// Jellyfin 10.10+ media segment category for Skip Intro / Skip Credits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum MediaSegmentKind {
    /// Opening title sequence.
    Intro,
    /// End credits / outro.
    Outro,
    /// "Previously on..." recap.
    Recap,
    /// Next-episode preview.
    Preview,
    /// Commercial break.
    Commercial,
    /// Any other segment type.
    Unknown,
}

/// Timed segment within a playable item (`GET /MediaSegments/{itemId}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct MediaSegment {
    /// Segment classification.
    pub kind: MediaSegmentKind,
    /// Segment start offset in milliseconds.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_ms: u64,
    /// Segment end offset in milliseconds.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_ms: u64,
}

/// Media category used by Seerr (Jellyseerr / Overseerr / Seerr).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SeerrMediaType {
    /// Feature film.
    Movie,
    /// Television series.
    Tv,
}

/// Availability / request lifecycle status reported by Seerr.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SeerrStatus {
    /// Not yet requested or in library.
    Unknown,
    /// Request awaiting admin approval.
    Pending,
    /// Approved and downloading/processing.
    Processing,
    /// Some seasons/episodes are available.
    PartiallyAvailable,
    /// Fully available on Jellyfin.
    Available,
    /// Request was declined or failed.
    Declined,
}

/// Discover or search item returned by Seerr.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct SeerrItem {
    /// TMDB identifier.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub tmdb_id: u64,
    /// Movie or TV series.
    pub media_type: SeerrMediaType,
    /// Display title.
    pub title: String,
    /// Release year, if known.
    pub year: Option<u16>,
    /// Plot synopsis.
    pub overview: Option<String>,
    /// Full poster URL, if available.
    pub poster_url: Option<String>,
    /// TMDB vote average (0..=10).
    pub rating: Option<f32>,
    /// Availability / request status.
    pub status: SeerrStatus,
}

/// Media request entry returned by Seerr (`GET /api/v1/request`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct SeerrRequest {
    /// Seerr request ID.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub id: u64,
    /// TMDB ID of requested media.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub tmdb_id: u64,
    /// Movie or TV series.
    pub media_type: SeerrMediaType,
    /// Display title of the requested media, if known.
    pub title: Option<String>,
    /// Full poster URL of the requested media, if available.
    pub poster_url: Option<String>,
    /// Current request status.
    pub status: SeerrStatus,
    /// Display name of requester, if present.
    pub requested_by: Option<String>,
}

/// TV season metadata returned by Seerr (`GET /api/v1/tv/{tmdbId}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct SeerrSeason {
    /// 1-based season number.
    pub season_number: u32,
    /// Human-readable season title (e.g. `Season 1`).
    pub name: Option<String>,
    /// Episode count in this season, if known.
    pub episode_count: Option<u32>,
}

/// Summary of whether Seerr is configured for the active Finsh account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct SeerrAccountStatus {
    /// Whether Seerr credentials are active for this account.
    pub configured: bool,
    /// Configured Seerr base URL, if any.
    pub base_url: Option<String>,
    /// Signed-in Seerr user's display name, if known.
    pub display_name: Option<String>,
}

/// Summary of which external ratings providers have API keys saved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct RatingsStatus {
    /// Whether a TVDB v4 API key is saved.
    pub tvdb: bool,
    /// Whether an MDBList API key is saved.
    pub mdblist: bool,
}

/// Auto-discovered Jellyfin plugin admin configuration page (`GET /web/ConfigurationPages`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AdminPluginPage {
    /// Internal page slug (e.g. `introskipper`).
    pub name: String,
    /// Human-readable menu label.
    pub display_name: String,
    /// Optional Jellyfin menu section (e.g. `server`, `plugins`).
    pub menu_section: Option<String>,
    /// Optional Jellyfin menu icon hint.
    pub menu_icon: Option<String>,
    /// Owning plugin ID, if reported.
    pub plugin_id: Option<String>,
    /// Whether the plugin asks to appear in the main admin sidebar.
    pub enable_in_main_menu: bool,
    /// Direct Jellyfin Web URL for opening the plugin's custom HTML config UI.
    pub web_url: String,
}

/// Admin capability manifest for the active Jellyfin account and server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AdminCapabilities {
    /// Whether the active account has `Policy.IsAdministrator == true`.
    pub is_admin: bool,
    /// Server display name.
    pub server_name: String,
    /// Jellyfin server version string.
    pub server_version: String,
    /// Host operating system reported by `/System/Info`, if available.
    pub operating_system: Option<String>,
    /// Whether the server supports remote restart.
    pub can_restart: bool,
    /// Whether the server supports remote shutdown.
    pub can_shutdown: bool,
    /// Auto-discovered plugin configuration pages from `/web/ConfigurationPages`.
    pub plugin_pages: Vec<AdminPluginPage>,
}

/// Active client session shown on the Admin Dashboard (`GET /Sessions`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AdminSession {
    /// Jellyfin session ID (used for remote Stop / Message actions).
    pub id: String,
    /// Signed-in user name, if any.
    pub user_name: Option<String>,
    /// Client application name (e.g. `Finsh`, `Jellyfin Web`).
    pub client: String,
    /// Device name.
    pub device_name: String,
    /// Title currently playing, if any.
    pub now_playing_title: Option<String>,
    /// Optional secondary line (e.g. series name or year).
    pub now_playing_subtitle: Option<String>,
    /// Active play method (`DirectPlay`, `DirectStream`, `Transcode`), if playing.
    pub play_method: Option<String>,
    /// Whether playback is currently paused.
    pub is_paused: bool,
    /// Current playback offset in milliseconds.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub position_ms: u64,
    /// Total item duration in milliseconds, if known.
    #[cfg_attr(feature = "ts-export", ts(type = "number | null"))]
    pub runtime_ms: Option<u64>,
    /// ISO-8601 last activity timestamp.
    pub last_activity_date: Option<String>,
}

/// Server activity log entry (`GET /System/ActivityLog/Entries`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AdminActivityEntry {
    /// Entry ID.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub id: u64,
    /// Headline message.
    pub name: String,
    /// Optional detail text.
    pub short_overview: Option<String>,
    /// Severity (`Information`, `Warning`, `Error`, etc.).
    pub severity: String,
    /// ISO-8601 timestamp.
    pub date: String,
    /// Activity category / type.
    pub kind: String,
}

/// Self-describing Jellyfin scheduled task (`GET /ScheduledTasks`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AdminScheduledTask {
    /// Task ID used with `POST/DELETE /ScheduledTasks/Running/{id}`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Category grouping (e.g. `Library`, `Trickplay`, `Application`).
    pub category: String,
    /// Description of what the task does.
    pub description: Option<String>,
    /// Current state (`Idle`, `Running`, `Cancelling`).
    pub state: String,
    /// Running completion percentage (`0.0..=100.0`), if currently running.
    pub current_progress_percent: Option<f32>,
    /// Last execution result (`Completed`, `Failed`, `Cancelled`, `Aborted`).
    pub last_execution_status: Option<String>,
    /// ISO-8601 end timestamp of the last execution.
    pub last_execution_end: Option<String>,
}

/// Configured Jellyfin library / virtual folder (`GET /Library/VirtualFolders`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AdminVirtualFolder {
    /// Library display name.
    pub name: String,
    /// Library item ID, if available.
    pub item_id: Option<String>,
    /// Collection type (`movies`, `tvshows`, `music`, etc.).
    pub collection_type: Option<String>,
    /// Configured filesystem paths on the server.
    pub locations: Vec<String>,
    /// Current refresh status (`Idle`, `Active`, etc.).
    pub refresh_status: Option<String>,
    /// Refresh progress percentage, if active.
    pub refresh_progress: Option<f32>,
}

/// Installed Jellyfin server plugin (`GET /Plugins`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AdminPlugin {
    /// Plugin GUID.
    pub id: String,
    /// Plugin display name.
    pub name: String,
    /// Installed version string.
    pub version: String,
    /// Plugin status (`Active`, `Restart`, `Disabled`, etc.).
    pub status: String,
    /// Short plugin description.
    pub description: Option<String>,
}

/// Server log file metadata (`GET /System/Logs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AdminLogFile {
    /// Log filename (e.g. `log_20261220.log`).
    pub name: String,
    /// File size in bytes.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub size_bytes: u64,
    /// ISO-8601 modification timestamp.
    pub date_modified: String,
}

/// Server user entry shown in Admin Users (`GET /Users`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AdminUser {
    /// Jellyfin user ID.
    pub id: String,
    /// Display username.
    pub name: String,
    /// Whether the user has administrator privileges.
    pub is_admin: bool,
    /// Whether the account is currently disabled.
    pub is_disabled: bool,
    /// ISO-8601 last activity timestamp, if any.
    pub last_activity_date: Option<String>,
    /// Primary avatar image tag, if available.
    pub primary_image_tag: Option<String>,
}

/// Subset of Jellyfin user policy fields toggled from the admin dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AdminUserPolicyUpdate {
    /// Whether the user has administrator privileges.
    pub is_admin: bool,
    /// Whether the account is disabled.
    pub is_disabled: bool,
}

/// Registered client device (`GET /Devices`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AdminDevice {
    /// Device ID (used with `DELETE /Devices?id=...`).
    pub id: String,
    /// Device name.
    pub name: String,
    /// Client app name.
    pub app_name: String,
    /// Client app version.
    pub app_version: String,
    /// Last signed-in username on this device.
    pub last_user_name: Option<String>,
    /// ISO-8601 last activity timestamp.
    pub date_last_activity: Option<String>,
}

/// Aggregated snapshot for the Finsh Admin Dashboard.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AdminDashboard {
    /// Server info, permissions, and auto-discovered plugin pages.
    pub capabilities: AdminCapabilities,
    /// Active client sessions.
    pub sessions: Vec<AdminSession>,
    /// Recent server activity log entries.
    pub activity: Vec<AdminActivityEntry>,
    /// Self-describing scheduled tasks across all categories and plugins.
    pub tasks: Vec<AdminScheduledTask>,
    /// Configured virtual folders / libraries.
    pub libraries: Vec<AdminVirtualFolder>,
    /// Installed server plugins.
    pub plugins: Vec<AdminPlugin>,
}

/// External multi-source ratings (TVDB, IMDb, Rotten Tomatoes, Metacritic, TMDB, AniList).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct ExternalRatings {
    /// TVDB score (0..=10 or normalized).
    pub tvdb_score: Option<f32>,
    /// IMDb score (0..=10).
    pub imdb_score: Option<f32>,
    /// IMDb vote count.
    #[cfg_attr(feature = "ts-export", ts(type = "number | null"))]
    pub imdb_votes: Option<u64>,
    /// Rotten Tomatoes Tomatometer (0..=100).
    pub rotten_tomatoes_critics: Option<u8>,
    /// Rotten Tomatoes Audience Score (0..=100).
    pub rotten_tomatoes_audience: Option<u8>,
    /// Metacritic Metascore (0..=100).
    pub metacritic: Option<u8>,
    /// TMDB user score (0..=10).
    pub tmdb_score: Option<f32>,
    /// AniList score (0..=100).
    pub anilist_score: Option<u8>,
}

/// Summary statistics for the local metadata and image cache.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct CacheStats {
    /// Number of cached media items (indexed for FTS5 search).
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub item_count: u64,
    /// Number of cached full item detail records.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub detail_count: u64,
    /// Number of cached artwork files on disk.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub image_count: u64,
    /// Total bytes occupied by cached artwork files on disk.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub image_bytes: u64,
}

/// Partial update applied optimistically to cached user-specific item state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CachedUserDataPatch {
    /// Updated watched/played flag, if changed.
    pub played: Option<bool>,
    /// Updated favorite flag, if changed.
    pub is_favorite: Option<bool>,
    /// Updated playback resume position in milliseconds, if changed.
    pub resume_ms: Option<u64>,
}

/// Subtitle track selection mode for `PlaybackInfo` negotiation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleSelection {
    /// Let Jellyfin choose the user's default subtitle track.
    #[default]
    Default,
    /// Explicitly disable subtitles (`SubtitleStreamIndex = -1`).
    Off,
    /// Select a specific subtitle stream index.
    Track(u32),
}

/// Request parameters for `POST /Items/{itemId}/PlaybackInfo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackRequest {
    /// Item ID to play.
    pub item_id: ItemId,
    /// Client capability profile.
    pub device_profile: DeviceProfile,
    /// Desired starting offset in milliseconds.
    pub start_position_ms: u64,
    /// Optional explicit audio track index.
    pub audio_stream_index: Option<u32>,
    /// Subtitle selection mode (default, explicitly off, or specific track).
    pub subtitle_selection: SubtitleSelection,
}

/// Negotiated playback plan returned by Jellyfin `PlaybackInfo`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct PlaybackPlan {
    /// Item ID being played.
    pub item_id: ItemId,
    /// Server-assigned play session ID for progress reporting.
    pub play_session_id: String,
    /// Selected media source ID.
    pub media_source_id: String,
    /// Delivery method chosen by Jellyfin.
    pub play_method: PlayMethod,
    /// Fully qualified stream URL ready for the player.
    pub stream_url: String,
    /// Total duration in milliseconds if known.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub duration_ms: u64,
    /// Available audio tracks for this media source.
    pub audio_tracks: Vec<TrackInfo>,
    /// Available subtitle tracks for this media source.
    pub subtitle_tracks: Vec<TrackInfo>,
    /// Chapter markers, if available.
    pub chapters: Vec<ChapterInfo>,
    /// Source video width in pixels, if reported by Jellyfin.
    #[serde(default)]
    pub source_width: Option<u32>,
    /// Source video height in pixels, if reported by Jellyfin.
    #[serde(default)]
    pub source_height: Option<u32>,
    /// Source media bitrate in bits per second, if reported by Jellyfin.
    #[serde(default)]
    #[cfg_attr(feature = "ts-export", ts(type = "number | null"))]
    pub source_bitrate_bps: Option<u64>,
}

fn redact_url_query(url: &str) -> Cow<'_, str> {
    match url.split_once('?') {
        Some((base, _query)) => Cow::Owned(format!("{base}?[REDACTED]")),
        None => Cow::Borrowed(url),
    }
}

impl std::fmt::Debug for PlaybackPlan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlaybackPlan")
            .field("item_id", &self.item_id)
            .field("play_session_id", &self.play_session_id)
            .field("media_source_id", &self.media_source_id)
            .field("play_method", &self.play_method)
            .field("stream_url", &redact_url_query(&self.stream_url))
            .field("duration_ms", &self.duration_ms)
            .field("audio_tracks", &self.audio_tracks)
            .field("subtitle_tracks", &self.subtitle_tracks)
            .field("chapters", &self.chapters)
            .field("source_width", &self.source_width)
            .field("source_height", &self.source_height)
            .field("source_bitrate_bps", &self.source_bitrate_bps)
            .finish()
    }
}

/// Playback progress payload posted to `/Sessions/Playing*` endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct PlaybackReport {
    /// Item ID being played.
    pub item_id: ItemId,
    /// Media source ID from [`PlaybackPlan`].
    pub media_source_id: String,
    /// Play session ID from [`PlaybackPlan`].
    pub play_session_id: String,
    /// Delivery method active during playback.
    pub play_method: PlayMethod,
    /// Current playback position in milliseconds.
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub position_ms: u64,
    /// Whether playback is currently paused.
    pub is_paused: bool,
    /// Active audio stream index, if any.
    pub audio_stream_index: Option<u32>,
    /// Active subtitle stream index, if any.
    pub subtitle_stream_index: Option<u32>,
}

/// Exports TypeScript wire definitions for all bridge domain models into `cfg`'s output directory.
///
/// # Errors
///
/// Returns [`ts_rs::ExportError`] if any type fails to write.
#[cfg(feature = "ts-export")]
pub fn export_ts_types(cfg: &ts_rs::Config) -> Result<(), ts_rs::ExportError> {
    use ts_rs::TS as _;

    ServerId::export_all(cfg)?;
    UserId::export_all(cfg)?;
    ItemId::export_all(cfg)?;
    ServerProfile::export_all(cfg)?;
    QuickConnectState::export_all(cfg)?;
    SessionSummary::export_all(cfg)?;
    AccountProfile::export_all(cfg)?;
    PublicUser::export_all(cfg)?;
    LibraryKind::export_all(cfg)?;
    LibraryView::export_all(cfg)?;
    MediaKind::export_all(cfg)?;
    MediaItem::export_all(cfg)?;
    PersonInfo::export_all(cfg)?;
    TrickplayInfo::export_all(cfg)?;
    ItemDetail::export_all(cfg)?;
    LibrarySort::export_all(cfg)?;
    SortOrder::export_all(cfg)?;
    LibraryQuery::export_all(cfg)?;
    PagedResult::<MediaItem>::export_all(cfg)?;
    LibraryLatest::export_all(cfg)?;
    HomeHub::export_all(cfg)?;
    TrackInfo::export_all(cfg)?;
    PlayMethod::export_all(cfg)?;
    ChapterInfo::export_all(cfg)?;
    MediaSegmentKind::export_all(cfg)?;
    MediaSegment::export_all(cfg)?;
    SeerrMediaType::export_all(cfg)?;
    SeerrStatus::export_all(cfg)?;
    SeerrItem::export_all(cfg)?;
    SeerrRequest::export_all(cfg)?;
    SeerrSeason::export_all(cfg)?;
    SeerrAccountStatus::export_all(cfg)?;
    RatingsStatus::export_all(cfg)?;
    AdminPluginPage::export_all(cfg)?;
    AdminCapabilities::export_all(cfg)?;
    AdminSession::export_all(cfg)?;
    AdminActivityEntry::export_all(cfg)?;
    AdminScheduledTask::export_all(cfg)?;
    AdminVirtualFolder::export_all(cfg)?;
    AdminPlugin::export_all(cfg)?;
    AdminLogFile::export_all(cfg)?;
    AdminUser::export_all(cfg)?;
    AdminUserPolicyUpdate::export_all(cfg)?;
    AdminDevice::export_all(cfg)?;
    AdminDashboard::export_all(cfg)?;
    ExternalRatings::export_all(cfg)?;
    CacheStats::export_all(cfg)?;
    PlaybackPlan::export_all(cfg)?;
    PlaybackReport::export_all(cfg)?;
    Ok(())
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

    #[test]
    fn ticks_roundtrip_ms() {
        assert_eq!(ticks_to_ms(93_000_000_000), 9_300_000);
        assert_eq!(ms_to_ticks(1_250), 12_500_000);
    }

    #[test]
    fn authorization_header_formats_with_and_without_token() {
        let id = ClientIdentity {
            client: "Finsh".to_owned(),
            device: "Linux".to_owned(),
            device_id: "dev-1".to_owned(),
            version: "0.1.0".to_owned(),
        };
        assert_eq!(
            id.authorization_header(None),
            "MediaBrowser Client=\"Finsh\", Device=\"Linux\", DeviceId=\"dev-1\", Version=\"0.1.0\""
        );
        assert_eq!(
            id.authorization_header(Some("tok123")),
            "MediaBrowser Client=\"Finsh\", Device=\"Linux\", DeviceId=\"dev-1\", Version=\"0.1.0\", Token=\"tok123\""
        );
    }

    #[test]
    fn server_profile_rejects_malformed_urls() {
        for bad in [
            "http://:8096",
            "https://",
            "https://?x=1",
            "https://example.com?foo=bar",
            "https://example.com#frag",
            "https://example.com/bad path",
            "https://example.com\r\nX-Injected: 1",
            "http:///only-path",
            "http://[]:8096",
            "http://[::1",
        ] {
            assert!(
                ServerProfile::new("srv", "Name", bad).is_err(),
                "expected invalid url for {bad:?}"
            );
        }
        assert!(ServerProfile::new("srv", "IPv6", "http://[::1]:8096").is_ok());
    }

    #[test]
    fn vault_keys_namespace_and_escape_colons() {
        let k1 = account_vault_key(&ServerId("a:b".to_owned()), &UserId("c".to_owned()));
        let k2 = account_vault_key(&ServerId("a".to_owned()), &UserId("b:c".to_owned()));
        assert_ne!(k1, k2);
        assert!(k1.starts_with("jf:"));
        assert_eq!(encode_vault_key_segment("seerr:100%"), "seerr%3A100%25");
    }

    #[test]
    fn escape_header_value_strips_control_chars_and_escapes_quotes() {
        let id = ClientIdentity {
            client: "Finsh\r\nEvil: 1".to_owned(),
            device: "My \"Box\"\\1\x00".to_owned(),
            device_id: "dev\t1".to_owned(),
            version: "0.1.0".to_owned(),
        };
        let header = id.authorization_header(Some("tok\n123"));
        assert!(!header.contains('\r'));
        assert!(!header.contains('\n'));
        assert!(!header.contains('\0'));
        assert!(!header.contains('\t'));
        assert!(header.contains("Client=\"FinshEvil: 1\""));
        assert!(header.contains("Device=\"My \\\"Box\\\"\\\\1\""));
        assert!(header.contains("Token=\"tok123\""));
    }

    #[test]
    fn debug_redacts_quick_connect_secret_and_playback_plan_query() {
        let qc = QuickConnectState {
            secret: "super-secret-qc".to_owned(),
            code: "482913".to_owned(),
            authenticated: false,
        };
        let qc_dbg = format!("{qc:?}");
        assert!(!qc_dbg.contains("super-secret-qc"));
        assert!(qc_dbg.contains("[REDACTED]"));
        assert!(qc_dbg.contains("482913"));

        let plan = PlaybackPlan {
            item_id: ItemId("item-1".to_owned()),
            play_session_id: "ps-1".to_owned(),
            media_source_id: "ms-1".to_owned(),
            play_method: PlayMethod::DirectPlay,
            stream_url: "https://jf.local/Videos/1/stream.mp4?api_key=secret-tok&Static=true"
                .to_owned(),
            duration_ms: 1000,
            audio_tracks: vec![],
            subtitle_tracks: vec![],
            chapters: vec![],
            source_width: None,
            source_height: None,
            source_bitrate_bps: None,
        };
        let plan_dbg = format!("{plan:?}");
        assert!(!plan_dbg.contains("secret-tok"));
        assert!(plan_dbg.contains("https://jf.local/Videos/1/stream.mp4?[REDACTED]"));
    }

    #[test]
    fn clamp_score_0_100_handles_bounds_and_non_finite() {
        assert_eq!(clamp_score_0_100(87.6), Some(88));
        assert_eq!(clamp_score_0_100(-5.0), Some(0));
        assert_eq!(clamp_score_0_100(140.0), Some(100));
        assert_eq!(clamp_score_0_100(f32::NAN), None);
        assert_eq!(clamp_score_0_100(f32::INFINITY), None);
        assert_eq!(clamp_score_0_100(f32::NEG_INFINITY), None);
    }

    #[test]
    fn linux_device_profile_advertises_probed_4k_and_surround_codecs() {
        let profile = DeviceProfile::for_linux(LinuxGStreamerCaps {
            qtdemux: true,
            matroskademux: true,
            hevc: true,
            vp9: true,
            av1: true,
            flac: true,
            ac3: true,
            eac3: true,
            dts: true,
            truehd: true,
        });
        assert!(profile.direct_play_containers.contains(&"mp4".to_owned()));
        assert!(profile.direct_play_containers.contains(&"mkv".to_owned()));
        for codec in ["h264", "hevc", "vp9", "av1"] {
            assert!(
                profile.video_codecs.iter().any(|c| c == codec),
                "missing video codec {codec}"
            );
        }
        for codec in ["aac", "mp3", "opus", "flac", "ac3", "eac3", "dts", "truehd"] {
            assert!(
                profile.audio_codecs.iter().any(|c| c == codec),
                "missing audio codec {codec}"
            );
        }
    }
}
