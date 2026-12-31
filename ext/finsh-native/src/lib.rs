//! NSH native module (`nshm`) bridging Finsh's Rust core/engine to TSX views.
//!
//! TypeScript declarations are generated into `.nsh/types/finsh-native.d.ts`
//! from the `#[native_module]`, `#[module]`, `#[class]`, and `#[component]`
//! items registered here. Network and disk operations are `async fn` and run
//! on a background worker thread so the UI thread never blocks.

#[cfg(not(target_arch = "wasm32"))]
use std::sync::Mutex;
use std::sync::{Arc, RwLock};

use finsh_core::ServerProfile;
#[cfg(not(target_arch = "wasm32"))]
use finsh_core::{
    AdminDashboard, AdminUserPolicyUpdate, CachedUserDataPatch, FavoriteMark, ItemId, LibraryQuery,
    MediaKind, PlaybackReport, PlaybackRequest, PlayedMark, SeerrMediaType, ServerId,
    SubtitleSelection, UserId,
};
#[cfg(not(target_arch = "wasm32"))]
use finsh_engine::{
    HttpSeerrClient, JellyfinClient as _, NativeEngine, SeerrDiscoverKind, fetch_home_hub, urls,
};
use nsh_core::prelude::*;

mod bridge;
#[cfg(target_os = "linux")]
mod mpv_view;

#[cfg(target_arch = "wasm32")]
use bridge::WASM_UNAVAILABLE;
#[cfg(not(target_arch = "wasm32"))]
use bridge::{
    default_identity, device_profile_for_host, encode_result, finish_auth_blocking,
    install_seerr_auth, offload_blocking, parse_csv_item_ids, parse_positive_u64,
    resolve_cache_dir, resolve_data_dir, run_engine_blocking, run_with_creds,
    run_with_public_server, run_with_seerr, snapshot_creds, snapshot_creds_with_epoch,
    snapshot_ratings, spawn_cache_write, with_server_meta,
};
use bridge::{encode_err, encode_ok};

/// Exports the `finsh-native` NSH module to TSX.
#[native_module("finsh-native")]
fn native(registry: &mut Registry) {
    registry.module::<FinshMeta>().class::<FinshSession>();
}

/// Registers Finsh's Linux native GTK 4 components (embedded `libmpv` OpenGL surface).
#[native_components(linux)]
fn linux_components(components: &nsh_platform_linux::Components) {
    finsh_player::init_mpv_locale();
    components.register(
        "finsh/mpv",
        std::rc::Rc::new(|cx| Box::new(mpv_view::MpvGlComponent::new(cx))),
    );
}

/// Pure metadata and validation helpers exposed to TSX.
#[derive(Debug)]
#[module]
pub struct FinshMeta;

#[module]
impl FinshMeta {
    /// Returns the crate version of `finsh-native`.
    pub fn version() -> String {
        env!("CARGO_PKG_VERSION").to_owned()
    }

    /// Returns `true` when embedded `libmpv` OpenGL playback is available on this host.
    pub fn embedded_mpv_available() -> bool {
        finsh_player::is_embedded_mpv_available()
    }

    /// Normalizes a Jellyfin server URL or returns an empty string if invalid.
    pub fn normalize_server_url(raw: String) -> String {
        ServerProfile::new("preview", "Preview", raw)
            .map(|profile| profile.base_url)
            .unwrap_or_default()
    }

    /// Returns `true` when the `mpv` CLI executable is available on this machine.
    pub fn external_mpv_available() -> bool {
        finsh_player::is_external_mpv_available()
    }
}

#[derive(Debug, Default)]
pub(crate) struct SessionMeta {
    pub(crate) server: Option<ServerProfile>,
    pub(crate) username: Option<String>,
    pub(crate) access_token: Option<String>,
}

/// Stateful bridge handle owned by the TSX UI.
#[derive(Debug)]
#[class]
pub struct FinshSession {
    meta: Arc<RwLock<SessionMeta>>,
    #[cfg(not(target_arch = "wasm32"))]
    engine: Result<Arc<Mutex<NativeEngine>>, String>,
    #[cfg(not(target_arch = "wasm32"))]
    external_mpv: Arc<Mutex<Option<finsh_player::ExternalMpv>>>,
}

impl Default for FinshSession {
    fn default() -> Self {
        Self::new(String::new(), String::new())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn clone_engine(this: &Instance<FinshSession>) -> Result<Arc<Mutex<NativeEngine>>, String> {
    this.with(|s| s.engine.as_ref().map(Arc::clone).map_err(Clone::clone))
}

fn clone_meta(this: &Instance<FinshSession>) -> Arc<RwLock<SessionMeta>> {
    this.with(|s| Arc::clone(&s.meta))
}

#[expect(
    clippy::needless_pass_by_value,
    clippy::future_not_send,
    reason = "nsh #[class] FFI methods take owned String values and !Send Instance<Self> on the local JS executor"
)]
#[class]
impl FinshSession {
    /// Creates a [`FinshSession`] backed by the native engine, restoring any saved session.
    /// Pass empty strings for `data_dir` / `cache_dir` to fall back to OS defaults.
    pub fn new(data_dir: String, cache_dir: String) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let (engine, initial_meta) = {
            let resolved_data = resolve_data_dir(&data_dir);
            let resolved_cache = resolve_cache_dir(&cache_dir, &resolved_data);
            match NativeEngine::open_native_with_dirs(
                default_identity(),
                &resolved_data,
                &resolved_cache,
            ) {
                Ok(eng) => {
                    let meta = match eng.session() {
                        Some(summary) => SessionMeta {
                            server: Some(summary.server.clone()),
                            username: Some(summary.username.clone()),
                            access_token: eng.active_access_token(),
                        },
                        None => SessionMeta::default(),
                    };
                    (Ok(Arc::new(Mutex::new(eng))), meta)
                }
                Err(err) => (
                    Err(format!("native engine unavailable: {err}")),
                    SessionMeta::default(),
                ),
            }
        };
        #[cfg(target_arch = "wasm32")]
        let initial_meta = {
            let _ = (data_dir, cache_dir);
            SessionMeta::default()
        };
        Self {
            meta: Arc::new(RwLock::new(initial_meta)),
            #[cfg(not(target_arch = "wasm32"))]
            engine,
            #[cfg(not(target_arch = "wasm32"))]
            external_mpv: Arc::new(Mutex::new(None)),
        }
    }

    /// Launches out-of-process `mpv` for `url` and tracks playback via JSON IPC.
    pub async fn launch_external_mpv_json(
        this: Instance<Self>,
        url: String,
        title: String,
        start_secs: f64,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let slot = this.with(|s| Arc::clone(&s.external_mpv));
            offload_blocking(move || {
                let Ok(mut guard) = slot.lock() else {
                    return encode_err("external mpv lock poisoned");
                };
                if let Some(mut prev) = guard.take() {
                    prev.stop();
                }
                match finsh_player::ExternalMpv::launch(&url, &title, start_secs) {
                    Ok(handle) => {
                        let status = handle.status();
                        *guard = Some(handle);
                        encode_ok(status)
                    }
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, url, title, start_secs);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Returns the latest playback snapshot from the running external `mpv` process.
    pub fn external_mpv_status_json(&self) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Ok(guard) = self.external_mpv.lock() else {
                return encode_err("external mpv lock poisoned");
            };
            let status = guard.as_ref().map_or_else(
                finsh_player::ExternalMpvStatus::default,
                finsh_player::ExternalMpv::status,
            );
            encode_ok(status)
        }
        #[cfg(target_arch = "wasm32")]
        {
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Stops any running external `mpv` process.
    pub fn stop_external_mpv_json(&self) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Ok(mut guard) = self.external_mpv.lock() else {
                return encode_err("external mpv lock poisoned");
            };
            if let Some(mut prev) = guard.take() {
                prev.stop();
            }
            encode_ok(true)
        }
        #[cfg(target_arch = "wasm32")]
        {
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Returns the currently configured server URL, or an empty string if unset.
    #[getter]
    pub fn server_url(&self) -> String {
        self.meta
            .read()
            .ok()
            .and_then(|meta| meta.server.as_ref().map(|s| s.base_url.clone()))
            .unwrap_or_default()
    }

    /// Returns the signed-in username, or an empty string when signed out.
    #[getter]
    pub fn username(&self) -> String {
        self.meta
            .read()
            .ok()
            .and_then(|meta| meta.username.clone())
            .unwrap_or_default()
    }

    /// Returns whether a user session is active.
    #[getter]
    pub fn is_signed_in(&self) -> bool {
        self.meta.read().is_ok_and(|meta| meta.username.is_some())
    }

    /// Lists publicly visible users on `raw_url` (`GET /Users/Public`) for profile-picker sign-in.
    pub async fn get_public_users_json(this: Instance<Self>, raw_url: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_public_server(clone_engine(&this), "probe", raw_url, |api, profile| {
                encode_result(api.get_public_users(profile))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, raw_url);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Lists all saved multi-server / multi-profile accounts as JSON.
    pub async fn list_accounts_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_engine_blocking(clone_engine(&this), |guard| {
                encode_result(guard.list_accounts())
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Switches the active session to a previously saved account `(server_id, user_id)`.
    pub async fn switch_account_json(
        this: Instance<Self>,
        server_id: String,
        user_id: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let meta = clone_meta(&this);
            run_engine_blocking(clone_engine(&this), move |guard| {
                match guard.switch_account(&ServerId(server_id), &UserId(user_id)) {
                    Ok(summary) => {
                        if let Ok(mut m) = meta.write() {
                            m.server = Some(summary.server.clone());
                            m.username = Some(summary.username.clone());
                            m.access_token = guard.active_access_token();
                        }
                        encode_ok(summary)
                    }
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, server_id, user_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Removes a saved account and its token; signs out if it was active.
    pub async fn remove_account_json(
        this: Instance<Self>,
        server_id: String,
        user_id: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let meta = clone_meta(&this);
            run_engine_blocking(clone_engine(&this), move |guard| {
                match guard.remove_account(&ServerId(server_id), &UserId(user_id)) {
                    Ok(()) => {
                        if guard.session().is_none()
                            && let Ok(mut m) = meta.write()
                        {
                            m.username = None;
                            m.access_token = None;
                        }
                        encode_ok(true)
                    }
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, server_id, user_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Probes a Jellyfin server's public metadata (`GET /System/Info/Public`).
    pub async fn probe_server_json(this: Instance<Self>, raw_url: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_public_server(clone_engine(&this), "probe", raw_url, |api, profile| {
                encode_result(api.get_public_info(profile))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, raw_url);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Signs into a Jellyfin server with username and password.
    pub async fn sign_in_json(
        this: Instance<Self>,
        raw_url: String,
        username: String,
        password: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            finish_auth_blocking(
                clone_engine(&this),
                clone_meta(&this),
                raw_url,
                move |api, server| api.authenticate_by_name(server, &username, &password),
            )
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, raw_url, username, password);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Initiates a Quick Connect challenge on the given server URL.
    pub async fn initiate_quick_connect_json(this: Instance<Self>, raw_url: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_public_server(clone_engine(&this), "active", raw_url, |api, profile| {
                encode_result(api.initiate_quick_connect(profile))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, raw_url);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Polls a Quick Connect challenge by its `secret`.
    pub async fn poll_quick_connect_json(
        this: Instance<Self>,
        raw_url: String,
        secret: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_public_server(
                clone_engine(&this),
                "active",
                raw_url,
                move |api, profile| encode_result(api.poll_quick_connect(profile, &secret)),
            )
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, raw_url, secret);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Exchanges an approved Quick Connect `secret` for an active session.
    pub async fn complete_quick_connect_json(
        this: Instance<Self>,
        raw_url: String,
        secret: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            finish_auth_blocking(
                clone_engine(&this),
                clone_meta(&this),
                raw_url,
                move |api, server| api.authenticate_quick_connect(server, &secret),
            )
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, raw_url, secret);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Signs out of the active session and clears stored credentials.
    pub async fn sign_out(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let engine = clone_engine(&this).ok();
            let meta = clone_meta(&this);
            offload_blocking(move || {
                if let Some(eng) = engine {
                    let Ok(mut guard) = eng.lock() else {
                        return encode_err("engine lock poisoned");
                    };
                    if let Err(err) = guard.sign_out() {
                        return encode_err(err.to_string());
                    }
                    if let Ok(mut m) = meta.write() {
                        m.username = None;
                        m.access_token = None;
                    }
                } else if let Ok(mut m) = meta.write() {
                    m.username = None;
                    m.access_token = None;
                }
                encode_ok(true)
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let meta = clone_meta(&this);
            if let Ok(mut m) = meta.write() {
                m.username = None;
                m.access_token = None;
            }
            encode_ok(true)
        }
    }

    /// Loads Home hub rows (libraries, Continue Watching, Next Up, Recently Added) as JSON.
    pub async fn load_home_hub_json(this: Instance<Self>, row_limit: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let engine = match clone_engine(&this) {
                Ok(e) => e,
                Err(err) => return encode_err(err),
            };
            offload_blocking(move || {
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                let limit = usize::try_from(row_limit).unwrap_or(12);
                match fetch_home_hub(&api, &server, &user_id, &token, limit) {
                    Ok(hub) => {
                        if let Ok(mut guard) = engine.lock() {
                            drop(guard.save_home_hub_cache(&server.id, &user_id, &hub));
                        }
                        encode_ok(hub)
                    }
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, row_limit);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Loads the cached Home hub from local SQLite without hitting the network (returns `null` on miss).
    pub async fn load_cached_home_hub_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_engine_blocking(clone_engine(&this), |guard| {
                encode_result(guard.load_cached_home_hub())
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Loads a cached `ItemDetail` from local SQLite without hitting the network (returns `null` on miss).
    pub async fn load_cached_item_detail_json(this: Instance<Self>, item_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_engine_blocking(clone_engine(&this), move |guard| {
                encode_result(guard.load_cached_item_detail(&ItemId(item_id)))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, item_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Loads cached seasons for `series_id` from local SQLite without hitting the network (returns `null` on miss).
    pub async fn load_cached_seasons_json(this: Instance<Self>, series_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_engine_blocking(clone_engine(&this), move |guard| {
                encode_result(guard.load_cached_children("seasons", &series_id))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, series_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Loads cached episodes for `(series_id, season_id)` from local SQLite without hitting the network.
    pub async fn load_cached_episodes_json(
        this: Instance<Self>,
        series_id: String,
        season_id: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_engine_blocking(clone_engine(&this), move |guard| {
                let parent = format!("{series_id}:{season_id}");
                encode_result(guard.load_cached_children("episodes", &parent))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, series_id, season_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Searches locally cached items via SQLite FTS5 without hitting the network.
    pub async fn search_cached_items_json(
        this: Instance<Self>,
        query: String,
        limit: u32,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_engine_blocking(clone_engine(&this), move |guard| {
                let lim = usize::try_from(limit).unwrap_or(20);
                encode_result(guard.search_cached_items(&query, lim))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, query, limit);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Returns aggregate counts and disk usage for the local metadata and artwork cache.
    pub async fn cache_stats_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_engine_blocking(clone_engine(&this), |guard| {
                encode_result(guard.cache_stats())
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Clears all locally cached metadata and artwork files while keeping saved accounts and sessions.
    pub async fn clear_cache_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_engine_blocking(clone_engine(&this), |guard| {
                encode_result(guard.clear_cache().map(|()| true))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Loads a cached first-page library query result from SQLite without hitting the network.
    pub async fn load_cached_items_query_json(this: Instance<Self>, query_json: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_engine_blocking(clone_engine(&this), move |guard| {
                let Ok(mut query) = serde_json::from_str::<LibraryQuery>(&query_json) else {
                    return encode_ok(Option::<finsh_core::PagedResult<finsh_core::MediaItem>>::None);
                };
                if query.start_index != 0
                    || query
                        .search_term
                        .as_deref()
                        .is_some_and(|s| !s.trim().is_empty())
                {
                    return encode_ok(Option::<finsh_core::PagedResult<finsh_core::MediaItem>>::None);
                }
                if query.include_item_types.is_empty() {
                    query.include_item_types =
                        vec![MediaKind::Movie, MediaKind::Series, MediaKind::Album];
                }
                let bucket = library_page_cache_bucket(&query);
                match guard.load_account_json_cache(&bucket, None) {
                    Ok(Some(json)) => {
                        match serde_json::from_str::<
                            finsh_core::PagedResult<finsh_core::MediaItem>,
                        >(&json)
                        {
                            Ok(page) => encode_ok(Some(page)),
                            Err(_) => encode_ok(
                                Option::<finsh_core::PagedResult<finsh_core::MediaItem>>::None,
                            ),
                        }
                    }
                    Ok(None) | Err(_) => {
                        encode_ok(Option::<finsh_core::PagedResult<finsh_core::MediaItem>>::None)
                    }
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, query_json);
            encode_ok(Option::<()>::None)
        }
    }

    /// Queries paginated library items using a JSON-encoded [`LibraryQuery`].
    pub async fn query_items_query_json(this: Instance<Self>, query_json: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let engine = match clone_engine(&this) {
                Ok(e) => e,
                Err(err) => return encode_err(err),
            };
            offload_blocking(move || {
                let (api, server, user_id, token, expected_epoch) =
                    match snapshot_creds_with_epoch(&engine) {
                        Ok(c) => c,
                        Err(err) => return encode_err(err),
                    };
                let mut query: LibraryQuery = match serde_json::from_str(&query_json) {
                    Ok(q) => q,
                    Err(err) => return encode_err(format!("invalid library query: {err}")),
                };
                if query.include_item_types.is_empty() {
                    query.include_item_types =
                        vec![MediaKind::Movie, MediaKind::Series, MediaKind::Album];
                }
                match api.query_items(&server, &token, &user_id, &query) {
                    Ok(page) => {
                        let encoded = encode_ok(&page);
                        let is_browse_first_page = query.start_index == 0
                            && query
                                .search_term
                                .as_deref()
                                .is_none_or(|s| s.trim().is_empty());
                        let bucket =
                            is_browse_first_page.then(|| library_page_cache_bucket(&query));
                        let bg_engine = Arc::clone(&engine);
                        spawn_cache_write(move || {
                            if let Ok(mut guard) = bg_engine.lock() {
                                if guard.cache_epoch() != expected_epoch {
                                    return;
                                }
                                drop(guard.save_media_items_cache(
                                    &server.id,
                                    &user_id,
                                    &page.items,
                                ));
                                if let Some(bucket) = bucket
                                    && let Ok(serialized) = serde_json::to_string(&page)
                                {
                                    drop(guard.save_account_json_cache(
                                        &server.id,
                                        &user_id,
                                        &bucket,
                                        &serialized,
                                    ));
                                }
                            }
                        });
                        encoded
                    }
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, query_json);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Fetches full item metadata, cast, scores, and stream tracks as JSON.
    pub async fn get_item_detail_json(this: Instance<Self>, item_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let engine = match clone_engine(&this) {
                Ok(e) => e,
                Err(err) => return encode_err(err),
            };
            offload_blocking(move || {
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.get_item_detail(&server, &token, &user_id, &ItemId(item_id)) {
                    Ok(detail) => {
                        if let Ok(mut guard) = engine.lock() {
                            drop(guard.save_item_detail_cache(&server.id, &user_id, &detail));
                        }
                        encode_ok(detail)
                    }
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, item_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Lists seasons for a TV series as JSON.
    pub async fn get_seasons_json(this: Instance<Self>, series_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let engine = match clone_engine(&this) {
                Ok(e) => e,
                Err(err) => return encode_err(err),
            };
            offload_blocking(move || {
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.get_seasons(&server, &token, &user_id, &ItemId(series_id.clone())) {
                    Ok(seasons) => {
                        if let Ok(mut guard) = engine.lock() {
                            drop(guard.save_children_cache(
                                &server.id, &user_id, "seasons", &series_id, &seasons,
                            ));
                        }
                        encode_ok(seasons)
                    }
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, series_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Lists episodes for a TV series (pass empty `season_id` for all seasons) as JSON.
    pub async fn get_episodes_json(
        this: Instance<Self>,
        series_id: String,
        season_id: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let engine = match clone_engine(&this) {
                Ok(e) => e,
                Err(err) => return encode_err(err),
            };
            offload_blocking(move || {
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                let season = (!season_id.is_empty()).then_some(ItemId(season_id.clone()));
                match api.get_episodes(
                    &server,
                    &token,
                    &user_id,
                    &ItemId(series_id.clone()),
                    season.as_ref(),
                ) {
                    Ok(episodes) => {
                        if let Ok(mut guard) = engine.lock() {
                            let parent = format!("{series_id}:{season_id}");
                            drop(guard.save_children_cache(
                                &server.id, &user_id, "episodes", &parent, &episodes,
                            ));
                        }
                        encode_ok(episodes)
                    }
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, series_id, season_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Negotiates a playable stream (`PlaybackPlan`) with an optional `max_bitrate_bps` cap (`0` = Auto/Original).
    /// `audio_index`: `< 0` uses server default.
    /// `subtitle_index`: `-1` uses server default, `<= -2` explicitly disables subtitles (`Off`), `>= 0` selects track index.
    pub async fn resolve_playback_with_bitrate_json(
        this: Instance<Self>,
        item_id: String,
        platform: String,
        start_position_ms: f64,
        audio_index: i32,
        subtitle_index: i32,
        max_bitrate_bps: f64,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, user_id, token| {
                let start_ms = if start_position_ms.is_finite() && start_position_ms > 0.0 {
                    #[expect(
                        clippy::as_conversions,
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "clamped finite non-negative JS number to u64 milliseconds"
                    )]
                    {
                        start_position_ms as u64
                    }
                } else {
                    0
                };
                let subtitle_selection = match subtitle_index {
                    ..=-2 => SubtitleSelection::Off,
                    -1 => SubtitleSelection::Default,
                    idx => u32::try_from(idx)
                        .map_or(SubtitleSelection::Default, SubtitleSelection::Track),
                };
                let mut device_profile = device_profile_for_host(&platform);
                if max_bitrate_bps.is_finite() && max_bitrate_bps > 0.0 {
                    #[expect(
                        clippy::as_conversions,
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "clamped finite positive JS bitrate to u64 bps"
                    )]
                    {
                        device_profile.max_bitrate_bps = Some(max_bitrate_bps as u64);
                    }
                }
                let request = PlaybackRequest {
                    item_id: ItemId(item_id),
                    device_profile,
                    start_position_ms: start_ms,
                    audio_stream_index: u32::try_from(audio_index).ok(),
                    subtitle_selection,
                };
                encode_result(api.resolve_playback(server, token, user_id, &request))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (
                this,
                item_id,
                platform,
                start_position_ms,
                audio_index,
                subtitle_index,
                max_bitrate_bps,
            );
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Reports playback lifecycle (`"start"`, `"progress"`, or `"stopped"`) using a JSON-encoded `PlaybackReport`.
    pub async fn report_playback_json(
        this: Instance<Self>,
        event: String,
        report_json: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let engine = match clone_engine(&this) {
                Ok(e) => e,
                Err(err) => return encode_err(err),
            };
            offload_blocking(move || {
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                let report: PlaybackReport = match serde_json::from_str(&report_json) {
                    Ok(r) => r,
                    Err(err) => return encode_err(format!("invalid playback report: {err}")),
                };
                let res = match event.as_str() {
                    "start" => api.report_playback_start(&server, &token, &report),
                    "progress" => api.report_playback_progress(&server, &token, &report),
                    "stopped" => api.report_playback_stopped(&server, &token, &report),
                    other => return encode_err(format!("unknown playback event `{other}`")),
                };
                if res.is_ok()
                    && let Ok(mut guard) = engine.lock()
                {
                    drop(guard.update_cached_user_data(
                        &server.id,
                        &user_id,
                        &report.item_id,
                        CachedUserDataPatch {
                            played: None,
                            is_favorite: None,
                            resume_ms: Some(report.position_ms),
                        },
                    ));
                }
                encode_result(res.map(|()| true))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, event, report_json);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Marks an item `"played"` or `"unplayed"`.
    pub async fn set_played_json(this: Instance<Self>, item_id: String, state: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let engine = match clone_engine(&this) {
                Ok(e) => e,
                Err(err) => return encode_err(err),
            };
            offload_blocking(move || {
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                let mark = if state == "unplayed" {
                    PlayedMark::Unplayed
                } else {
                    PlayedMark::Played
                };
                let id = ItemId(item_id);
                let res = api.set_played(&server, &token, &user_id, &id, mark);
                if res.is_ok()
                    && let Ok(mut guard) = engine.lock()
                {
                    drop(guard.update_cached_user_data(
                        &server.id,
                        &user_id,
                        &id,
                        CachedUserDataPatch {
                            played: Some(matches!(mark, PlayedMark::Played)),
                            is_favorite: None,
                            resume_ms: None,
                        },
                    ));
                }
                encode_result(res.map(|()| true))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, item_id, state);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Marks an item `"favorite"` or `"unfavorite"`.
    pub async fn set_favorite_json(this: Instance<Self>, item_id: String, state: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let engine = match clone_engine(&this) {
                Ok(e) => e,
                Err(err) => return encode_err(err),
            };
            offload_blocking(move || {
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                let mark = if state == "unfavorite" {
                    FavoriteMark::Unfavorite
                } else {
                    FavoriteMark::Favorite
                };
                let id = ItemId(item_id);
                let res = api.set_favorite(&server, &token, &user_id, &id, mark);
                if res.is_ok()
                    && let Ok(mut guard) = engine.lock()
                {
                    drop(guard.update_cached_user_data(
                        &server.id,
                        &user_id,
                        &id,
                        CachedUserDataPatch {
                            played: None,
                            is_favorite: Some(matches!(mark, FavoriteMark::Favorite)),
                            resume_ms: None,
                        },
                    ));
                }
                encode_result(res.map(|()| true))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, item_id, state);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Lists similar items ("More Like This") for `item_id` as JSON.
    pub async fn get_similar_items_json(
        this: Instance<Self>,
        item_id: String,
        limit: u32,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, user_id, token| {
                let lim = usize::try_from(limit).unwrap_or(12);
                encode_result(api.get_similar_items(server, token, user_id, &ItemId(item_id), lim))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, item_id, limit);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Lists movies and series featuring `person_id` as JSON.
    pub async fn get_person_items_json(
        this: Instance<Self>,
        person_id: String,
        limit: u32,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, user_id, token| {
                let lim = usize::try_from(limit).unwrap_or(24);
                encode_result(api.get_person_items(server, token, user_id, &ItemId(person_id), lim))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, person_id, limit);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Fetches Jellyfin 10.10+ intro/outro/recap segments (`GET /MediaSegments/{itemId}`) as JSON,
    /// serving from SQLite cache for 24 hours.
    pub async fn get_media_segments_json(this: Instance<Self>, item_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let engine = match clone_engine(&this) {
                Ok(e) => e,
                Err(err) => return encode_err(err),
            };
            offload_blocking(move || {
                let bucket = format!("segments:{item_id}");
                if let Ok(guard) = engine.lock()
                    && let Ok(Some(cached)) = guard.load_account_json_cache(&bucket, Some(86_400))
                    && let Ok(segments) =
                        serde_json::from_str::<Vec<finsh_core::MediaSegment>>(&cached)
                {
                    return encode_ok(segments);
                }
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.get_media_segments(&server, &token, &ItemId(item_id)) {
                    Ok(segments) => {
                        if let Ok(serialized) = serde_json::to_string(&segments)
                            && let Ok(mut guard) = engine.lock()
                        {
                            drop(guard.save_account_json_cache(
                                &server.id,
                                &user_id,
                                &bucket,
                                &serialized,
                            ));
                        }
                        encode_ok(segments)
                    }
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, item_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Configures a Seerr / Jellyseerr / Overseerr server connection using an API key.
    pub async fn configure_seerr_json(
        this: Instance<Self>,
        base_url: String,
        api_key: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_engine_blocking(clone_engine(&this), move |guard| {
                encode_result(guard.configure_seerr(&base_url, &api_key).map(|()| true))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, base_url, api_key);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Initiates a Plex OAuth PIN for "Sign in with Plex" on Seerr.
    pub async fn seerr_initiate_plex_pin_json(this: Instance<Self>) -> String {
        drop(this);
        #[cfg(not(target_arch = "wasm32"))]
        {
            offload_blocking(move || {
                let client_id = default_identity().device_id;
                encode_result(NativeEngine::seerr_initiate_plex_pin(&client_id))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Polls a Plex OAuth PIN until `auth_token` arrives.
    pub async fn seerr_poll_plex_pin_json(this: Instance<Self>, pin_id: f64) -> String {
        drop(this);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let id_u64 = match parse_positive_u64(pin_id, "pin_id") {
                Ok(id) => id,
                Err(err) => return encode_err(err),
            };
            offload_blocking(move || {
                let client_id = default_identity().device_id;
                encode_result(NativeEngine::seerr_poll_plex_pin(&client_id, id_u64))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = pin_id;
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Signs into Seerr with a Plex OAuth token (`POST /api/v1/auth/plex`).
    pub async fn seerr_auth_plex_json(
        this: Instance<Self>,
        base_url: String,
        plex_token: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            install_seerr_auth(clone_engine(&this), move || {
                HttpSeerrClient::authenticate_plex(&base_url, &plex_token)
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, base_url, plex_token);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Signs into Seerr with a local email and password (`POST /api/v1/auth/local`).
    pub async fn seerr_auth_local_json(
        this: Instance<Self>,
        base_url: String,
        email: String,
        password: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            install_seerr_auth(clone_engine(&this), move || {
                HttpSeerrClient::authenticate_local(&base_url, &email, &password)
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, base_url, email, password);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Signs into Seerr using Jellyfin credentials (`POST /api/v1/auth/jellyfin`).
    pub async fn seerr_auth_jellyfin_json(
        this: Instance<Self>,
        base_url: String,
        username: String,
        password: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            install_seerr_auth(clone_engine(&this), move || {
                HttpSeerrClient::authenticate_jellyfin(&base_url, &username, &password)
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, base_url, username, password);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Fetches a Seerr discover feed (`"movies"`, `"tv"`, or `"trending"`) as JSON.
    pub async fn seerr_discover_json(this: Instance<Self>, kind: String, page: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_seerr(clone_engine(&this), move |client| {
                let discover_kind = match kind.as_str() {
                    "movies" => SeerrDiscoverKind::Movies,
                    "tv" => SeerrDiscoverKind::Tv,
                    _ => SeerrDiscoverKind::Trending,
                };
                encode_result(client.discover(discover_kind, page))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, kind, page);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Searches Seerr across movies and TV shows as JSON.
    pub async fn seerr_search_json(this: Instance<Self>, query: String, page: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_seerr(clone_engine(&this), move |client| {
                encode_result(client.search(&query, page))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, query, page);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Submits a Seerr media request (`media_type`: `"movie"` | `"tv"`, `seasons_csv`: `""` for all).
    pub async fn seerr_request_json(
        this: Instance<Self>,
        media_type: String,
        tmdb_id: f64,
        seasons_csv: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let id_u64 = match parse_positive_u64(tmdb_id, "tmdb_id") {
                Ok(id) => id,
                Err(err) => return encode_err(err),
            };
            run_with_seerr(clone_engine(&this), move |client| {
                let mt = if media_type == "tv" {
                    SeerrMediaType::Tv
                } else {
                    SeerrMediaType::Movie
                };
                let seasons: Vec<u32> = seasons_csv
                    .split(',')
                    .filter_map(|s| s.trim().parse::<u32>().ok())
                    .collect();
                encode_result(client.request_media(mt, id_u64, &seasons))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, media_type, tmdb_id, seasons_csv);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Lists Seerr media requests as JSON.
    pub async fn seerr_requests_json(this: Instance<Self>, take: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_seerr(clone_engine(&this), move |client| {
                encode_result(client.list_requests(take))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, take);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Lists seasons for a TV series (`tmdb_id`) for the Seerr season picker.
    pub async fn seerr_tv_seasons_json(this: Instance<Self>, tmdb_id: u64) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_seerr(clone_engine(&this), move |client| {
                encode_result(client.get_tv_seasons(tmdb_id))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, tmdb_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Returns Seerr configuration status (`{ configured, base_url, display_name }`) for the active account.
    pub async fn seerr_status_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let res = match clone_engine(&this) {
                Ok(engine) => match engine.lock() {
                    Ok(guard) => encode_ok(guard.seerr_status()),
                    Err(_) => encode_err("engine lock poisoned"),
                },
                Err(err) => encode_err(err),
            };
            std::future::ready(res).await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            std::future::ready(encode_err(WASM_UNAVAILABLE)).await
        }
    }

    /// Signs out of Seerr for the active account and deletes the saved vault entry.
    pub async fn seerr_sign_out_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_engine_blocking(clone_engine(&this), |guard| {
                encode_result(guard.seerr_sign_out().map(|()| true))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Returns which external ratings providers currently have API keys saved (`{ tvdb, mdblist }`).
    pub async fn ratings_status_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let res = match clone_engine(&this) {
                Ok(engine) => match engine.lock() {
                    Ok(guard) => encode_ok(guard.ratings_status()),
                    Err(_) => encode_err("engine lock poisoned"),
                },
                Err(err) => encode_err(err),
            };
            std::future::ready(res).await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            std::future::ready(encode_err(WASM_UNAVAILABLE)).await
        }
    }

    /// Probes admin privileges and auto-discovered plugin config pages for the active account.
    pub async fn admin_capabilities_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), |api, server, _user_id, token| {
                encode_result(api.get_admin_capabilities(server, token))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Loads the full Admin Dashboard snapshot off-lock (capabilities, sessions, activity, tasks, libraries, plugins).
    pub async fn admin_dashboard_json(this: Instance<Self>, activity_limit: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, _user_id, token| {
                fn collect_scoped<T, E: std::fmt::Display>(
                    label: &str,
                    joined: std::thread::Result<Result<T, E>>,
                    errors: &mut Vec<String>,
                ) -> Option<T> {
                    match joined {
                        Ok(Ok(val)) => Some(val),
                        Ok(Err(err)) => {
                            errors.push(format!("{label}: {err}"));
                            None
                        }
                        Err(_) => {
                            errors.push(format!("{label}: worker panicked"));
                            None
                        }
                    }
                }
                let limit = usize::try_from(activity_limit).unwrap_or(20).max(1);
                let capabilities = match api.get_admin_capabilities(server, token) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err.to_string()),
                };
                if !capabilities.is_admin {
                    return encode_ok(AdminDashboard {
                        capabilities,
                        ..AdminDashboard::default()
                    });
                }
                let (sessions_r, activity_r, tasks_r, libraries_r, plugins_r) =
                    std::thread::scope(|s| {
                        let h_sessions = s.spawn(|| api.get_admin_sessions(server, token));
                        let h_activity = s.spawn(|| api.get_admin_activity(server, token, limit));
                        let h_tasks = s.spawn(|| api.get_scheduled_tasks(server, token));
                        let h_libraries = s.spawn(|| api.get_virtual_folders(server, token));
                        let h_plugins = s.spawn(|| api.get_plugins(server, token));
                        (
                            h_sessions.join(),
                            h_activity.join(),
                            h_tasks.join(),
                            h_libraries.join(),
                            h_plugins.join(),
                        )
                    });
                let mut errors = Vec::new();
                let sessions = collect_scoped("sessions", sessions_r, &mut errors);
                let activity = collect_scoped("activity", activity_r, &mut errors);
                let tasks = collect_scoped("tasks", tasks_r, &mut errors);
                let libraries = collect_scoped("libraries", libraries_r, &mut errors);
                let plugins = collect_scoped("plugins", plugins_r, &mut errors);
                if errors.len() == 5 {
                    return encode_err(errors.join("; "));
                }
                encode_ok(AdminDashboard {
                    capabilities,
                    sessions: sessions.unwrap_or_default(),
                    activity: activity.unwrap_or_default(),
                    tasks: tasks.unwrap_or_default(),
                    libraries: libraries.unwrap_or_default(),
                    plugins: plugins.unwrap_or_default(),
                })
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, activity_limit);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Starts a Jellyfin scheduled task by ID.
    pub async fn admin_start_task_json(this: Instance<Self>, task_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, _user_id, token| {
                encode_result(
                    api.start_scheduled_task(server, token, &task_id)
                        .map(|()| true),
                )
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, task_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Stops a running Jellyfin scheduled task by ID.
    pub async fn admin_stop_task_json(this: Instance<Self>, task_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, _user_id, token| {
                encode_result(
                    api.stop_scheduled_task(server, token, &task_id)
                        .map(|()| true),
                )
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, task_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Triggers a scan of all libraries on the Jellyfin server.
    pub async fn admin_refresh_libraries_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), |api, server, _user_id, token| {
                encode_result(api.refresh_all_libraries(server, token).map(|()| true))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Requests a Jellyfin server restart.
    pub async fn admin_restart_server_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), |api, server, _user_id, token| {
                encode_result(api.restart_server(server, token).map(|()| true))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Stops playback on a remote client session.
    pub async fn admin_stop_session_json(this: Instance<Self>, session_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, _user_id, token| {
                encode_result(
                    api.stop_session_playback(server, token, &session_id)
                        .map(|()| true),
                )
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, session_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Sends a toast message to a remote client session.
    pub async fn admin_send_message_json(
        this: Instance<Self>,
        session_id: String,
        header: String,
        text: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, _user_id, token| {
                encode_result(
                    api.send_session_message(server, token, &session_id, &header, &text)
                        .map(|()| true),
                )
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, session_id, header, text);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Lists Jellyfin server log files (`GET /System/Logs`).
    pub async fn admin_logs_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), |api, server, _user_id, token| {
                encode_result(api.get_server_logs(server, token))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Reads the tail of a Jellyfin server log file (`GET /System/Logs/Log?name=...`).
    pub async fn admin_log_content_json(this: Instance<Self>, name: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, _user_id, token| {
                encode_result(api.get_server_log_content(server, token, &name))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, name);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Lists all users on the Jellyfin server (`GET /Users`).
    pub async fn admin_users_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), |api, server, _user_id, token| {
                encode_result(api.get_admin_users(server, token))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Lists all registered client devices (`GET /Devices`).
    pub async fn admin_devices_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), |api, server, _user_id, token| {
                encode_result(api.get_admin_devices(server, token))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Revokes/deletes a registered client device (`DELETE /Devices?id=...`).
    pub async fn admin_delete_device_json(this: Instance<Self>, device_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, _user_id, token| {
                encode_result(
                    api.delete_admin_device(server, token, &device_id)
                        .map(|()| true),
                )
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, device_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Triggers metadata and artwork refresh for a single item (`POST /Items/{id}/Refresh`).
    pub async fn admin_refresh_item_json(this: Instance<Self>, item_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, _user_id, token| {
                encode_result(
                    api.refresh_item_metadata(server, token, &ItemId(item_id))
                        .map(|()| true),
                )
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, item_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Creates a new Jellyfin user account (`POST /Users/New`).
    pub async fn admin_create_user_json(
        this: Instance<Self>,
        name: String,
        password: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, _user_id, token| {
                encode_result(api.create_admin_user(server, token, &name, &password))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, name, password);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Deletes a Jellyfin user account (`DELETE /Users/{id}`).
    pub async fn admin_delete_user_json(this: Instance<Self>, user_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, _user_id, token| {
                encode_result(
                    api.delete_admin_user(server, token, &UserId(user_id))
                        .map(|()| true),
                )
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, user_id);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Updates a user's admin/disabled policy (`policy_json`: `{ "is_admin": bool, "is_disabled": bool }`).
    pub async fn admin_update_user_policy_json(
        this: Instance<Self>,
        user_id: String,
        policy_json: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let policy: AdminUserPolicyUpdate = match serde_json::from_str(&policy_json) {
                Ok(p) => p,
                Err(err) => return encode_err(format!("invalid policy json: {err}")),
            };
            run_with_creds(clone_engine(&this), move |api, server, _user_id, token| {
                encode_result(
                    api.update_admin_user_policy(server, token, &UserId(user_id), policy)
                        .map(|()| true),
                )
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, user_id, policy_json);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Resets or sets a user's password (`POST /Users/{id}/Password`).
    pub async fn admin_reset_user_password_json(
        this: Instance<Self>,
        user_id: String,
        new_password: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, _user_id, token| {
                encode_result(
                    api.reset_admin_user_password(server, token, &UserId(user_id), &new_password)
                        .map(|()| true),
                )
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, user_id, new_password);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Triggers a Jellyfin server shutdown (`POST /System/Shutdown`).
    pub async fn admin_shutdown_server_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), |api, server, _user_id, token| {
                encode_result(api.shutdown_server(server, token).map(|()| true))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Creates a new Jellyfin playlist (`POST /Playlists`) and returns its item ID.
    pub async fn create_playlist_json(
        this: Instance<Self>,
        name: String,
        item_ids_csv: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, user_id, token| {
                let ids = parse_csv_item_ids(&item_ids_csv);
                encode_result(
                    api.create_playlist(server, token, user_id, &name, &ids)
                        .map(|id| id.0),
                )
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, name, item_ids_csv);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Adds items to an existing Jellyfin playlist (`POST /Playlists/{id}/Items`).
    pub async fn add_to_playlist_json(
        this: Instance<Self>,
        playlist_id: String,
        item_ids_csv: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_with_creds(clone_engine(&this), move |api, server, user_id, token| {
                let ids = parse_csv_item_ids(&item_ids_csv);
                encode_result(
                    api.add_to_playlist(server, token, user_id, &ItemId(playlist_id), &ids)
                        .map(|()| true),
                )
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, playlist_id, item_ids_csv);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Configures optional TVDB v4 and MDBList API keys for external ratings.
    pub async fn configure_ratings_json(
        this: Instance<Self>,
        tvdb_api_key: String,
        mdblist_api_key: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            run_engine_blocking(clone_engine(&this), move |guard| {
                encode_result(
                    guard
                        .try_configure_ratings(
                            (!tvdb_api_key.is_empty()).then_some(tvdb_api_key),
                            (!mdblist_api_key.is_empty()).then_some(mdblist_api_key),
                        )
                        .map(|_| true),
                )
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, tvdb_api_key, mdblist_api_key);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Fetches merged external ratings (TVDB, IMDb, RT, Metacritic, AniList) for `provider_ids_json`,
    /// serving from SQLite cache for 24 hours.
    pub async fn get_external_ratings_json(
        this: Instance<Self>,
        kind: String,
        provider_ids_json: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let engine = match clone_engine(&this) {
                Ok(e) => e,
                Err(err) => return encode_err(err),
            };
            offload_blocking(move || {
                let provider_ids: std::collections::BTreeMap<String, String> =
                    match serde_json::from_str(&provider_ids_json) {
                        Ok(map) => map,
                        Err(err) => return encode_err(format!("invalid provider_ids: {err}")),
                    };
                let media_kind = if kind == "movie" {
                    MediaKind::Movie
                } else {
                    MediaKind::Series
                };
                let ratings_bucket = external_ratings_cache_bucket(&kind, &provider_ids);
                if let Ok(guard) = engine.lock()
                    && let Ok(Some(cached)) = guard.load_global_json_cache(
                        "__external_ratings__",
                        &ratings_bucket,
                        Some(86_400),
                    )
                    && let Ok(ratings) =
                        serde_json::from_str::<finsh_core::ExternalRatings>(&cached)
                {
                    return encode_ok(ratings);
                }
                let client = match snapshot_ratings(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                let ratings = client.fetch(media_kind, &provider_ids);
                if ratings != finsh_core::ExternalRatings::default()
                    && let Ok(serialized) = serde_json::to_string(&ratings)
                    && let Ok(mut guard) = engine.lock()
                {
                    drop(guard.save_global_json_cache(
                        "__external_ratings__",
                        &ratings_bucket,
                        &serialized,
                    ));
                }
                encode_ok(ratings)
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, kind, provider_ids_json);
            encode_err(WASM_UNAVAILABLE)
        }
    }

    /// Returns a primary poster image URL for `item_id` (cached on disk by NSH's native image cache).
    pub fn primary_image_url(&self, item_id: String, tag: String, max_width: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            with_server_meta(&self.meta, |server, _token| {
                let tag_opt = (!tag.is_empty()).then_some(tag.as_str());
                let width_opt = (max_width > 0).then_some(max_width);
                urls::primary_image_url(server, &ItemId(item_id), tag_opt, width_opt)
            })
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (item_id, tag, max_width);
            String::new()
        }
    }

    /// Returns a backdrop image URL for `item_id` (cached on disk by NSH's native image cache).
    pub fn backdrop_image_url(&self, item_id: String, tag: String, max_width: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            with_server_meta(&self.meta, |server, _token| {
                let tag_opt = (!tag.is_empty()).then_some(tag.as_str());
                let width_opt = (max_width > 0).then_some(max_width);
                urls::backdrop_image_url(server, &ItemId(item_id), tag_opt, width_opt)
            })
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (item_id, tag, max_width);
            String::new()
        }
    }

    /// Returns an external subtitle URL for the active server (never blocks on HTTP).
    pub fn subtitle_url(
        &self,
        item_id: String,
        media_source_id: String,
        stream_index: u32,
        format: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            with_server_meta(&self.meta, |server, token| {
                urls::subtitle_url(
                    server,
                    &ItemId(item_id),
                    &media_source_id,
                    stream_index,
                    &format,
                    token,
                )
            })
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (item_id, media_source_id, stream_index, format);
            String::new()
        }
    }

    /// Returns a universal audio stream URL for music playback (never blocks on HTTP).
    pub fn audio_stream_url(&self, item_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            with_server_meta(&self.meta, |server, token| {
                urls::audio_stream_url(server, &ItemId(item_id), token)
            })
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = item_id;
            String::new()
        }
    }

    /// Returns a trickplay sprite tile URL scoped to a specific `media_source_id` (never blocks on HTTP).
    pub fn trickplay_tile_for_source_url(
        &self,
        item_id: String,
        media_source_id: String,
        width: u32,
        tile_index: u32,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            with_server_meta(&self.meta, |server, token| {
                let ms = (!media_source_id.is_empty()).then_some(media_source_id.as_str());
                urls::trickplay_tile_url(server, &ItemId(item_id), ms, width, tile_index, token)
            })
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (item_id, media_source_id, width, tile_index);
            String::new()
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn library_page_cache_bucket(query: &LibraryQuery) -> String {
    let parent = query.parent_id.as_ref().map_or("", |id| id.0.as_str());
    let kinds = query
        .include_item_types
        .iter()
        .map(|k| format!("{k:?}"))
        .collect::<Vec<_>>()
        .join(",");
    let genres = query.genres.join(",");
    let played = match query.is_played {
        Some(true) => "1",
        Some(false) => "0",
        None => "_",
    };
    let fav = match query.is_favorite {
        Some(true) => "1",
        Some(false) => "0",
        None => "_",
    };
    format!(
        "library_page:{parent}:{kinds}:{genres}:{played}:{fav}:{:?}:{:?}",
        query.sort_by, query.sort_order
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn external_ratings_cache_bucket(
    kind: &str,
    provider_ids: &std::collections::BTreeMap<String, String>,
) -> String {
    let ids = provider_ids
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");
    format!("ratings:{kind}:{ids}")
}
