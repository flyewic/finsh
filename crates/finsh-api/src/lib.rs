//! Typed Jellyfin HTTP/WebSocket protocol boundary and URL builders.

use finsh_core::{ItemId, LibraryView, MediaItem, ServerProfile, UserId};
use thiserror::Error;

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
}

/// Builds deterministic Jellyfin image URLs with optional cache tags and max dimensions.
pub fn primary_image_url(
    server: &ServerProfile,
    item_id: &ItemId,
    tag: Option<&str>,
    max_width: Option<u32>,
) -> String {
    let mut url = format!("{}/Items/{}/Images/Primary", server.base_url, item_id.0);
    let mut has_query = false;
    if let Some(tag_value) = tag {
        url.push_str("?tag=");
        url.push_str(tag_value);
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
    fn builds_primary_image_url_with_tag_and_width() {
        let server = ServerProfile::new("s1", "Home", "https://jf.local").expect("valid");
        let url = primary_image_url(&server, &ItemId("abc".to_owned()), Some("t1"), Some(400));
        assert_eq!(
            url,
            "https://jf.local/Items/abc/Images/Primary?tag=t1&maxWidth=400"
        );
    }
}
