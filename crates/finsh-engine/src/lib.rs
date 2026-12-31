//! Headless authoritative application engine for Finsh.

#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(not(target_arch = "wasm32"))]
pub use finsh_api::HttpJellyfinClient;
use finsh_api::{
    ApiError, backdrop_image_url, primary_image_url, subtitle_url, trickplay_tile_url,
};
pub use finsh_api::{AuthResult, JellyfinClient};
#[cfg(not(target_arch = "wasm32"))]
use finsh_core::encode_vault_key_segment;
use finsh_core::{
    AccountProfile, AdminCapabilities, AdminDashboard, AdminDevice, AdminLogFile, AdminUser,
    AdminUserPolicyUpdate, CacheStats, CachedUserDataPatch, ClientIdentity, ExternalRatings,
    FavoriteMark, HomeHub, ItemDetail, ItemId, LibraryLatest, LibraryQuery, LibraryView, MediaItem,
    MediaKind, MediaSegment, PagedResult, PlaybackPlan, PlaybackReport, PlaybackRequest,
    PlaybackState, PlayedMark, PublicUser, QuickConnectState, RatingsStatus, SeerrAccountStatus,
    SeerrItem, SeerrMediaType, SeerrRequest, SeerrSeason, ServerId, ServerInfo, ServerProfile,
    SessionSummary, UserId, account_vault_key,
};
use finsh_player::{MediaPlayer, MockPlayer, PlaybackSource, PlayerError};
#[cfg(not(target_arch = "wasm32"))]
pub use finsh_ratings::HttpRatingsClient;
#[cfg(not(target_arch = "wasm32"))]
use finsh_ratings::RatingsConfig;
use finsh_ratings::RatingsError;
#[cfg(not(target_arch = "wasm32"))]
use finsh_seerr::SeerrConfig;
use finsh_seerr::SeerrError;
#[cfg(not(target_arch = "wasm32"))]
pub use finsh_seerr::{DiscoverKind as SeerrDiscoverKind, HttpSeerrClient, PlexPin};
#[cfg(not(target_arch = "wasm32"))]
use finsh_store::SqliteStore;
use finsh_store::{CacheStore, DEFAULT_IMAGE_CACHE_MAX_BYTES, StoreError};
#[cfg(not(target_arch = "wasm32"))]
use finsh_vault::EncryptedVault;
use finsh_vault::{SecretVault, VaultError};
use thiserror::Error;

#[cfg(not(target_arch = "wasm32"))]
const SEERR_VAULT_KEY: &str = "__finsh_seerr_config__";
#[cfg(not(target_arch = "wasm32"))]
const RATINGS_VAULT_KEY: &str = "__finsh_ratings_config__";

#[cfg(not(target_arch = "wasm32"))]
const HOME_HUB_MAX_LIBRARY_WORKERS: usize = 8;

#[cfg(not(target_arch = "wasm32"))]
fn seerr_account_vault_key(server_id: &ServerId, user_id: &UserId) -> String {
    format!(
        "seerr:{}:{}",
        encode_vault_key_segment(&server_id.0),
        encode_vault_key_segment(&user_id.0),
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn ratings_account_vault_key(server_id: &ServerId, user_id: &UserId) -> String {
    format!(
        "ratings:{}:{}",
        encode_vault_key_segment(&server_id.0),
        encode_vault_key_segment(&user_id.0),
    )
}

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
    /// Seerr integration error.
    #[error(transparent)]
    Seerr(#[from] SeerrError),
    /// External ratings error.
    #[error(transparent)]
    Ratings(#[from] RatingsError),
    /// Seerr is not configured yet.
    #[error("seerr is not configured")]
    SeerrNotConfigured,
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
        api_key: Option<&str>,
    ) -> String {
        finsh_api::subtitle_url(
            server,
            item_id,
            media_source_id,
            stream_index,
            format,
            api_key,
        )
    }

    /// Builds a universal audio stream URL.
    pub fn audio_stream_url(
        server: &ServerProfile,
        item_id: &ItemId,
        api_key: Option<&str>,
    ) -> String {
        finsh_api::audio_stream_url(server, item_id, api_key)
    }

    /// Builds a trickplay sprite tile URL.
    pub fn trickplay_tile_url(
        server: &ServerProfile,
        item_id: &ItemId,
        media_source_id: Option<&str>,
        width: u32,
        tile_index: u32,
        api_key: Option<&str>,
    ) -> String {
        finsh_api::trickplay_tile_url(server, item_id, media_source_id, width, tile_index, api_key)
    }
}

/// Default native engine concrete type using `ureq`, SQLite WAL, and the XChaCha20-Poly1305 vault.
#[cfg(not(target_arch = "wasm32"))]
pub type NativeEngine = Engine<HttpJellyfinClient, SqliteStore, EncryptedVault, MockPlayer>;

/// Authoritative headless Finsh engine parameterized over backend traits.
#[derive(Debug)]
pub struct Engine<A, S, V, P> {
    api: A,
    store: S,
    vault: V,
    player: P,
    session: Option<SessionSummary>,
    cache_epoch: u64,
    #[cfg(not(target_arch = "wasm32"))]
    seerr: Option<HttpSeerrClient>,
    #[cfg(not(target_arch = "wasm32"))]
    ratings: HttpRatingsClient,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, PartialEq, Eq)]
enum NativeKeyMode {
    Default,
    FileOnly,
}

#[cfg(not(target_arch = "wasm32"))]
impl NativeEngine {
    /// Constructs a persistent native [`Engine`] rooted at `data_dir`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if SQLite or vault initialization fails.
    pub fn open_native(identity: ClientIdentity, data_dir: &Path) -> Result<Self, EngineError> {
        Self::open_native_inner(identity, data_dir, data_dir, NativeKeyMode::Default)
    }

    /// Constructs a persistent native [`Engine`] with secrets/SQLite in `data_dir` and
    /// OS-evictable artwork files in `cache_dir/images`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if SQLite or vault initialization fails.
    pub fn open_native_with_dirs(
        identity: ClientIdentity,
        data_dir: &Path,
        cache_dir: &Path,
    ) -> Result<Self, EngineError> {
        Self::open_native_inner(identity, data_dir, cache_dir, NativeKeyMode::Default)
    }

    /// Constructs a persistent native [`Engine`] rooted at `data_dir` using a file-backed master
    /// key (`vault.key`) instead of the OS keyring.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if SQLite, vault initialization, migration, or session restore fails.
    pub fn open_native_with_file_key(
        identity: ClientIdentity,
        data_dir: &Path,
    ) -> Result<Self, EngineError> {
        Self::open_native_inner(identity, data_dir, data_dir, NativeKeyMode::FileOnly)
    }

    fn open_native_inner(
        identity: ClientIdentity,
        data_dir: &Path,
        cache_dir: &Path,
        key_mode: NativeKeyMode,
    ) -> Result<Self, EngineError> {
        let store =
            SqliteStore::open_with_image_dir(data_dir.join("cache.db"), cache_dir.join("images"))?;
        let vault_path = data_dir.join("vault.enc");
        let mut vault = match key_mode {
            NativeKeyMode::Default => EncryptedVault::open(vault_path)?,
            NativeKeyMode::FileOnly => EncryptedVault::open_with_file_key(vault_path)?,
        };
        vault.migrate_legacy_json(&data_dir.join("vault.json"))?;
        let api = HttpJellyfinClient::new(identity);
        let mut engine = Self::new(api, store, vault, MockPlayer::new());
        engine.restore_session()?;
        engine.restore_integrations();
        Ok(engine)
    }

    /// Returns a cloned [`HttpJellyfinClient`] sharing the underlying `ureq` connection pool.
    pub fn clone_http_client(&self) -> HttpJellyfinClient {
        self.api.clone()
    }
}

/// Fills missing server `id`/`name` fields by probing `GET /System/Info/Public`.
pub fn resolve_server_profile_with_api<A: JellyfinClient>(
    api: &A,
    mut server: ServerProfile,
) -> ServerProfile {
    let needs_id = server.id.0.is_empty() || server.id.0 == "active";
    let needs_name = server.name.is_empty() || server.name == "Server";
    if (needs_id || needs_name)
        && let Ok(info) = api.get_public_info(&server)
    {
        if needs_id && !info.id.0.is_empty() {
            server.id = info.id;
        }
        if needs_name && !info.name.is_empty() {
            server.name = info.name;
        }
    }
    server
}

/// Fetches the Home hub rows concurrently using scoped threads.
///
/// # Errors
///
/// Returns [`EngineError`] if any required Jellyfin request fails or a worker thread panics.
#[cfg(not(target_arch = "wasm32"))]
pub fn fetch_home_hub<A: JellyfinClient + Sync>(
    api: &A,
    server: &ServerProfile,
    user_id: &UserId,
    token: &str,
    row_limit: usize,
) -> Result<HomeHub, EngineError> {
    let libraries = api.get_library_views(server, token, user_id)?;
    let next_idx = AtomicUsize::new(0);
    let (continue_watching, next_up, recently_added, latest_by_library) =
        std::thread::scope(|s| {
            let cw_handle = s.spawn(|| api.get_resume_items(server, token, user_id, row_limit));
            let nu_handle = s.spawn(|| api.get_next_up(server, token, user_id, row_limit));
            let ra_handle =
                s.spawn(|| api.get_latest_items(server, token, user_id, None, row_limit));
            let worker_count = libraries.len().min(HOME_HUB_MAX_LIBRARY_WORKERS);
            let lib_handles: Vec<_> = (0..worker_count)
                .map(|_| {
                    let libraries = &libraries;
                    let next_idx = &next_idx;
                    s.spawn(move || {
                        let mut local = Vec::new();
                        loop {
                            let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                            let Some(library) = libraries.get(idx) else {
                                break;
                            };
                            if let Ok(items) = api.get_latest_items(
                                server,
                                token,
                                user_id,
                                Some(&library.id),
                                row_limit,
                            ) && !items.is_empty()
                            {
                                local.push((
                                    idx,
                                    LibraryLatest {
                                        library: library.clone(),
                                        items,
                                    },
                                ));
                            }
                        }
                        local
                    })
                })
                .collect();

            let cw = cw_handle.join().map_err(|_panic| {
                EngineError::Api(ApiError::Network("home hub task panicked".to_owned()))
            })??;
            let nu = nu_handle.join().map_err(|_panic| {
                EngineError::Api(ApiError::Network("home hub task panicked".to_owned()))
            })??;
            let ra = ra_handle.join().map_err(|_panic| {
                EngineError::Api(ApiError::Network("home hub task panicked".to_owned()))
            })??;
            let mut indexed_latest: Vec<(usize, LibraryLatest)> = Vec::new();
            for handle in lib_handles {
                if let Ok(batch) = handle.join() {
                    indexed_latest.extend(batch);
                }
            }
            indexed_latest.sort_by_key(|(idx, _)| *idx);
            let latest: Vec<LibraryLatest> =
                indexed_latest.into_iter().map(|(_, entry)| entry).collect();

            Ok::<_, EngineError>((cw, nu, ra, latest))
        })?;

    Ok(HomeHub {
        libraries,
        continue_watching,
        next_up,
        recently_added,
        latest_by_library,
    })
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
            cache_epoch: 0,
            #[cfg(not(target_arch = "wasm32"))]
            seerr: None,
            #[cfg(not(target_arch = "wasm32"))]
            ratings: HttpRatingsClient::new(RatingsConfig::default()),
        }
    }

    /// Returns the currently active authenticated session, if any.
    pub fn session(&self) -> Option<&SessionSummary> {
        self.session.as_ref()
    }

    /// Monotonic counter bumped on cache clears and optimistic user-data writes
    /// so delayed background page-cache writes can skip stale snapshots.
    pub const fn cache_epoch(&self) -> u64 {
        self.cache_epoch
    }

    /// Returns the active session's Jellyfin access token from the vault, if signed in.
    pub fn active_access_token(&self) -> Option<String> {
        let session = self.session.as_ref()?;
        self.read_session_token(session).ok().flatten()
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
        #[cfg(not(target_arch = "wasm32"))]
        self.restore_integrations();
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
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.vault
                .delete(&seerr_account_vault_key(server_id, user_id))?;
            self.vault
                .delete(&ratings_account_vault_key(server_id, user_id))?;
        }
        self.store.clear_account_cache(server_id, user_id)?;
        self.store.remove_account(server_id, user_id)?;
        if self
            .session
            .as_ref()
            .is_some_and(|s| s.server.id == *server_id && s.user_id == *user_id)
        {
            self.store.save_active_session(None)?;
            self.session = None;
            self.player.stop();
            #[cfg(not(target_arch = "wasm32"))]
            self.clear_integrations_in_memory();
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
        #[cfg(not(target_arch = "wasm32"))]
        self.restore_integrations();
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
        let server = self.resolve_server_profile(server);
        let auth = self.api.authenticate_by_name(&server, username, password)?;
        self.finish_sign_in(server, auth)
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
        let server = self.resolve_server_profile(server);
        let auth = self.api.authenticate_quick_connect(&server, secret)?;
        self.finish_sign_in(server, auth)
    }

    /// Signs out of the active session and clears its stored access token and integration secrets.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if clearing token or session fails.
    pub fn sign_out(&mut self) -> Result<(), EngineError> {
        if let Some(session) = self.session.clone() {
            self.vault.delete(&session.vault_key())?;
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.vault.delete(&seerr_account_vault_key(
                    &session.server.id,
                    &session.user_id,
                ))?;
                self.vault.delete(&ratings_account_vault_key(
                    &session.server.id,
                    &session.user_id,
                ))?;
            }
            self.store
                .remove_account(&session.server.id, &session.user_id)?;
        }
        self.store.save_active_session(None)?;
        self.session = None;
        #[cfg(not(target_arch = "wasm32"))]
        self.clear_integrations_in_memory();
        self.player.stop();
        Ok(())
    }

    fn resolve_server_profile(&self, server: ServerProfile) -> ServerProfile {
        resolve_server_profile_with_api(&self.api, server)
    }

    /// Commits an already-authenticated session to the vault, store, and active engine state.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if persistence fails.
    pub fn finish_sign_in(
        &mut self,
        server: ServerProfile,
        auth: AuthResult,
    ) -> Result<SessionSummary, EngineError> {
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
            avatar_tag: auth.primary_image_tag,
        })?;
        self.store.save_active_session(Some(&summary))?;
        self.session = Some(summary.clone());
        self.player.stop();
        #[cfg(not(target_arch = "wasm32"))]
        self.restore_integrations();
        Ok(summary)
    }

    /// Refreshes and caches top-level library views for the active session.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if API/store calls fail.
    pub fn refresh_libraries(&mut self) -> Result<Vec<LibraryView>, EngineError> {
        let (server, user_id, token) = self.active_credentials()?;
        let views = self.api.get_library_views(&server, &token, &user_id)?;
        self.store
            .save_library_views(&server.id, &user_id, &views)?;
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
        self.store.save_resume_items(&server.id, &user_id, &items)?;
        Ok(items)
    }

    /// Persists the full Home hub cache if the active session still matches `(server_id, user_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Store`] if persistence fails.
    pub fn save_home_hub_cache(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        hub: &HomeHub,
    ) -> Result<(), EngineError> {
        let matches = self
            .session
            .as_ref()
            .is_some_and(|s| s.server.id == *server_id && s.user_id == *user_id);
        if matches {
            self.store.save_home_hub(server_id, user_id, hub)?;
        }
        Ok(())
    }

    /// Loads the cached [`HomeHub`] for the active session without hitting the network.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::NotSignedIn`] or [`EngineError::Store`] on failure.
    pub fn load_cached_home_hub(&self) -> Result<Option<HomeHub>, EngineError> {
        let session = self.session.as_ref().ok_or(EngineError::NotSignedIn)?;
        Ok(self
            .store
            .load_home_hub(&session.server.id, &session.user_id)?)
    }

    /// Persists a fetched [`ItemDetail`] if the active session still matches `(server_id, user_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Store`] if persistence fails.
    pub fn save_item_detail_cache(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        detail: &ItemDetail,
    ) -> Result<(), EngineError> {
        let matches = self
            .session
            .as_ref()
            .is_some_and(|s| s.server.id == *server_id && s.user_id == *user_id);
        if matches {
            self.store.save_item_detail(server_id, user_id, detail)?;
        }
        Ok(())
    }

    /// Loads a cached [`ItemDetail`] for the active session without hitting the network.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::NotSignedIn`] or [`EngineError::Store`] on failure.
    pub fn load_cached_item_detail(
        &self,
        item_id: &ItemId,
    ) -> Result<Option<ItemDetail>, EngineError> {
        let session = self.session.as_ref().ok_or(EngineError::NotSignedIn)?;
        Ok(self
            .store
            .load_item_detail(&session.server.id, &session.user_id, item_id)?)
    }

    /// Persists a batch of [`MediaItem`] cards into the local item & FTS5 search cache.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Store`] if persistence fails.
    pub fn save_media_items_cache(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        items: &[MediaItem],
    ) -> Result<(), EngineError> {
        let matches = self
            .session
            .as_ref()
            .is_some_and(|s| s.server.id == *server_id && s.user_id == *user_id);
        if matches {
            self.store.save_media_items(server_id, user_id, items)?;
        }
        Ok(())
    }

    /// Persists an ordered child list (`"seasons"`, `"episodes"`, `"similar"`) into the local cache.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Store`] if persistence fails.
    pub fn save_children_cache(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        kind: &str,
        parent_id: &str,
        items: &[MediaItem],
    ) -> Result<(), EngineError> {
        let matches = self
            .session
            .as_ref()
            .is_some_and(|s| s.server.id == *server_id && s.user_id == *user_id);
        if matches {
            self.store
                .save_children(server_id, user_id, kind, parent_id, items)?;
        }
        Ok(())
    }

    /// Loads a cached child list (`"seasons"`, `"episodes"`, `"similar"`) for the active session.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::NotSignedIn`] or [`EngineError::Store`] on failure.
    pub fn load_cached_children(
        &self,
        kind: &str,
        parent_id: &str,
    ) -> Result<Option<Vec<MediaItem>>, EngineError> {
        let session = self.session.as_ref().ok_or(EngineError::NotSignedIn)?;
        Ok(self
            .store
            .load_children(&session.server.id, &session.user_id, kind, parent_id)?)
    }

    /// Searches cached [`MediaItem`] records locally using FTS5 for the active session.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::NotSignedIn`] or [`EngineError::Store`] on failure.
    pub fn search_cached_items(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<MediaItem>, EngineError> {
        let session = self.session.as_ref().ok_or(EngineError::NotSignedIn)?;
        Ok(self
            .store
            .search_cached_items(&session.server.id, &session.user_id, query, limit)?)
    }

    /// Applies an optimistic user-data update (`played`, `is_favorite`, `resume_ms`) to cached items.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Store`] if persistence fails.
    pub fn update_cached_user_data(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        item_id: &ItemId,
        patch: CachedUserDataPatch,
    ) -> Result<(), EngineError> {
        let matches = self
            .session
            .as_ref()
            .is_some_and(|s| s.server.id == *server_id && s.user_id == *user_id);
        if matches {
            self.cache_epoch = self.cache_epoch.wrapping_add(1);
            self.store
                .update_cached_user_data(server_id, user_id, item_id, patch)?;
        }
        Ok(())
    }

    /// Returns aggregate counts and disk usage for the local cache.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Store`] if reading fails.
    pub fn cache_stats(&self) -> Result<CacheStats, EngineError> {
        Ok(self.store.cache_stats()?)
    }

    /// Persists a cached JSON payload scoped to `(server_id, user_id)` if the active session matches.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Store`] if persistence fails.
    pub fn save_account_json_cache(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        bucket: &str,
        payload_json: &str,
    ) -> Result<(), EngineError> {
        let matches = self
            .session
            .as_ref()
            .is_some_and(|s| s.server.id == *server_id && s.user_id == *user_id);
        if matches {
            let scope = account_vault_key(server_id, user_id);
            self.store.save_scoped_json(&scope, bucket, payload_json)?;
        }
        Ok(())
    }

    /// Loads a cached JSON payload scoped to the active session, honoring an optional TTL in seconds.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::NotSignedIn`] or [`EngineError::Store`] on failure.
    pub fn load_account_json_cache(
        &self,
        bucket: &str,
        max_age_secs: Option<u64>,
    ) -> Result<Option<String>, EngineError> {
        let session = self.session.as_ref().ok_or(EngineError::NotSignedIn)?;
        let scope = account_vault_key(&session.server.id, &session.user_id);
        Ok(self.store.load_scoped_json(&scope, bucket, max_age_secs)?)
    }

    /// Persists a global (server-independent) cached JSON payload under `(scope, bucket)`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Store`] if persistence fails.
    pub fn save_global_json_cache(
        &mut self,
        scope: &str,
        bucket: &str,
        payload_json: &str,
    ) -> Result<(), EngineError> {
        Ok(self.store.save_scoped_json(scope, bucket, payload_json)?)
    }

    /// Loads a global (server-independent) cached JSON payload under `(scope, bucket)`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Store`] on failure.
    pub fn load_global_json_cache(
        &self,
        scope: &str,
        bucket: &str,
        max_age_secs: Option<u64>,
    ) -> Result<Option<String>, EngineError> {
        Ok(self.store.load_scoped_json(scope, bucket, max_age_secs)?)
    }

    /// Clears all cached metadata and artwork files while keeping saved accounts and sessions.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Store`] if deletion fails.
    pub fn clear_cache(&mut self) -> Result<(), EngineError> {
        self.cache_epoch = self.cache_epoch.wrapping_add(1);
        Ok(self.store.clear_all_caches()?)
    }

    /// Looks up a cached artwork file by `cache_key`, returning a `file://` URI if present on disk.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Store`] if reading fails.
    pub fn lookup_image_uri(&mut self, cache_key: &str) -> Result<Option<String>, EngineError> {
        Ok(self.store.lookup_image_uri(cache_key)?)
    }

    /// Persists downloaded artwork `bytes` under `cache_key` with LRU eviction.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Store`] if persistence fails.
    pub fn save_image_bytes(
        &mut self,
        cache_key: &str,
        ext: &str,
        bytes: &[u8],
    ) -> Result<Option<String>, EngineError> {
        Ok(self
            .store
            .save_image_bytes(cache_key, ext, bytes, DEFAULT_IMAGE_CACHE_MAX_BYTES)?)
    }

    /// Aggregates the Home hub rows (libraries, Continue Watching, Next Up, Recently Added).
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if API/store calls fail.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_home_hub(&mut self, row_limit: usize) -> Result<HomeHub, EngineError>
    where
        A: Sync,
    {
        let (server, user_id, token) = self.active_credentials()?;
        let hub = fetch_home_hub(&self.api, &server, &user_id, &token, row_limit)?;
        self.store.save_home_hub(&server.id, &user_id, &hub)?;
        Ok(hub)
    }

    /// Aggregates the Home hub rows (libraries, Continue Watching, Next Up, Recently Added).
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if API/store calls fail.
    #[cfg(target_arch = "wasm32")]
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
        let hub = HomeHub {
            libraries,
            continue_watching,
            next_up,
            recently_added,
            latest_by_library,
        };
        self.store.save_home_hub(&server.id, &user_id, &hub)?;
        Ok(hub)
    }

    /// Queries paginated library items or searches across libraries.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if the API request fails.
    pub fn query_items(&self, query: &LibraryQuery) -> Result<PagedResult<MediaItem>, EngineError> {
        self.with_credentials(|api, server, token, user_id| {
            api.query_items(server, token, user_id, query)
        })
    }

    /// Fetches full details and stream tracks for a single media item.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if the API request fails.
    pub fn get_item_detail(&self, item_id: &ItemId) -> Result<ItemDetail, EngineError> {
        self.with_credentials(|api, server, token, user_id| {
            api.get_item_detail(server, token, user_id, item_id)
        })
    }

    /// Lists seasons for a TV series.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if the API request fails.
    pub fn get_seasons(&self, series_id: &ItemId) -> Result<Vec<MediaItem>, EngineError> {
        self.with_credentials(|api, server, token, user_id| {
            api.get_seasons(server, token, user_id, series_id)
        })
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
        self.with_credentials(|api, server, token, user_id| {
            api.get_episodes(server, token, user_id, series_id, season_id)
        })
    }

    /// Negotiates a [`PlaybackPlan`] with Jellyfin `PlaybackInfo`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or if negotiation fails.
    pub fn resolve_playback(&self, request: &PlaybackRequest) -> Result<PlaybackPlan, EngineError> {
        self.with_credentials(|api, server, token, user_id| {
            api.resolve_playback(server, token, user_id, request)
        })
    }

    /// Reports playback start to Jellyfin.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or reporting fails.
    pub fn report_playback_start(&self, report: &PlaybackReport) -> Result<(), EngineError> {
        self.with_server_token(|api, server, token| {
            api.report_playback_start(server, token, report)
        })
    }

    /// Reports playback progress to Jellyfin.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or reporting fails.
    pub fn report_playback_progress(&self, report: &PlaybackReport) -> Result<(), EngineError> {
        self.with_server_token(|api, server, token| {
            api.report_playback_progress(server, token, report)
        })
    }

    /// Reports playback stop to Jellyfin.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or reporting fails.
    pub fn report_playback_stopped(&self, report: &PlaybackReport) -> Result<(), EngineError> {
        self.with_server_token(|api, server, token| {
            api.report_playback_stopped(server, token, report)
        })
    }

    /// Marks an item played or unplayed.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn set_played(&self, item_id: &ItemId, mark: PlayedMark) -> Result<(), EngineError> {
        self.with_credentials(|api, server, token, user_id| {
            api.set_played(server, token, user_id, item_id, mark)
        })
    }

    /// Marks an item favorite or unfavorite.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn set_favorite(&self, item_id: &ItemId, mark: FavoriteMark) -> Result<(), EngineError> {
        self.with_credentials(|api, server, token, user_id| {
            api.set_favorite(server, token, user_id, item_id, mark)
        })
    }

    /// Lists similar items ("More Like This") for `item_id`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn get_similar_items(
        &self,
        item_id: &ItemId,
        limit: usize,
    ) -> Result<Vec<MediaItem>, EngineError> {
        self.with_credentials(|api, server, token, user_id| {
            api.get_similar_items(server, token, user_id, item_id, limit)
        })
    }

    /// Lists movies and series featuring `person_id`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn get_person_items(
        &self,
        person_id: &ItemId,
        limit: usize,
    ) -> Result<Vec<MediaItem>, EngineError> {
        self.with_credentials(|api, server, token, user_id| {
            api.get_person_items(server, token, user_id, person_id, limit)
        })
    }

    /// Fetches timed intro/outro/recap segments for `item_id`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn get_media_segments(&self, item_id: &ItemId) -> Result<Vec<MediaSegment>, EngineError> {
        self.with_server_token(|api, server, token| api.get_media_segments(server, token, item_id))
    }

    /// Probes admin privileges and auto-discovered plugin config pages for the active account.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn get_admin_capabilities(&self) -> Result<AdminCapabilities, EngineError> {
        self.with_server_token(JellyfinClient::get_admin_capabilities)
    }

    /// Loads the full Admin Dashboard snapshot (capabilities, sessions, activity, tasks, libraries, plugins).
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or any admin request fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_admin_dashboard(&self, activity_limit: usize) -> Result<AdminDashboard, EngineError>
    where
        A: Sync,
    {
        let (server, _user_id, token) = self.active_credentials()?;
        let capabilities = self.api.get_admin_capabilities(&server, &token)?;
        if !capabilities.is_admin {
            return Ok(AdminDashboard {
                capabilities,
                ..AdminDashboard::default()
            });
        }
        let (sessions, activity, tasks, libraries, plugins) = std::thread::scope(|s| {
            let api = &self.api;
            let server = &server;
            let token = token.as_str();
            let sessions_h = s.spawn(|| api.get_admin_sessions(server, token));
            let activity_h = s.spawn(|| api.get_admin_activity(server, token, activity_limit));
            let tasks_h = s.spawn(|| api.get_scheduled_tasks(server, token));
            let libraries_h = s.spawn(|| api.get_virtual_folders(server, token));
            let plugins_h = s.spawn(|| api.get_plugins(server, token));

            let sessions = sessions_h.join().map_err(|_panic| {
                EngineError::Api(ApiError::Network(
                    "admin dashboard task panicked".to_owned(),
                ))
            })??;
            let activity = activity_h.join().map_err(|_panic| {
                EngineError::Api(ApiError::Network(
                    "admin dashboard task panicked".to_owned(),
                ))
            })??;
            let tasks = tasks_h.join().map_err(|_panic| {
                EngineError::Api(ApiError::Network(
                    "admin dashboard task panicked".to_owned(),
                ))
            })??;
            let libraries = libraries_h.join().map_err(|_panic| {
                EngineError::Api(ApiError::Network(
                    "admin dashboard task panicked".to_owned(),
                ))
            })??;
            let plugins = plugins_h.join().map_err(|_panic| {
                EngineError::Api(ApiError::Network(
                    "admin dashboard task panicked".to_owned(),
                ))
            })??;

            Ok::<_, EngineError>((sessions, activity, tasks, libraries, plugins))
        })?;
        Ok(AdminDashboard {
            capabilities,
            sessions,
            activity,
            tasks,
            libraries,
            plugins,
        })
    }

    /// Loads the full Admin Dashboard snapshot (capabilities, sessions, activity, tasks, libraries, plugins).
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or any admin request fails.
    #[cfg(target_arch = "wasm32")]
    pub fn load_admin_dashboard(
        &self,
        activity_limit: usize,
    ) -> Result<AdminDashboard, EngineError> {
        let (server, _user_id, token) = self.active_credentials()?;
        let capabilities = self.api.get_admin_capabilities(&server, &token)?;
        if !capabilities.is_admin {
            return Ok(AdminDashboard {
                capabilities,
                ..AdminDashboard::default()
            });
        }
        let sessions = self.api.get_admin_sessions(&server, &token)?;
        let activity = self
            .api
            .get_admin_activity(&server, &token, activity_limit)?;
        let tasks = self.api.get_scheduled_tasks(&server, &token)?;
        let libraries = self.api.get_virtual_folders(&server, &token)?;
        let plugins = self.api.get_plugins(&server, &token)?;
        Ok(AdminDashboard {
            capabilities,
            sessions,
            activity,
            tasks,
            libraries,
            plugins,
        })
    }

    /// Starts a Jellyfin scheduled task by ID.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_start_task(&self, task_id: &str) -> Result<(), EngineError> {
        self.with_server_token(|api, server, token| {
            api.start_scheduled_task(server, token, task_id)
        })
    }

    /// Stops a running Jellyfin scheduled task by ID.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_stop_task(&self, task_id: &str) -> Result<(), EngineError> {
        self.with_server_token(|api, server, token| api.stop_scheduled_task(server, token, task_id))
    }

    /// Triggers a scan of all libraries on the Jellyfin server.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_refresh_libraries(&self) -> Result<(), EngineError> {
        self.with_server_token(JellyfinClient::refresh_all_libraries)
    }

    /// Requests a Jellyfin server restart.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_restart_server(&self) -> Result<(), EngineError> {
        self.with_server_token(JellyfinClient::restart_server)
    }

    /// Stops active playback on a remote client session.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_stop_session(&self, session_id: &str) -> Result<(), EngineError> {
        self.with_server_token(|api, server, token| {
            api.stop_session_playback(server, token, session_id)
        })
    }

    /// Sends a toast message to a remote client session.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_send_message(
        &self,
        session_id: &str,
        header: &str,
        text: &str,
    ) -> Result<(), EngineError> {
        self.with_server_token(|api, server, token| {
            api.send_session_message(server, token, session_id, header, text)
        })
    }

    /// Lists Jellyfin server log files.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_logs(&self) -> Result<Vec<AdminLogFile>, EngineError> {
        self.with_server_token(JellyfinClient::get_server_logs)
    }

    /// Reads the tail of a Jellyfin server log file.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_log_content(&self, name: &str) -> Result<String, EngineError> {
        self.with_server_token(|api, server, token| api.get_server_log_content(server, token, name))
    }

    /// Lists all users on the Jellyfin server.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_users(&self) -> Result<Vec<AdminUser>, EngineError> {
        self.with_server_token(JellyfinClient::get_admin_users)
    }

    /// Lists all registered client devices on the Jellyfin server.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_devices(&self) -> Result<Vec<AdminDevice>, EngineError> {
        self.with_server_token(JellyfinClient::get_admin_devices)
    }

    /// Revokes/deletes a registered client device.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_delete_device(&self, device_id: &str) -> Result<(), EngineError> {
        self.with_server_token(|api, server, token| {
            api.delete_admin_device(server, token, device_id)
        })
    }

    /// Triggers metadata and artwork refresh for a single item.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_refresh_item(&self, item_id: &ItemId) -> Result<(), EngineError> {
        self.with_server_token(|api, server, token| {
            api.refresh_item_metadata(server, token, item_id)
        })
    }

    /// Creates a new Jellyfin user account.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_create_user(&self, name: &str, password: &str) -> Result<AdminUser, EngineError> {
        self.with_server_token(|api, server, token| {
            api.create_admin_user(server, token, name, password)
        })
    }

    /// Deletes a Jellyfin user account.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_delete_user(&self, user_id: &UserId) -> Result<(), EngineError> {
        self.with_server_token(|api, server, token| api.delete_admin_user(server, token, user_id))
    }

    /// Updates a user's admin/disabled policy flags.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_update_user_policy(
        &self,
        user_id: &UserId,
        policy: AdminUserPolicyUpdate,
    ) -> Result<(), EngineError> {
        self.with_server_token(|api, server, token| {
            api.update_admin_user_policy(server, token, user_id, policy)
        })
    }

    /// Resets or changes a user's password.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_reset_user_password(
        &self,
        user_id: &UserId,
        new_password: &str,
    ) -> Result<(), EngineError> {
        self.with_server_token(|api, server, token| {
            api.reset_admin_user_password(server, token, user_id, new_password)
        })
    }

    /// Triggers a Jellyfin server shutdown.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn admin_shutdown_server(&self) -> Result<(), EngineError> {
        self.with_server_token(JellyfinClient::shutdown_server)
    }

    /// Creates a new Jellyfin playlist containing `item_ids`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn create_playlist(&self, name: &str, item_ids: &[ItemId]) -> Result<ItemId, EngineError> {
        self.with_credentials(|api, server, token, user_id| {
            api.create_playlist(server, token, user_id, name, item_ids)
        })
    }

    /// Adds `item_ids` to an existing Jellyfin playlist.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if not signed in or the request fails.
    pub fn add_to_playlist(
        &self,
        playlist_id: &ItemId,
        item_ids: &[ItemId],
    ) -> Result<(), EngineError> {
        self.with_credentials(|api, server, token, user_id| {
            api.add_to_playlist(server, token, user_id, playlist_id, item_ids)
        })
    }

    /// Configures a Seerr / Jellyseerr / Overseerr server connection using an API key.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Seerr`] if the URL is invalid, or [`EngineError::Vault`] if saving fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn configure_seerr(&mut self, base_url: &str, api_key: &str) -> Result<(), EngineError> {
        let cfg = SeerrConfig::new(base_url, api_key)?;
        self.persist_seerr_config(&cfg)?;
        self.seerr = Some(HttpSeerrClient::new(cfg));
        Ok(())
    }

    /// Initiates a Plex OAuth PIN for "Sign in with Plex" on Seerr.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Seerr`] if `plex.tv` fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn seerr_initiate_plex_pin(client_id: &str) -> Result<PlexPin, EngineError> {
        Ok(HttpSeerrClient::initiate_plex_pin(client_id)?)
    }

    /// Polls a Plex OAuth PIN until `auth_token` is granted.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Seerr`] if `plex.tv` fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn seerr_poll_plex_pin(client_id: &str, pin_id: u64) -> Result<PlexPin, EngineError> {
        Ok(HttpSeerrClient::poll_plex_pin(client_id, pin_id)?)
    }

    /// Signs into Seerr with a Plex OAuth token (`POST /api/v1/auth/plex`) and caches `connect.sid`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Seerr`] on auth or network failure, or [`EngineError::Vault`] if saving fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn seerr_auth_plex(&mut self, base_url: &str, plex_token: &str) -> Result<(), EngineError> {
        let client = HttpSeerrClient::authenticate_plex(base_url, plex_token)?;
        self.persist_seerr_config(client.config())?;
        self.seerr = Some(client);
        Ok(())
    }

    /// Signs into Seerr with a local email and password (`POST /api/v1/auth/local`).
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Seerr`] on auth or network failure, or [`EngineError::Vault`] if saving fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn seerr_auth_local(
        &mut self,
        base_url: &str,
        email: &str,
        password: &str,
    ) -> Result<(), EngineError> {
        let client = HttpSeerrClient::authenticate_local(base_url, email, password)?;
        self.persist_seerr_config(client.config())?;
        self.seerr = Some(client);
        Ok(())
    }

    /// Signs into Seerr with Jellyfin credentials (`POST /api/v1/auth/jellyfin`).
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Seerr`] on auth or network failure, or [`EngineError::Vault`] if saving fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn seerr_auth_jellyfin(
        &mut self,
        base_url: &str,
        username: &str,
        password: &str,
    ) -> Result<(), EngineError> {
        let client = HttpSeerrClient::authenticate_jellyfin(base_url, username, password)?;
        self.persist_seerr_config(client.config())?;
        self.seerr = Some(client);
        Ok(())
    }

    /// Fetches a Seerr discover feed (`movies`, `tv`, or `trending`).
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if Seerr is unconfigured or the request fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn seerr_discover(
        &self,
        kind: SeerrDiscoverKind,
        page: u32,
    ) -> Result<Vec<SeerrItem>, EngineError> {
        Ok(self.require_seerr()?.discover(kind, page)?)
    }

    /// Searches Seerr across movies and TV shows.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if Seerr is unconfigured or the request fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn seerr_search(&self, query: &str, page: u32) -> Result<Vec<SeerrItem>, EngineError> {
        Ok(self.require_seerr()?.search(query, page)?)
    }

    /// Submits a Seerr media request.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if Seerr is unconfigured or the request fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn seerr_request(
        &self,
        media_type: SeerrMediaType,
        tmdb_id: u64,
        seasons: &[u32],
    ) -> Result<SeerrRequest, EngineError> {
        Ok(self
            .require_seerr()?
            .request_media(media_type, tmdb_id, seasons)?)
    }

    /// Lists Seerr media requests.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if Seerr is unconfigured or the request fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn seerr_list_requests(&self, take: u32) -> Result<Vec<SeerrRequest>, EngineError> {
        Ok(self.require_seerr()?.list_requests(take)?)
    }

    /// Lists seasons for a TV series (`GET /api/v1/tv/{tmdb_id}`) for the Seerr season picker.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if Seerr is unconfigured or the request fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn seerr_tv_seasons(&self, tmdb_id: u64) -> Result<Vec<SeerrSeason>, EngineError> {
        Ok(self.require_seerr()?.get_tv_seasons(tmdb_id)?)
    }

    /// Returns whether Seerr is configured for the active account, along with base URL and cached user name.
    ///
    /// Never performs blocking network I/O; display name is populated during Seerr sign-in.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn seerr_status(&self) -> SeerrAccountStatus {
        let Some(client) = self.seerr.as_ref() else {
            return SeerrAccountStatus::default();
        };
        SeerrAccountStatus {
            configured: true,
            base_url: Some(client.config().base_url.clone()),
            display_name: client.config().display_name.clone(),
        }
    }

    /// Returns a cloned [`HttpSeerrClient`] for running requests outside the engine lock.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn seerr_client(&self) -> Option<HttpSeerrClient> {
        self.seerr.clone()
    }

    /// Persists and installs an authenticated [`HttpSeerrClient`] if the active session still matches.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Vault`] if saving fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn install_seerr_client(
        &mut self,
        expected_key: &str,
        client: HttpSeerrClient,
    ) -> Result<(), EngineError> {
        if self.active_seerr_vault_key() != expected_key {
            return Ok(());
        }
        self.persist_seerr_config(client.config())?;
        self.seerr = Some(client);
        Ok(())
    }

    /// Returns the vault key identifying the active account's Seerr config.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn active_seerr_key(&self) -> String {
        self.active_seerr_vault_key()
    }

    /// Returns a cloned [`HttpRatingsClient`] for running lookups outside the engine lock.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn ratings_client(&self) -> HttpRatingsClient {
        self.ratings.clone()
    }

    /// Clears Seerr credentials for the active account from memory and the encrypted vault.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Vault`] if deleting from the vault fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn seerr_sign_out(&mut self) -> Result<(), EngineError> {
        let key = self.active_seerr_vault_key();
        self.vault.delete(&key)?;
        self.seerr = None;
        Ok(())
    }

    /// Returns which external ratings providers currently have API keys saved.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn ratings_status(&self) -> RatingsStatus {
        self.ratings.status()
    }

    /// Configures optional external ratings keys (TVDB v4 and MDBList) and persists them in the vault.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn configure_ratings(
        &mut self,
        tvdb_api_key: Option<String>,
        mdblist_api_key: Option<String>,
    ) {
        drop(self.try_configure_ratings(tvdb_api_key, mdblist_api_key));
    }

    /// Configures optional external ratings keys (TVDB v4 and MDBList), persisting them in the
    /// vault and returning the updated [`RatingsStatus`].
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::Vault`] if serialization or vault persistence fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn try_configure_ratings(
        &mut self,
        tvdb_api_key: Option<String>,
        mdblist_api_key: Option<String>,
    ) -> Result<RatingsStatus, EngineError> {
        let cfg = RatingsConfig {
            tvdb_api_key,
            mdblist_api_key,
        };
        let json = serde_json::to_string(&cfg)
            .map_err(|err| VaultError::Backend(format!("serialize ratings config: {err}")))?;
        let key = self.active_ratings_vault_key();
        self.vault.put(&key, &json)?;
        self.ratings = HttpRatingsClient::new(cfg);
        Ok(self.ratings.status())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn require_seerr(&self) -> Result<&HttpSeerrClient, EngineError> {
        self.seerr.as_ref().ok_or(EngineError::SeerrNotConfigured)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn active_seerr_vault_key(&self) -> String {
        self.session.as_ref().map_or_else(
            || SEERR_VAULT_KEY.to_owned(),
            |s| seerr_account_vault_key(&s.server.id, &s.user_id),
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn active_ratings_vault_key(&self) -> String {
        self.session.as_ref().map_or_else(
            || RATINGS_VAULT_KEY.to_owned(),
            |s| ratings_account_vault_key(&s.server.id, &s.user_id),
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn persist_seerr_config(&mut self, cfg: &SeerrConfig) -> Result<(), EngineError> {
        let json = serde_json::to_string(cfg)
            .map_err(|err| VaultError::Backend(format!("serialize seerr config: {err}")))?;
        let key = self.active_seerr_vault_key();
        self.vault.put(&key, &json)?;
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn clear_integrations_in_memory(&mut self) {
        self.seerr = None;
        self.ratings = HttpRatingsClient::new(RatingsConfig::default());
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn restore_integrations(&mut self) {
        self.clear_integrations_in_memory();
        let seerr_key = self.active_seerr_vault_key();
        if let Ok(Some(raw)) = self.vault.get(&seerr_key)
            && let Ok(cfg) = serde_json::from_str::<SeerrConfig>(&raw)
        {
            self.seerr = Some(HttpSeerrClient::new(cfg));
        }
        let ratings_key = self.active_ratings_vault_key();
        if let Ok(Some(raw)) = self.vault.get(&ratings_key)
            && let Ok(cfg) = serde_json::from_str::<RatingsConfig>(&raw)
        {
            self.ratings = HttpRatingsClient::new(cfg);
        }
    }

    /// Fetches merged external ratings (TVDB, IMDb, RT, Metacritic, AniList) from `provider_ids`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn fetch_external_ratings(
        &self,
        kind: MediaKind,
        provider_ids: &std::collections::BTreeMap<String, String>,
    ) -> ExternalRatings {
        self.ratings.fetch(kind, provider_ids)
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
        let token = self.active_access_token();
        Some(subtitle_url(
            server,
            item_id,
            media_source_id,
            stream_index,
            format,
            token.as_deref(),
        ))
    }

    /// Builds a trickplay sprite tile URL for the active server.
    pub fn trickplay_tile_url(
        &self,
        item_id: &ItemId,
        media_source_id: Option<&str>,
        width: u32,
        tile_index: u32,
    ) -> Option<String> {
        let server = &self.session.as_ref()?.server;
        let token = self.active_access_token();
        Some(trickplay_tile_url(
            server,
            item_id,
            media_source_id,
            width,
            tile_index,
            token.as_deref(),
        ))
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

    fn with_credentials<T>(
        &self,
        f: impl FnOnce(&A, &ServerProfile, &str, &UserId) -> Result<T, ApiError>,
    ) -> Result<T, EngineError> {
        let (server, user_id, token) = self.active_credentials()?;
        Ok(f(&self.api, &server, &token, &user_id)?)
    }

    fn with_server_token<T>(
        &self,
        f: impl FnOnce(&A, &ServerProfile, &str) -> Result<T, ApiError>,
    ) -> Result<T, EngineError> {
        let (server, _user_id, token) = self.active_credentials()?;
        Ok(f(&self.api, &server, &token)?)
    }

    fn read_session_token(&self, session: &SessionSummary) -> Result<Option<String>, EngineError> {
        Ok(self
            .vault
            .get(&session.vault_key())?
            .filter(|tok| !tok.is_empty()))
    }

    /// Returns the active session credentials `(server, user_id, token)`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::NotSignedIn`] if no session or token is active.
    pub fn active_credentials(&self) -> Result<(ServerProfile, UserId, String), EngineError> {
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
                primary_image_tag: Some("avatar-1".to_owned()),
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
                primary_image_tag: None,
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
                trickplay: None,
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
                source_width: None,
                source_height: None,
                source_bitrate_bps: None,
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

        fn set_played(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _user_id: &UserId,
            _item_id: &ItemId,
            _mark: PlayedMark,
        ) -> Result<(), ApiError> {
            Ok(())
        }

        fn set_favorite(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _user_id: &UserId,
            _item_id: &ItemId,
            _mark: FavoriteMark,
        ) -> Result<(), ApiError> {
            Ok(())
        }

        fn get_similar_items(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _user_id: &UserId,
            _item_id: &ItemId,
            _limit: usize,
        ) -> Result<Vec<MediaItem>, ApiError> {
            Ok(vec![])
        }

        fn get_person_items(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _user_id: &UserId,
            _person_id: &ItemId,
            _limit: usize,
        ) -> Result<Vec<MediaItem>, ApiError> {
            Ok(vec![])
        }

        fn get_media_segments(
            &self,
            _server: &ServerProfile,
            _access_token: &str,
            _item_id: &ItemId,
        ) -> Result<Vec<MediaSegment>, ApiError> {
            Ok(vec![])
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
            is_favorite: false,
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
