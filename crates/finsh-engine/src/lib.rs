//! Headless authoritative application engine for Finsh.

use finsh_api::{ApiError, JellyfinClient};
use finsh_core::{LibraryView, MediaItem, PlaybackState, ServerProfile, SessionSummary};
use finsh_player::{MediaPlayer, PlaybackSource, PlayerError};
use finsh_store::{CacheStore, StoreError};
use finsh_vault::{SecretVault, VaultError};
use thiserror::Error;

/// Errors returned by [`Engine`] operations.
#[derive(Debug, Error)]
pub enum EngineError {
    /// No active authenticated server session.
    #[error("not signed in")]
    NotSignedIn,
    /// Jellyfin protocol error.
    #[error(transparent)]
    Api(#[from] ApiError),
    /// Local cache store error.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// Secret vault error.
    #[error(transparent)]
    Vault(#[from] VaultError),
    /// Media player error.
    #[error(transparent)]
    Player(#[from] PlayerError),
}

/// Authoritative headless Finsh engine parameterized over backend traits.
#[derive(Debug)]
pub struct Engine<A, S, V, P> {
    api: A,
    store: S,
    vault: V,
    player: P,
    session: Option<SessionSummary>,
}

impl<A, S, V, P> Engine<A, S, V, P>
where
    A: JellyfinClient,
    S: CacheStore,
    V: SecretVault,
    P: MediaPlayer,
{
    /// Creates a new headless [`Engine`] with the given backend implementations.
    pub fn new(api: A, store: S, vault: V, player: P) -> Self {
        Self {
            api,
            store,
            vault,
            player,
            session: None,
        }
    }

    /// Returns the currently active authenticated session, if any.
    pub fn session(&self) -> Option<&SessionSummary> {
        self.session.as_ref()
    }

    /// Signs into `server` using username and password, storing the token in the vault.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if authentication or persistence fails.
    pub fn sign_in(
        &mut self,
        server: ServerProfile,
        username: &str,
        password: &str,
    ) -> Result<SessionSummary, EngineError> {
        let auth = self.api.authenticate_by_name(&server, username, password)?;
        self.vault.put(&server.id.0, &auth.access_token)?;
        self.store.upsert_server(server.clone())?;
        let summary = SessionSummary {
            server,
            user_id: auth.user_id,
            username: auth.username,
        };
        self.session = Some(summary.clone());
        Ok(summary)
    }

    /// Refreshes and caches top-level library views for the active session.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if API/store calls fail.
    pub fn refresh_libraries(&mut self) -> Result<Vec<LibraryView>, EngineError> {
        let session = self.session.as_ref().ok_or(EngineError::NotSignedIn)?;
        let token = self
            .vault
            .get(&session.server.id.0)?
            .ok_or(EngineError::NotSignedIn)?;
        let views = self
            .api
            .get_library_views(&session.server, &token, &session.user_id)?;
        self.store
            .save_library_views(&session.server.id, views.clone())?;
        Ok(views)
    }

    /// Refreshes and caches "Continue Watching" items for the active session.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if API/store calls fail.
    pub fn refresh_resume_items(&mut self, limit: usize) -> Result<Vec<MediaItem>, EngineError> {
        let session = self.session.as_ref().ok_or(EngineError::NotSignedIn)?;
        let token = self
            .vault
            .get(&session.server.id.0)?
            .ok_or(EngineError::NotSignedIn)?;
        let items = self
            .api
            .get_resume_items(&session.server, &token, &session.user_id, limit)?;
        self.store
            .save_resume_items(&session.server.id, items.clone())?;
        Ok(items)
    }

    /// Starts playback of a resolved [`PlaybackSource`].
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Player`] if the player backend rejects the source.
    pub fn play(&mut self, source: PlaybackSource) -> Result<PlaybackState, EngineError> {
        self.player.load(source)?;
        Ok(self.player.state())
    }

    /// Returns the current [`PlaybackState`] snapshot.
    pub fn playback_state(&self) -> PlaybackState {
        self.player.state()
    }
}

#[cfg(test)]
mod tests {
    use finsh_api::AuthResult;
    use finsh_core::{ItemId, LibraryKind, MediaKind, PlaybackStatus, UserId};
    use finsh_player::MockPlayer;
    use finsh_store::MemoryStore;
    use finsh_vault::MemoryVault;

    use super::*;

    struct StubApi;

    impl JellyfinClient for StubApi {
        fn authenticate_by_name(
            &self,
            _server: &ServerProfile,
            username: &str,
            _password: &str,
        ) -> Result<AuthResult, ApiError> {
            Ok(AuthResult {
                user_id: UserId("u-1".to_owned()),
                username: username.to_owned(),
                access_token: "secret-token".to_owned(),
            })
        }

        fn get_library_views(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _user_id: &UserId,
        ) -> Result<Vec<LibraryView>, ApiError> {
            Ok(vec![LibraryView {
                id: ItemId("lib-movies".to_owned()),
                name: "Movies".to_owned(),
                kind: LibraryKind::Movies,
            }])
        }

        fn get_resume_items(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _user_id: &UserId,
            _limit: usize,
        ) -> Result<Vec<MediaItem>, ApiError> {
            Ok(vec![MediaItem {
                id: ItemId("item-1".to_owned()),
                title: "Dune".to_owned(),
                subtitle: Some("2021".to_owned()),
                kind: MediaKind::Movie,
                year: Some(2021),
                runtime_ms: Some(9_300_000),
                resume_ms: 1_200_000,
                primary_image_tag: Some("tag1".to_owned()),
                backdrop_image_tag: None,
            }])
        }
    }

    #[test]
    fn sign_in_refreshes_libraries_and_starts_playback() {
        let mut engine = Engine::new(
            StubApi,
            MemoryStore::new(),
            MemoryVault::new(),
            MockPlayer::new(),
        );
        let server = ServerProfile::new("srv-1", "Home", "https://jf.local").expect("valid");

        let session = engine
            .sign_in(server, "alice", "pw")
            .expect("sign in succeeds");
        assert_eq!(session.username, "alice");

        let libs = engine.refresh_libraries().expect("libraries");
        assert_eq!(libs.len(), 1);
        assert_eq!(libs[0].name, "Movies");

        let resume = engine.refresh_resume_items(10).expect("resume items");
        assert_eq!(resume.len(), 1);

        let playback = engine
            .play(PlaybackSource {
                item_id: ItemId("item-1".to_owned()),
                stream_url: "https://jf.local/stream.m3u8".to_owned(),
                start_position_ms: 1_200_000,
                duration_ms: 9_300_000,
            })
            .expect("play succeeds");
        assert_eq!(playback.status, PlaybackStatus::Playing);
    }
}
