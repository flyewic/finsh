//! Typed Jellyfin HTTP/WebSocket protocol boundary and URL builders.

mod dto;
#[cfg(not(target_arch = "wasm32"))]
mod http;

use finsh_core::{
    ItemDetail, ItemId, LibraryQuery, LibraryView, MediaItem, PagedResult, QuickConnectState,
    ServerInfo, ServerProfile, UserId,
};
use thiserror::Error;

#[cfg(not(target_arch = "wasm32"))]
pub use http::HttpJellyfinClient;

/// Errors returned by Jellyfin API operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// Server rejected credentials or access token.
    #[error("authentication failed")]
    Unauthorized,
    /// Network transport or server connectivity failure.
    #[error("network error: {0}")]
    Network(String),
    /// Unexpected server response payload.
    #[error("protocol error: {0}")]
    Protocol(String),
}

/// Authenticated login result returned by a Jellyfin server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthResult {
    /// Authenticated user ID.
    pub user_id: UserId,
    /// Display username.
    pub username: String,
    /// Opaque Jellyfin access token (stored in `finsh-vault`).
    pub access_token: String,
}

/// Synchronous protocol trait implemented by real HTTP clients and test mocks.
pub trait JellyfinClient {
    /// Fetches public server metadata (`GET /System/Info/Public`).
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] on transport or protocol errors.
    fn get_public_info(&self, server: &ServerProfile) -> Result<ServerInfo, ApiError>;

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

    /// Lists recently added items for `user_id`.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError`] if the request fails.
    fn get_latest_items(
        &self,
        server: &ServerProfile,
        access_token: &str,
        user_id: &UserId,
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

fn image_url(
    server: &ServerProfile,
    item_id: &ItemId,
    kind: &str,
    tag: Option<&str>,
    max_width: Option<u32>,
) -> String {
    let mut url = format!("{}/Items/{}/Images/{kind}", server.base_url, item_id.0);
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
}
