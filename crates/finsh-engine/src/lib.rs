//! Headless authoritative application engine for Finsh.

#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
use finsh_api::HttpJellyfinClient;
use finsh_api::{
    ApiError, JellyfinClient, backdrop_image_url, primary_image_url, subtitle_url,
    trickplay_tile_url,
};
use finsh_core::{
    AccountProfile, ClientIdentity, HomeHub, ItemDetail, ItemId, LibraryLatest, LibraryQuery,
    LibraryView, MediaItem, PagedResult, PlaybackPlan, PlaybackReport, PlaybackRequest,
    PlaybackState, PublicUser, QuickConnectState, ServerId, ServerInfo, ServerProfile,
    SessionSummary, UserId, account_vault_key,
};
use finsh_player::{MediaPlayer, MockPlayer, PlaybackSource, PlayerError};
#[cfg(not(target_arch = "wasm32"))]
use finsh_store::SqliteStore;
use finsh_store::{CacheStore, StoreError};
#[cfg(not(target_arch = "wasm32"))]
use finsh_vault::FileVault;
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

/// Lock-free Jellyfin URL builders that only need a [`ServerProfile`].
pub mod urls {
    use finsh_core::{ItemId, ServerProfile};

    /// Builds a primary poster image URL.
    pub fn primary_image_url(
        server: &ServerProfile,
        item_id: &ItemId,
        tag: Option<&str>,
        max_width: Option<u32>,
    ) -> String {
        finsh_api::primary_image_url(server, item_id, tag, max_width)
    }

    /// Builds a backdrop image URL.
    pub fn backdrop_image_url(
        server: &ServerProfile,
        item_id: &ItemId,
        tag: Option<&str>,
        max_width: Option<u32>,
    ) -> String {
        finsh_api::backdrop_image_url(server, item_id, tag, max_width)
    }

    /// Builds an external subtitle URL.
    pub fn subtitle_url(
        server: &ServerProfile,
        item_id: &ItemId,
        media_source_id: &str,
        stream_index: u32,
        format: &str,
    ) -> String {
        finsh_api::subtitle_url(server, item_id, media_source_id, stream_index, format)
    }

    /// Builds a trickplay sprite tile URL.
    pub fn trickplay_tile_url(
        server: &ServerProfile,
        item_id: &ItemId,
        width: u32,
        tile_index: u32,
    ) -> String {
        finsh_api::trickplay_tile_url(server, item_id, width, tile_index)
    }
}

/// Default native engine concrete type using `ureq`, SQLite WAL, and `0600` file vault.
#[cfg(not(target_arch = "wasm32"))]
pub type NativeEngine = Engine<HttpJellyfinClient, SqliteStore, FileVault, MockPlayer>;

/// Authoritative headless Finsh engine parameterized over backend traits.
#[derive(Debug)]
pub struct Engine<A, S, V, P> {
    api: A,
    store: S,
    vault: V,
    player: P,
    session: Option<SessionSummary>,
}

#[cfg(not(target_arch = "wasm32"))]
impl NativeEngine {
    /// Constructs a persistent native [`Engine`] rooted at `data_dir`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if SQLite or vault initialization fails.
    pub fn open_native(identity: ClientIdentity, data_dir: &Path) -> Result<Self, EngineError> {
        let store = SqliteStore::open(data_dir.join("cache.db"))?;
        let vault = FileVault::open(data_dir.join("vault.json"))?;
        let api = HttpJellyfinClient::new(identity);
        let mut engine = Self::new(api, store, vault, MockPlayer::new());
        drop(engine.restore_session());
        Ok(engine)
    }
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

    /// Lists all locally saved server profiles.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Store`] if reading from local cache fails.
    pub fn saved_servers(&self) -> Result<Vec<ServerProfile>, EngineError> {
        Ok(self.store.list_servers()?)
    }

    /// Probes a Jellyfin server's public metadata before sign-in.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Api`] if the server is unreachable or invalid.
    pub fn probe_server(&self, server: &ServerProfile) -> Result<ServerInfo, EngineError> {
        Ok(self.api.get_public_info(server)?)
    }

    /// Lists publicly visible user profiles on `server` (`GET /Users/Public`).
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Api`] if the server is unreachable or invalid.
    pub fn get_public_users(&self, server: &ServerProfile) -> Result<Vec<PublicUser>, EngineError> {
        Ok(self.api.get_public_users(server)?)
    }

    /// Lists all saved multi-server / multi-profile accounts.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Store`] if reading from local store fails.
    pub fn list_accounts(&self) -> Result<Vec<AccountProfile>, EngineError> {
        Ok(self.store.list_accounts()?)
    }

    /// Switches the active session to a previously saved account `(server_id, user_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::NotSignedIn`] if the account or its stored token is missing.
    pub fn switch_account(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
    ) -> Result<SessionSummary, EngineError> {
        let accounts = self.store.list_accounts()?;
        let account = accounts
            .into_iter()
            .find(|acc| acc.server.id == *server_id && acc.user_id == *user_id)
            .ok_or(EngineError::NotSignedIn)?;
        let summary = account.to_session_summary();
        let has_token = self.read_session_token(&summary)?.is_some();
        if !has_token {
            return Err(EngineError::NotSignedIn);
        }
        self.store.save_active_session(Some(&summary))?;
        self.session = Some(summary.clone());
        self.player.stop();
        Ok(summary)
    }

    /// Removes a saved account and its stored token; signs out if it was the active session.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if vault or store deletion fails.
    pub fn remove_account(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
    ) -> Result<(), EngineError> {
        let key = account_vault_key(server_id, user_id);
        self.vault.delete(&key)?;
        self.store.remove_account(server_id, user_id)?;
        if self
            .session
            .as_ref()
            .is_some_and(|s| s.server.id == *server_id && s.user_id == *user_id)
        {
            self.session = None;
            self.store.save_active_session(None)?;
            self.player.stop();
        }
        Ok(())
    }

    /// Restores the last persisted session from local store + vault, if a token is still present.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if reading from store or vault fails.
    pub fn restore_session(&mut self) -> Result<Option<SessionSummary>, EngineError> {
        let Some(summary) = self.store.load_active_session()? else {
            return Ok(None);
        };
        let has_token = self.read_session_token(&summary)?.is_some();
        if !has_token {
            self.store.save_active_session(None)?;
            return Ok(None);
        }
        self.session = Some(summary.clone());
        Ok(Some(summary))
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
        let summary = SessionSummary {
            server: server.clone(),
            user_id: auth.user_id,
            username: auth.username,
        };
        self.vault.put(&summary.vault_key(), &auth.access_token)?;
        self.store.upsert_server(server)?;
        self.store.upsert_account(AccountProfile {
            server: summary.server.clone(),
            user_id: summary.user_id.clone(),
            username: summary.username.clone(),
            avatar_tag: None,
        })?;
        self.store.save_active_session(Some(&summary))?;
        self.session = Some(summary.clone());
        Ok(summary)
    }

    /// Initiates a Quick Connect challenge on `server`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Api`] if Quick Connect is disabled or unreachable.
    pub fn initiate_quick_connect(
        &self,
        server: &ServerProfile,
    ) -> Result<QuickConnectState, EngineError> {
        Ok(self.api.initiate_quick_connect(server)?)
    }

    /// Polls a Quick Connect challenge by `secret`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Api`] if polling fails.
    pub fn poll_quick_connect(
        &self,
        server: &ServerProfile,
        secret: &str,
    ) -> Result<QuickConnectState, EngineError> {
        Ok(self.api.poll_quick_connect(server, secret)?)
    }

    /// Completes Quick Connect sign-in once the user has approved the code.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if token exchange or persistence fails.
    pub fn complete_quick_connect(
        &mut self,
        server: ServerProfile,
        secret: &str,
    ) -> Result<SessionSummary, EngineError> {
        let auth = self.api.authenticate_quick_connect(&server, secret)?;
        let summary = SessionSummary {
            server: server.clone(),
            user_id: auth.user_id,
            username: auth.username,
        };
        self.vault.put(&summary.vault_key(), &auth.access_token)?;
        self.store.upsert_server(server)?;
        self.store.upsert_account(AccountProfile {
            server: summary.server.clone(),
            user_id: summary.user_id.clone(),
            username: summary.username.clone(),
            avatar_tag: None,
        })?;
        self.store.save_active_session(Some(&summary))?;
        self.session = Some(summary.clone());
        Ok(summary)
    }

    /// Signs out of the active session and clears its stored access token.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if clearing token or session fails.
    pub fn sign_out(&mut self) -> Result<(), EngineError> {
        if let Some(session) = self.session.take() {
            self.vault.delete(&session.vault_key())?;
            self.vault.delete(&session.server.id.0)?;
            self.store
                .remove_account(&session.server.id, &session.user_id)?;
        }
        self.store.save_active_session(None)?;
        self.player.stop();
        Ok(())
    }

    /// Refreshes and caches top-level library views for the active session.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if API/store calls fail.
    pub fn refresh_libraries(&mut self) -> Result<Vec<LibraryView>, EngineError> {
        let (server, user_id, token) = self.active_credentials()?;
        let views = self.api.get_library_views(&server, &token, &user_id)?;
        self.store.save_library_views(&server.id, views.clone())?;
        Ok(views)
    }

    /// Refreshes and caches "Continue Watching" items for the active session.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if API/store calls fail.
    pub fn refresh_resume_items(&mut self, limit: usize) -> Result<Vec<MediaItem>, EngineError> {
        let (server, user_id, token) = self.active_credentials()?;
        let items = self
            .api
            .get_resume_items(&server, &token, &user_id, limit)?;
        self.store.save_resume_items(&server.id, items.clone())?;
        Ok(items)
    }

    /// Aggregates the Home hub rows (libraries, Continue Watching, Next Up, Recently Added).
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if API/store calls fail.
    pub fn load_home_hub(&mut self, row_limit: usize) -> Result<HomeHub, EngineError> {
        let (server, user_id, token) = self.active_credentials()?;
        let libraries = self.api.get_library_views(&server, &token, &user_id)?;
        let continue_watching = self
            .api
            .get_resume_items(&server, &token, &user_id, row_limit)?;
        let next_up = self.api.get_next_up(&server, &token, &user_id, row_limit)?;
        let recently_added = self
            .api
            .get_latest_items(&server, &token, &user_id, None, row_limit)?;
        let mut latest_by_library = Vec::new();
        for library in &libraries {
            if let Ok(items) =
                self.api
                    .get_latest_items(&server, &token, &user_id, Some(&library.id), row_limit)
                && !items.is_empty()
            {
                latest_by_library.push(LibraryLatest {
                    library: library.clone(),
                    items,
                });
            }
        }
        self.store
            .save_library_views(&server.id, libraries.clone())?;
        self.store
            .save_resume_items(&server.id, continue_watching.clone())?;
        Ok(HomeHub {
            libraries,
            continue_watching,
            next_up,
            recently_added,
            latest_by_library,
        })
    }

    /// Queries paginated library items or searches across libraries.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if the API request fails.
    pub fn query_items(&self, query: &LibraryQuery) -> Result<PagedResult<MediaItem>, EngineError> {
        let (server, user_id, token) = self.active_credentials()?;
        Ok(self.api.query_items(&server, &token, &user_id, query)?)
    }

    /// Fetches full details and stream tracks for a single media item.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if the API request fails.
    pub fn get_item_detail(&self, item_id: &ItemId) -> Result<ItemDetail, EngineError> {
        let (server, user_id, token) = self.active_credentials()?;
        Ok(self
            .api
            .get_item_detail(&server, &token, &user_id, item_id)?)
    }

    /// Lists seasons for a TV series.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if the API request fails.
    pub fn get_seasons(&self, series_id: &ItemId) -> Result<Vec<MediaItem>, EngineError> {
        let (server, user_id, token) = self.active_credentials()?;
        Ok(self.api.get_seasons(&server, &token, &user_id, series_id)?)
    }

    /// Lists episodes for a TV series (optionally scoped to `season_id`).
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if the API request fails.
    pub fn get_episodes(
        &self,
        series_id: &ItemId,
        season_id: Option<&ItemId>,
    ) -> Result<Vec<MediaItem>, EngineError> {
        let (server, user_id, token) = self.active_credentials()?;
        Ok(self
            .api
            .get_episodes(&server, &token, &user_id, series_id, season_id)?)
    }

    /// Negotiates a [`PlaybackPlan`] with Jellyfin `PlaybackInfo`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if negotiation fails.
    pub fn resolve_playback(&self, request: &PlaybackRequest) -> Result<PlaybackPlan, EngineError> {
        let (server, user_id, token) = self.active_credentials()?;
        Ok(self
            .api
            .resolve_playback(&server, &token, &user_id, request)?)
    }

    /// Reports playback start to Jellyfin.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or reporting fails.
    pub fn report_playback_start(&self, report: &PlaybackReport) -> Result<(), EngineError> {
        let (server, _user_id, token) = self.active_credentials()?;
        Ok(self.api.report_playback_start(&server, &token, report)?)
    }

    /// Reports playback progress to Jellyfin.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or reporting fails.
    pub fn report_playback_progress(&self, report: &PlaybackReport) -> Result<(), EngineError> {
        let (server, _user_id, token) = self.active_credentials()?;
        Ok(self.api.report_playback_progress(&server, &token, report)?)
    }

    /// Reports playback stop to Jellyfin.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or reporting fails.
    pub fn report_playback_stopped(&self, report: &PlaybackReport) -> Result<(), EngineError> {
        let (server, _user_id, token) = self.active_credentials()?;
        Ok(self.api.report_playback_stopped(&server, &token, report)?)
    }

    /// Builds a primary poster image URL for the active server.
    pub fn primary_image_url(
        &self,
        item_id: &ItemId,
        tag: Option<&str>,
        max_width: Option<u32>,
    ) -> Option<String> {
        let server = &self.session.as_ref()?.server;
        Some(primary_image_url(server, item_id, tag, max_width))
    }

    /// Builds a backdrop image URL for the active server.
    pub fn backdrop_image_url(
        &self,
        item_id: &ItemId,
        tag: Option<&str>,
        max_width: Option<u32>,
    ) -> Option<String> {
        let server = &self.session.as_ref()?.server;
        Some(backdrop_image_url(server, item_id, tag, max_width))
    }

    /// Builds an external subtitle URL for the active server.
    pub fn subtitle_url(
        &self,
        item_id: &ItemId,
        media_source_id: &str,
        stream_index: u32,
        format: &str,
    ) -> Option<String> {
        let server = &self.session.as_ref()?.server;
        Some(subtitle_url(
            server,
            item_id,
            media_source_id,
            stream_index,
            format,
        ))
    }

    /// Builds a trickplay sprite tile URL for the active server.
    pub fn trickplay_tile_url(
        &self,
        item_id: &ItemId,
        width: u32,
        tile_index: u32,
    ) -> Option<String> {
        let server = &self.session.as_ref()?.server;
        Some(trickplay_tile_url(server, item_id, width, tile_index))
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

    fn read_session_token(&self, session: &SessionSummary) -> Result<Option<String>, EngineError> {
        if let Some(tok) = self.vault.get(&session.vault_key())?
            && !tok.is_empty()
        {
            return Ok(Some(tok));
        }
        if let Some(legacy) = self.vault.get(&session.server.id.0)?
            && !legacy.is_empty()
        {
            return Ok(Some(legacy));
        }
        Ok(None)
    }

    fn active_credentials(&self) -> Result<(ServerProfile, UserId, String), EngineError> {
        let session = self.session.as_ref().ok_or(EngineError::NotSignedIn)?;
        let token = self
            .read_session_token(session)?
            .ok_or(EngineError::NotSignedIn)?;
        Ok((session.server.clone(), session.user_id.clone(), token))
    }
}

#[cfg(test)]
mod tests {
    use finsh_api::AuthResult;
    use finsh_core::{LibraryKind, MediaKind, PlaybackStatus, ServerId, UserId};
    use finsh_player::MockPlayer;
    use finsh_store::MemoryStore;
    use finsh_vault::MemoryVault;

    use super::*;

    struct StubApi;

    impl JellyfinClient for StubApi {
        fn get_public_info(&self, server: &ServerProfile) -> Result<ServerInfo, ApiError> {
            Ok(ServerInfo {
                id: server.id.clone(),
                name: server.name.clone(),
                version: "10.10.3".to_owned(),
                quick_connect_enabled: true,
            })
        }

        fn get_public_users(&self, _server: &ServerProfile) -> Result<Vec<PublicUser>, ApiError> {
            Ok(vec![PublicUser {
                id: UserId("u-1".to_owned()),
                name: "alice".to_owned(),
                primary_image_tag: None,
                has_password: true,
            }])
        }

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

        fn initiate_quick_connect(
            &self,
            _server: &ServerProfile,
        ) -> Result<QuickConnectState, ApiError> {
            Ok(QuickConnectState {
                secret: "qc-sec".to_owned(),
                code: "482913".to_owned(),
                authenticated: false,
            })
        }

        fn poll_quick_connect(
            &self,
            _server: &ServerProfile,
            secret: &str,
        ) -> Result<QuickConnectState, ApiError> {
            Ok(QuickConnectState {
                secret: secret.to_owned(),
                code: "482913".to_owned(),
                authenticated: true,
            })
        }

        fn authenticate_quick_connect(
            &self,
            _server: &ServerProfile,
            _secret: &str,
        ) -> Result<AuthResult, ApiError> {
            Ok(AuthResult {
                user_id: UserId("u-qc".to_owned()),
                username: "bob".to_owned(),
                access_token: "qc-token".to_owned(),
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
            Ok(vec![sample_movie()])
        }

        fn get_next_up(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _user_id: &UserId,
            _limit: usize,
        ) -> Result<Vec<MediaItem>, ApiError> {
            Ok(vec![])
        }

        fn get_latest_items(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _user_id: &UserId,
            _parent_id: Option<&ItemId>,
            _limit: usize,
        ) -> Result<Vec<MediaItem>, ApiError> {
            Ok(vec![sample_movie()])
        }

        fn query_items(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _user_id: &UserId,
            query: &LibraryQuery,
        ) -> Result<PagedResult<MediaItem>, ApiError> {
            Ok(PagedResult {
                items: vec![sample_movie()],
                total_count: 1,
                start_index: query.start_index,
            })
        }

        fn get_item_detail(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _user_id: &UserId,
            _item_id: &ItemId,
        ) -> Result<ItemDetail, ApiError> {
            Ok(ItemDetail {
                item: sample_movie(),
                overview: Some("Desert planet.".to_owned()),
                tagline: None,
                official_rating: Some("PG-13".to_owned()),
                community_rating: Some(8.1),
                critic_rating: Some(88),
                genres: vec!["Sci-Fi".to_owned()],
                studios: vec!["Legendary Pictures".to_owned()],
                people: vec![],
                audio_tracks: vec![],
                subtitle_tracks: vec![],
                chapters: vec![],
                provider_ids: std::collections::BTreeMap::new(),
            })
        }

        fn get_seasons(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _user_id: &UserId,
            _series_id: &ItemId,
        ) -> Result<Vec<MediaItem>, ApiError> {
            Ok(vec![])
        }

        fn get_episodes(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _user_id: &UserId,
            _series_id: &ItemId,
            _season_id: Option<&ItemId>,
        ) -> Result<Vec<MediaItem>, ApiError> {
            Ok(vec![])
        }

        fn resolve_playback(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _user_id: &UserId,
            request: &PlaybackRequest,
        ) -> Result<PlaybackPlan, ApiError> {
            Ok(PlaybackPlan {
                item_id: request.item_id.clone(),
                play_session_id: "ps-test".to_owned(),
                media_source_id: "ms-test".to_owned(),
                play_method: finsh_core::PlayMethod::DirectPlay,
                stream_url: "https://jf.local/stream.mp4".to_owned(),
                duration_ms: 9_300_000,
                audio_tracks: vec![],
                subtitle_tracks: vec![],
                chapters: vec![],
            })
        }

        fn report_playback_start(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _report: &PlaybackReport,
        ) -> Result<(), ApiError> {
            Ok(())
        }

        fn report_playback_progress(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _report: &PlaybackReport,
        ) -> Result<(), ApiError> {
            Ok(())
        }

        fn report_playback_stopped(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _report: &PlaybackReport,
        ) -> Result<(), ApiError> {
            Ok(())
        }
    }

    fn sample_movie() -> MediaItem {
        MediaItem {
            id: ItemId("item-1".to_owned()),
            title: "Dune".to_owned(),
            subtitle: Some("2021".to_owned()),
            kind: MediaKind::Movie,
            year: Some(2021),
            runtime_ms: Some(9_300_000),
            resume_ms: 1_200_000,
            played: false,
            unplayed_count: None,
            season_number: None,
            episode_number: None,
            series_id: None,
            overview: None,
            primary_image_tag: Some("tag1".to_owned()),
            backdrop_image_tag: None,
        }
    }

    #[test]
    fn sign_in_loads_home_hub_and_starts_playback() {
        let mut engine = Engine::new(
            StubApi,
            MemoryStore::new(),
            MemoryVault::new(),
            MockPlayer::new(),
        );
        let server = ServerProfile::new("srv-1", "Home", "https://jf.local").expect("valid");

        let info = engine.probe_server(&server).expect("probe");
        assert_eq!(info.id, ServerId("srv-1".to_owned()));
        assert!(info.quick_connect_enabled);

        let session = engine
            .sign_in(server, "alice", "pw")
            .expect("sign in succeeds");
        assert_eq!(session.username, "alice");

        let hub = engine.load_home_hub(12).expect("home hub");
        assert_eq!(hub.libraries.len(), 1);
        assert_eq!(hub.continue_watching.len(), 1);
        assert_eq!(hub.recently_added.len(), 1);

        let page = engine.query_items(&LibraryQuery::default()).expect("query");
        assert_eq!(page.total_count, 1);

        let detail = engine
            .get_item_detail(&ItemId("item-1".to_owned()))
            .expect("detail");
        assert_eq!(detail.overview.as_deref(), Some("Desert planet."));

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

    #[test]
    fn quick_connect_flow_establishes_session_and_signs_out() {
        let mut engine = Engine::new(
            StubApi,
            MemoryStore::new(),
            MemoryVault::new(),
            MockPlayer::new(),
        );
        let server = ServerProfile::new("srv-2", "Remote", "https://jf.remote").expect("valid");

        let challenge = engine.initiate_quick_connect(&server).expect("initiate");
        assert_eq!(challenge.code, "482913");

        let polled = engine
            .poll_quick_connect(&server, &challenge.secret)
            .expect("poll");
        assert!(polled.authenticated);

        let session = engine
            .complete_quick_connect(server, &challenge.secret)
            .expect("complete");
        assert_eq!(session.username, "bob");

        engine.sign_out().expect("sign out");
        assert!(engine.session().is_none());
    }
}
