//! Typed Jellyfin HTTP/WebSocket protocol boundary and URL builders.

mod admin_dto;
mod dto;
#[cfg(not(target_arch = "wasm32"))]
mod http;

use std::fmt;

use finsh_core::{
    AdminActivityEntry, AdminCapabilities, AdminDevice, AdminLogFile, AdminPlugin,
    AdminScheduledTask, AdminSession, AdminUser, AdminUserPolicyUpdate, AdminVirtualFolder,
    FavoriteMark, ItemDetail, ItemId, LibraryQuery, LibraryView, MediaItem, MediaSegment,
    PagedResult, PlaybackPlan, PlaybackReport, PlaybackRequest, PlayedMark, PublicUser,
    QuickConnectState, ServerInfo, ServerProfile, UserId,
};
use thiserror::Error;

#[cfg(not(target_arch = "wasm32"))]
pub use http::HttpJellyfinClient;

/// Errors returned by Jellyfin API operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// Server rejected credentials or access token (HTTP 401).
    #[error("authentication failed")]
    Unauthorized,
    /// Non-2xx HTTP response from the server (e.g. HTTP 403, 404, 500).
    #[error("HTTP {status}: {body}")]
    Http {
        /// HTTP status code.
        status: u16,
        /// Bounded response body snippet.
        body: String,
    },
    /// Network transport or server connectivity failure.
    #[error("network error: {0}")]
    Network(String),
    /// Unexpected server response payload.
    #[error("protocol error: {0}")]
    Protocol(String),
}

/// Authenticated login result returned by a Jellyfin server.
#[derive(Clone, PartialEq, Eq)]
pub struct AuthResult {
    /// Authenticated user ID.
    pub user_id: UserId,
    /// Display username.
    pub username: String,
    /// Opaque Jellyfin access token (stored in `finsh-vault`).
    pub access_token: String,
    /// Optional primary avatar image tag (`User.PrimaryImageTag`).
    pub primary_image_tag: Option<String>,
}

impl fmt::Debug for AuthResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthResult")
            .field("user_id", &self.user_id)
            .field("username", &self.username)
            .field("access_token", &"[REDACTED]")
            .field("primary_image_tag", &self.primary_image_tag)
            .finish()
    }
}

/// Synchronous protocol trait implemented by real HTTP clients and test mocks.
pub trait JellyfinClient {
    /// Fetches public server metadata (`GET /System/Info/Public`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] on transport or protocol errors.
    fn get_public_info(&self, server: &ServerProfile) -> Result<ServerInfo, ApiError>;

    /// Lists publicly visible users on `server` (`GET /Users/Public`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] on transport or protocol errors.
    fn get_public_users(&self, server: &ServerProfile) -> Result<Vec<PublicUser>, ApiError>;

    /// Authenticates a user with username and password.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] on invalid credentials or transport failures.
    fn authenticate_by_name(
        &self,
        server: &ServerProfile,
        username: &str,
        password: &str,
    ) -> Result<AuthResult, ApiError>;

    /// Starts a Quick Connect authorization challenge.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if Quick Connect is disabled or the request fails.
    fn initiate_quick_connect(&self, server: &ServerProfile)
    -> Result<QuickConnectState, ApiError>;

    /// Polls a Quick Connect challenge by its `secret`.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if polling fails.
    fn poll_quick_connect(
        &self,
        server: &ServerProfile,
        secret: &str,
    ) -> Result<QuickConnectState, ApiError>;

    /// Exchanges an approved Quick Connect `secret` for a full user session.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the challenge is not approved or exchange fails.
    fn authenticate_quick_connect(
        &self,
        server: &ServerProfile,
        secret: &str,
    ) -> Result<AuthResult, ApiError>;

    /// Lists top-level library views for `user_id`.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_library_views(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
    ) -> Result<Vec<LibraryView>, ApiError>;

    /// Lists resumeable items ("Continue Watching") for `user_id`.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_resume_items(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        limit: usize,
    ) -> Result<Vec<MediaItem>, ApiError>;

    /// Lists "Next Up" episodes for `user_id`.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_next_up(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        limit: usize,
    ) -> Result<Vec<MediaItem>, ApiError>;

    /// Lists recently added items for `user_id` (optionally scoped to `parent_id` library).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_latest_items(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        parent_id: Option<&ItemId>,
        limit: usize,
    ) -> Result<Vec<MediaItem>, ApiError>;

    /// Queries paginated library items or searches across libraries.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn query_items(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        query: &LibraryQuery,
    ) -> Result<PagedResult<MediaItem>, ApiError>;

    /// Fetches full metadata and stream tracks for a single item.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_item_detail(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        item_id: &ItemId,
    ) -> Result<ItemDetail, ApiError>;

    /// Lists seasons for a TV series.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_seasons(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        series_id: &ItemId,
    ) -> Result<Vec<MediaItem>, ApiError>;

    /// Lists episodes for a TV series (optionally filtered to `season_id`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_episodes(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        series_id: &ItemId,
        season_id: Option<&ItemId>,
    ) -> Result<Vec<MediaItem>, ApiError>;

    /// Negotiates a playable stream (`POST /Items/{itemId}/PlaybackInfo`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if negotiation fails or no media sources exist.
    fn resolve_playback(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        request: &PlaybackRequest,
    ) -> Result<PlaybackPlan, ApiError>;

    /// Reports playback start (`POST /Sessions/Playing`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if reporting fails.
    fn report_playback_start(
        &self,
        server: &ServerProfile,
        access_token: &str,
        report: &PlaybackReport,
    ) -> Result<(), ApiError>;

    /// Reports playback progress (`POST /Sessions/Playing/Progress`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if reporting fails.
    fn report_playback_progress(
        &self,
        server: &ServerProfile,
        access_token: &str,
        report: &PlaybackReport,
    ) -> Result<(), ApiError>;

    /// Reports playback stop (`POST /Sessions/Playing/Stopped`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if reporting fails.
    fn report_playback_stopped(
        &self,
        server: &ServerProfile,
        access_token: &str,
        report: &PlaybackReport,
    ) -> Result<(), ApiError>;

    /// Marks an item played (`POST`) or unplayed (`DELETE`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn set_played(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        item_id: &ItemId,
        mark: PlayedMark,
    ) -> Result<(), ApiError>;

    /// Marks an item favorite (`POST`) or unfavorite (`DELETE`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn set_favorite(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        item_id: &ItemId,
        mark: FavoriteMark,
    ) -> Result<(), ApiError>;

    /// Lists similar items ("More Like This") for `item_id`.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_similar_items(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        item_id: &ItemId,
        limit: usize,
    ) -> Result<Vec<MediaItem>, ApiError>;

    /// Lists movies and series featuring `person_id`.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_person_items(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
        person_id: &ItemId,
        limit: usize,
    ) -> Result<Vec<MediaItem>, ApiError>;

    /// Fetches timed intro/outro/recap segments (`GET /MediaSegments/{itemId}`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_media_segments(
        &self,
        server: &ServerProfile,
        access_token: &str,
        item_id: &ItemId,
    ) -> Result<Vec<MediaSegment>, ApiError>;

    /// Probes admin privileges and auto-discovered plugin config pages for the active user.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_admin_capabilities(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
    ) -> Result<AdminCapabilities, ApiError> {
        Ok(AdminCapabilities::default())
    }

    /// Lists active client sessions (`GET /Sessions`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_admin_sessions(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
    ) -> Result<Vec<AdminSession>, ApiError> {
        Ok(Vec::new())
    }

    /// Lists recent server activity log entries (`GET /System/ActivityLog/Entries`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_admin_activity(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
        _limit: usize,
    ) -> Result<Vec<AdminActivityEntry>, ApiError> {
        Ok(Vec::new())
    }

    /// Lists self-describing scheduled tasks (`GET /ScheduledTasks`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_scheduled_tasks(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
    ) -> Result<Vec<AdminScheduledTask>, ApiError> {
        Ok(Vec::new())
    }

    /// Starts a scheduled task (`POST /ScheduledTasks/Running/{taskId}`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn start_scheduled_task(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
        _task_id: &str,
    ) -> Result<(), ApiError> {
        Ok(())
    }

    /// Stops a running scheduled task (`DELETE /ScheduledTasks/Running/{taskId}`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn stop_scheduled_task(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
        _task_id: &str,
    ) -> Result<(), ApiError> {
        Ok(())
    }

    /// Lists configured libraries / virtual folders (`GET /Library/VirtualFolders`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_virtual_folders(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
    ) -> Result<Vec<AdminVirtualFolder>, ApiError> {
        Ok(Vec::new())
    }

    /// Triggers a full library scan (`POST /Library/Refresh`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn refresh_all_libraries(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
    ) -> Result<(), ApiError> {
        Ok(())
    }

    /// Lists installed server plugins (`GET /Plugins`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_plugins(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
    ) -> Result<Vec<AdminPlugin>, ApiError> {
        Ok(Vec::new())
    }

    /// Requests a Jellyfin server restart (`POST /System/Restart`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn restart_server(&self, _server: &ServerProfile, _access_token: &str) -> Result<(), ApiError> {
        Ok(())
    }

    /// Stops active playback on a remote client session (`POST /Sessions/{id}/Playing/Stop`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn stop_session_playback(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
        _session_id: &str,
    ) -> Result<(), ApiError> {
        Ok(())
    }

    /// Sends a toast message to a remote client session (`POST /Sessions/{id}/Message`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn send_session_message(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
        _session_id: &str,
        _header: &str,
        _text: &str,
    ) -> Result<(), ApiError> {
        Ok(())
    }

    /// Lists server log files (`GET /System/Logs`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_server_logs(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
    ) -> Result<Vec<AdminLogFile>, ApiError> {
        Ok(Vec::new())
    }

    /// Reads the tail of a server log file (`GET /System/Logs/Log?name=...`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_server_log_content(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
        _name: &str,
    ) -> Result<String, ApiError> {
        Ok(String::new())
    }

    /// Lists all Jellyfin server users (`GET /Users`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_admin_users(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
    ) -> Result<Vec<AdminUser>, ApiError> {
        Ok(Vec::new())
    }

    /// Lists registered client devices (`GET /Devices`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_admin_devices(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
    ) -> Result<Vec<AdminDevice>, ApiError> {
        Ok(Vec::new())
    }

    /// Deletes/revokes a registered device (`DELETE /Devices?id=...`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn delete_admin_device(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
        _device_id: &str,
    ) -> Result<(), ApiError> {
        Ok(())
    }

    /// Creates a new Jellyfin user account (`POST /Users/New`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn create_admin_user(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
        _name: &str,
        _password: &str,
    ) -> Result<AdminUser, ApiError> {
        Ok(AdminUser {
            id: String::new(),
            name: String::new(),
            is_admin: false,
            is_disabled: false,
            last_activity_date: None,
            primary_image_tag: None,
        })
    }

    /// Deletes a Jellyfin user account (`DELETE /Users/{id}`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn delete_admin_user(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
        _user_id: &UserId,
    ) -> Result<(), ApiError> {
        Ok(())
    }

    /// Updates a user's admin/disabled policy flags (`GET /Users/{id}` + `POST /Users/{id}/Policy`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn update_admin_user_policy(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
        _user_id: &UserId,
        _policy: AdminUserPolicyUpdate,
    ) -> Result<(), ApiError> {
        Ok(())
    }

    /// Resets or changes a user's password (`POST /Users/Password?userId={id}`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn reset_admin_user_password(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
        _user_id: &UserId,
        _new_password: &str,
    ) -> Result<(), ApiError> {
        Ok(())
    }

    /// Triggers a Jellyfin server shutdown (`POST /System/Shutdown`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn shutdown_server(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
    ) -> Result<(), ApiError> {
        Ok(())
    }

    /// Triggers metadata and artwork refresh for a single item (`POST /Items/{id}/Refresh`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn refresh_item_metadata(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
        _item_id: &ItemId,
    ) -> Result<(), ApiError> {
        Ok(())
    }

    /// Creates a new Jellyfin playlist (`POST /Playlists`) and returns its created item ID.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn create_playlist(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
        _user_id: &UserId,
        _name: &str,
        _item_ids: &[ItemId],
    ) -> Result<ItemId, ApiError> {
        Ok(ItemId(String::new()))
    }

    /// Adds items to an existing Jellyfin playlist (`POST /Playlists/{id}/Items`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn add_to_playlist(
        &self,
        _server: &ServerProfile,
        _access_token: &str,
        _user_id: &UserId,
        _playlist_id: &ItemId,
        _item_ids: &[ItemId],
    ) -> Result<(), ApiError> {
        Ok(())
    }
}

/// Builds deterministic Jellyfin primary image URLs with optional cache tags and max width.
pub fn primary_image_url(
    server: &ServerProfile,
    item_id: &ItemId,
    tag: Option<&str>,
    max_width: Option<u32>,
) -> String {
    image_url(server, item_id, "Primary", tag, max_width)
}

/// Builds deterministic Jellyfin backdrop image URLs.
pub fn backdrop_image_url(
    server: &ServerProfile,
    item_id: &ItemId,
    tag: Option<&str>,
    max_width: Option<u32>,
) -> String {
    image_url(server, item_id, "Backdrop/0", tag, max_width)
}

/// Builds a Jellyfin external subtitle stream URL (e.g. `vtt`, `srt`, `ass`).
pub fn subtitle_url(
    server: &ServerProfile,
    item_id: &ItemId,
    media_source_id: &str,
    stream_index: u32,
    format: &str,
    api_key: Option<&str>,
) -> String {
    let mut url = format!(
        "{}/Videos/{}/{}/Subtitles/{stream_index}/0/Stream.{}",
        server.base_url,
        urlencoding::encode(&item_id.0),
        urlencoding::encode(media_source_id),
        urlencoding::encode(format)
    );
    if let Some(token) = api_key.filter(|t| !t.is_empty()) {
        url.push_str("?api_key=");
        url.push_str(&urlencoding::encode(token));
    }
    url
}

/// Builds a Jellyfin universal audio stream URL (direct-plays supported formats, transcodes to MP3 if needed).
pub fn audio_stream_url(server: &ServerProfile, item_id: &ItemId, api_key: Option<&str>) -> String {
    let mut url = format!(
        "{}/Audio/{}/universal?Container=mp3,aac,m4a,ogg,opus,flac&TranscodingContainer=mp3&TranscodingProtocol=http&AudioCodec=mp3&MaxStreamingBitrate=320000",
        server.base_url,
        urlencoding::encode(&item_id.0)
    );
    if let Some(token) = api_key.filter(|t| !t.is_empty()) {
        url.push_str("&api_key=");
        url.push_str(&urlencoding::encode(token));
    }
    url
}

/// Builds a Jellyfin trickplay sprite tile URL for timeline scrubbing previews.
pub fn trickplay_tile_url(
    server: &ServerProfile,
    item_id: &ItemId,
    media_source_id: Option<&str>,
    width: u32,
    tile_index: u32,
    api_key: Option<&str>,
) -> String {
    let mut url = format!(
        "{}/Videos/{}/Trickplay/{width}/{tile_index}.jpg",
        server.base_url,
        urlencoding::encode(&item_id.0)
    );
    let mut has_query = false;
    if let Some(ms_id) = media_source_id.filter(|s| !s.is_empty()) {
        url.push_str("?mediaSourceId=");
        url.push_str(&urlencoding::encode(ms_id));
        has_query = true;
    }
    if let Some(token) = api_key.filter(|t| !t.is_empty()) {
        url.push(if has_query { '&' } else { '?' });
        url.push_str("api_key=");
        url.push_str(&urlencoding::encode(token));
    }
    url
}

fn image_url(
    server: &ServerProfile,
    item_id: &ItemId,
    kind: &str,
    tag: Option<&str>,
    max_width: Option<u32>,
) -> String {
    let mut url = format!(
        "{}/Items/{}/Images/{kind}",
        server.base_url,
        urlencoding::encode(&item_id.0)
    );
    let mut has_query = false;
    if let Some(tag_value) = tag {
        url.push_str("?tag=");
        url.push_str(&urlencoding::encode(tag_value));
        has_query = true;
    }
    if let Some(width) = max_width {
        url.push(if has_query { '&' } else { '?' });
        url.push_str("maxWidth=");
        url.push_str(&width.to_string());
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_primary_and_backdrop_image_urls() {
        let server = ServerProfile::new("s1", "Home", "https://jf.local").expect("valid");
        let primary = primary_image_url(&server, &ItemId("abc".to_owned()), Some("t1"), Some(400));
        assert_eq!(
            primary,
            "https://jf.local/Items/abc/Images/Primary?tag=t1&maxWidth=400"
        );
        let backdrop = backdrop_image_url(&server, &ItemId("abc".to_owned()), None, Some(1280));
        assert_eq!(
            backdrop,
            "https://jf.local/Items/abc/Images/Backdrop/0?maxWidth=1280"
        );
    }

    #[test]
    fn encodes_item_ids_and_subtitle_format() {
        let server = ServerProfile::new("s1", "Home", "https://jf.local").expect("valid");
        let url = subtitle_url(
            &server,
            &ItemId("id/1?x".to_owned()),
            "ms/1",
            2,
            "vtt?evil=1",
            Some("tok"),
        );
        assert_eq!(
            url,
            "https://jf.local/Videos/id%2F1%3Fx/ms%2F1/Subtitles/2/0/Stream.vtt%3Fevil%3D1?api_key=tok"
        );
        let tile = trickplay_tile_url(&server, &ItemId("a/b".to_owned()), None, 320, 0, None);
        assert_eq!(tile, "https://jf.local/Videos/a%2Fb/Trickplay/320/0.jpg");
    }

    #[test]
    fn redacts_access_token_in_auth_result_debug() {
        let auth = AuthResult {
            user_id: UserId("u1".to_owned()),
            username: "alice".to_owned(),
            access_token: "super-secret-token".to_owned(),
            primary_image_tag: None,
        };
        let dbg = format!("{auth:?}");
        assert!(!dbg.contains("super-secret-token"));
        assert!(dbg.contains("[REDACTED]"));
    }
}
