//! NSH native module (`nshm`) bridging Finsh's Rust core/engine to TSX views.
//!
//! TypeScript declarations are generated into `.nsh/types/finsh-native.d.ts`
//! from the `#[native_module]`, `#[module]`, `#[class]`, and `#[component]`
//! items registered here. Network and disk operations are `async fn` and run
//! on a background worker thread so the UI thread never blocks.

#[cfg(not(target_arch = "wasm32"))]
use std::future::Future;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::pin::Pin;
#[cfg(all(target_os = "linux", not(target_arch = "wasm32")))]
use std::process::Command;
use std::sync::{Arc, Mutex, RwLock};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{OnceLock, mpsc};
#[cfg(not(target_arch = "wasm32"))]
use std::task::{Context, Poll, Waker};
#[cfg(not(target_arch = "wasm32"))]
use std::thread;

#[cfg(all(target_os = "linux", not(target_arch = "wasm32")))]
use finsh_core::LinuxGStreamerCaps;
#[cfg(not(target_arch = "wasm32"))]
use finsh_core::{
    AdminUserPolicyUpdate, ClientIdentity, FavoriteMark, ItemId, LibraryQuery, LibrarySort,
    MediaKind, PlaybackReport, PlaybackRequest, PlayedMark, SeerrMediaType, ServerId, SortOrder,
    SubtitleSelection, UserId,
};
use finsh_core::{DeviceProfile, ServerProfile};
#[cfg(not(target_arch = "wasm32"))]
use finsh_engine::{
    HttpJellyfinClient, HttpRatingsClient, HttpSeerrClient, JellyfinClient as _, NativeEngine,
    fetch_home_hub, resolve_server_profile_with_api, urls,
};
mod mpv_view;

use nsh_core::prelude::*;
use nsh_gpu::GpuRegistry as _;
use serde::Serialize;

/// Exports the `finsh-native` NSH module to TSX.
#[native_module("finsh-native")]
fn native(registry: &mut Registry) {
    registry
        .module::<FinshMeta>()
        .class::<FinshSession>()
        .gpu_renderer("finsh/mpv", mpv_view::MpvGpuRenderer::new);
}

#[derive(Serialize)]
#[serde(tag = "ok")]
enum BridgeResult<T: Serialize> {
    #[serde(rename = "true")]
    Ok { data: T },
    #[serde(rename = "false")]
    Err { error: String },
}

fn encode_ok<T: Serialize>(data: T) -> String {
    serde_json::to_string(&BridgeResult::Ok { data })
        .unwrap_or_else(|err| encode_err(err.to_string()))
}

fn encode_err(error: impl Into<String>) -> String {
    serde_json::to_string(&BridgeResult::<()>::Err {
        error: error.into(),
    })
    .unwrap_or_else(|_| "{\"ok\":\"false\",\"error\":\"serialization failed\"}".to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
struct BlockingSlot<T> {
    result: Option<T>,
    waker: Option<Waker>,
}

#[cfg(not(target_arch = "wasm32"))]
struct BlockingFuture<T> {
    slot: Arc<Mutex<BlockingSlot<T>>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl<T> Future for BlockingFuture<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let Ok(mut guard) = self.slot.lock() else {
            return Poll::Pending;
        };
        if let Some(value) = guard.result.take() {
            return Poll::Ready(value);
        }
        guard.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

#[cfg(not(target_arch = "wasm32"))]
const WORKER_POOL_SIZE: usize = 6;

#[cfg(not(target_arch = "wasm32"))]
type BlockingJob = Box<dyn FnOnce() + Send + 'static>;

#[cfg(not(target_arch = "wasm32"))]
fn blocking_pool() -> &'static Mutex<mpsc::Sender<BlockingJob>> {
    static POOL: OnceLock<Mutex<mpsc::Sender<BlockingJob>>> = OnceLock::new();
    POOL.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<BlockingJob>();
        let rx = Arc::new(Mutex::new(rx));
        for idx in 0..WORKER_POOL_SIZE {
            let worker_rx = Arc::clone(&rx);
            drop(
                thread::Builder::new()
                    .name(format!("finsh-io-{idx}"))
                    .spawn(move || {
                        loop {
                            let job = {
                                let Ok(guard) = worker_rx.lock() else {
                                    break;
                                };
                                match guard.recv() {
                                    Ok(job) => job,
                                    Err(_) => break,
                                }
                            };
                            job();
                        }
                    }),
            );
        }
        Mutex::new(tx)
    })
}

/// Runs a blocking closure on the shared fixed-size I/O worker pool without blocking the UI thread.
#[cfg(not(target_arch = "wasm32"))]
fn offload_blocking<T, F>(work: F) -> BlockingFuture<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let slot = Arc::new(Mutex::new(BlockingSlot {
        result: None,
        waker: None,
    }));
    let worker_slot = Arc::clone(&slot);
    let job: BlockingJob = Box::new(move || {
        let value = work();
        let waker = if let Ok(mut guard) = worker_slot.lock() {
            guard.result = Some(value);
            guard.waker.take()
        } else {
            None
        };
        if let Some(w) = waker {
            w.wake();
        }
    });
    if let Ok(tx) = blocking_pool().lock() {
        drop(tx.send(job));
    }
    BlockingFuture { slot }
}

#[cfg(not(target_arch = "wasm32"))]
fn snapshot_api(engine: &Mutex<NativeEngine>) -> Result<HttpJellyfinClient, String> {
    let guard = engine
        .lock()
        .map_err(|_poisoned| "engine lock poisoned".to_owned())?;
    Ok(guard.clone_http_client())
}

#[cfg(not(target_arch = "wasm32"))]
fn snapshot_creds(
    engine: &Mutex<NativeEngine>,
) -> Result<(HttpJellyfinClient, ServerProfile, UserId, String), String> {
    let guard = engine
        .lock()
        .map_err(|_poisoned| "engine lock poisoned".to_owned())?;
    let (server, user_id, token) = guard.active_credentials().map_err(|err| err.to_string())?;
    Ok((guard.clone_http_client(), server, user_id, token))
}

#[cfg(not(target_arch = "wasm32"))]
fn snapshot_seerr(engine: &Mutex<NativeEngine>) -> Result<HttpSeerrClient, String> {
    let guard = engine
        .lock()
        .map_err(|_poisoned| "engine lock poisoned".to_owned())?;
    guard
        .seerr_client()
        .ok_or_else(|| "seerr is not configured".to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
fn snapshot_ratings(engine: &Mutex<NativeEngine>) -> Result<HttpRatingsClient, String> {
    let guard = engine
        .lock()
        .map_err(|_poisoned| "engine lock poisoned".to_owned())?;
    Ok(guard.ratings_client())
}

#[cfg(all(target_os = "linux", not(target_arch = "wasm32")))]
fn linux_gstreamer_caps() -> LinuxGStreamerCaps {
    static CAPS: OnceLock<LinuxGStreamerCaps> = OnceLock::new();
    *CAPS.get_or_init(|| {
        let has = |element: &str| {
            Command::new("gst-inspect-1.0")
                .arg(element)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        };
        LinuxGStreamerCaps {
            qtdemux: has("qtdemux"),
            matroskademux: has("matroskademux"),
            hevc: has("avdec_h265") || has("vah265dec"),
            flac: has("flacdec"),
        }
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn device_profile_for_host(platform: &str) -> DeviceProfile {
    #[cfg(target_os = "linux")]
    if platform == "linux" {
        return DeviceProfile::for_linux(linux_gstreamer_caps());
    }
    DeviceProfile::for_platform(platform)
}

#[cfg(not(target_arch = "wasm32"))]
fn default_data_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("finsh");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home).join(".local/share/finsh");
    }
    std::env::temp_dir().join("finsh")
}

#[cfg(not(target_arch = "wasm32"))]
fn default_identity() -> ClientIdentity {
    ClientIdentity {
        client: "Finsh".to_owned(),
        device: std::env::consts::OS.to_owned(),
        device_id: format!("finsh-{}", std::env::consts::OS),
        version: env!("CARGO_PKG_VERSION").to_owned(),
    }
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

    /// Normalizes a Jellyfin server URL or returns an empty string if invalid.
    pub fn normalize_server_url(raw: String) -> String {
        ServerProfile::new("preview", "Preview", raw)
            .map(|profile| profile.base_url)
            .unwrap_or_default()
    }

    /// Returns `true` when `libmpv` is dynamically available on this machine.
    pub fn mpv_available() -> bool {
        finsh_player::is_mpv_available()
    }

    /// Returns the baseline device profile as JSON for inspection and debugging.
    pub fn baseline_device_profile_json(name: String) -> String {
        let profile = DeviceProfile::baseline(name);
        serde_json::to_string(&profile).unwrap_or_default()
    }
}

#[derive(Debug, Default)]
struct SessionMeta {
    server: Option<ServerProfile>,
    username: Option<String>,
    access_token: Option<String>,
}

/// Stateful bridge handle owned by the TSX UI.
#[derive(Debug)]
#[class]
pub struct FinshSession {
    meta: Arc<RwLock<SessionMeta>>,
    #[cfg(not(target_arch = "wasm32"))]
    engine: Option<Arc<Mutex<NativeEngine>>>,
}

impl Default for FinshSession {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn clone_engine(this: &Instance<FinshSession>) -> Option<Arc<Mutex<NativeEngine>>> {
    this.with(|s| s.engine.as_ref().map(Arc::clone))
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
    pub fn new() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let (engine, initial_meta) =
            match NativeEngine::open_native(default_identity(), &default_data_dir()) {
                Ok(eng) => {
                    let meta = match eng.session() {
                        Some(summary) => SessionMeta {
                            server: Some(summary.server.clone()),
                            username: Some(summary.username.clone()),
                            access_token: eng.active_access_token(),
                        },
                        None => SessionMeta::default(),
                    };
                    (Some(Arc::new(Mutex::new(eng))), meta)
                }
                Err(_) => (None, SessionMeta::default()),
            };
        #[cfg(target_arch = "wasm32")]
        let initial_meta = SessionMeta::default();
        Self {
            meta: Arc::new(RwLock::new(initial_meta)),
            #[cfg(not(target_arch = "wasm32"))]
            engine,
        }
    }

    /// Records the active server URL if valid; returns whether it was accepted.
    pub fn set_server_url(&self, raw: String) -> bool {
        match ServerProfile::new("active", "Server", raw) {
            Ok(profile) => {
                if let Ok(mut meta) = self.meta.write() {
                    meta.server = Some(profile);
                    true
                } else {
                    false
                }
            }
            Err(_) => false,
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let profile = match ServerProfile::new("probe", "Server", raw_url) {
                    Ok(p) => p,
                    Err(err) => return encode_err(err.to_string()),
                };
                let api = match snapshot_api(&engine) {
                    Ok(a) => a,
                    Err(err) => return encode_err(err),
                };
                match api.get_public_users(&profile) {
                    Ok(users) => encode_ok(users),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, raw_url);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Lists all saved multi-server / multi-profile accounts as JSON.
    pub async fn list_accounts_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let Ok(guard) = engine.lock() else {
                    return encode_err("engine lock poisoned");
                };
                match guard.list_accounts() {
                    Ok(accounts) => encode_ok(accounts),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            drop(this);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            let meta = clone_meta(&this);
            offload_blocking(move || {
                let Ok(mut guard) = engine.lock() else {
                    return encode_err("engine lock poisoned");
                };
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
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            let meta = clone_meta(&this);
            offload_blocking(move || {
                let Ok(mut guard) = engine.lock() else {
                    return encode_err("engine lock poisoned");
                };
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
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Probes a Jellyfin server's public metadata (`GET /System/Info/Public`).
    pub async fn probe_server_json(this: Instance<Self>, raw_url: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let profile = match ServerProfile::new("probe", "Server", raw_url) {
                    Ok(p) => p,
                    Err(err) => return encode_err(err.to_string()),
                };
                let api = match snapshot_api(&engine) {
                    Ok(a) => a,
                    Err(err) => return encode_err(err),
                };
                match api.get_public_info(&profile) {
                    Ok(info) => encode_ok(info),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, raw_url);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            let meta = clone_meta(&this);
            offload_blocking(move || {
                let profile = match ServerProfile::new("active", "Server", raw_url) {
                    Ok(p) => p,
                    Err(err) => return encode_err(err.to_string()),
                };
                let api = match snapshot_api(&engine) {
                    Ok(a) => a,
                    Err(err) => return encode_err(err),
                };
                let server = resolve_server_profile_with_api(&api, profile);
                let auth = match api.authenticate_by_name(&server, &username, &password) {
                    Ok(a) => a,
                    Err(err) => return encode_err(err.to_string()),
                };
                let Ok(mut guard) = engine.lock() else {
                    return encode_err("engine lock poisoned");
                };
                match guard.finish_sign_in(server, auth) {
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
            let _ = (this, raw_url, username, password);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Initiates a Quick Connect challenge on the given server URL.
    pub async fn initiate_quick_connect_json(this: Instance<Self>, raw_url: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let profile = match ServerProfile::new("active", "Server", raw_url) {
                    Ok(p) => p,
                    Err(err) => return encode_err(err.to_string()),
                };
                let api = match snapshot_api(&engine) {
                    Ok(a) => a,
                    Err(err) => return encode_err(err),
                };
                match api.initiate_quick_connect(&profile) {
                    Ok(state) => encode_ok(state),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, raw_url);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let profile = match ServerProfile::new("active", "Server", raw_url) {
                    Ok(p) => p,
                    Err(err) => return encode_err(err.to_string()),
                };
                let api = match snapshot_api(&engine) {
                    Ok(a) => a,
                    Err(err) => return encode_err(err),
                };
                match api.poll_quick_connect(&profile, &secret) {
                    Ok(state) => encode_ok(state),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, raw_url, secret);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            let meta = clone_meta(&this);
            offload_blocking(move || {
                let profile = match ServerProfile::new("active", "Server", raw_url) {
                    Ok(p) => p,
                    Err(err) => return encode_err(err.to_string()),
                };
                let api = match snapshot_api(&engine) {
                    Ok(a) => a,
                    Err(err) => return encode_err(err),
                };
                let server = resolve_server_profile_with_api(&api, profile);
                let auth = match api.authenticate_quick_connect(&server, &secret) {
                    Ok(a) => a,
                    Err(err) => return encode_err(err.to_string()),
                };
                let Ok(mut guard) = engine.lock() else {
                    return encode_err("engine lock poisoned");
                };
                match guard.finish_sign_in(server, auth) {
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
            let _ = (this, raw_url, secret);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Signs out of the active session and clears stored credentials.
    pub async fn sign_out(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let engine = clone_engine(&this);
            let meta = clone_meta(&this);
            offload_blocking(move || {
                if let Some(eng) = engine {
                    let Ok(mut guard) = eng.lock() else {
                        return encode_err("engine lock poisoned");
                    };
                    if let Err(err) = guard.sign_out() {
                        return encode_err(err.to_string());
                    }
                }
                if let Ok(mut m) = meta.write() {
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
            }
            encode_ok(true)
        }
    }

    /// Loads Home hub rows (libraries, Continue Watching, Next Up, Recently Added) as JSON.
    pub async fn load_home_hub_json(this: Instance<Self>, row_limit: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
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
                            drop(guard.save_home_hub_cache(
                                &server.id,
                                &user_id,
                                &hub.libraries,
                                &hub.continue_watching,
                            ));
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
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Queries paginated library items or search results as JSON.
    pub async fn query_items_json(
        this: Instance<Self>,
        parent_id: String,
        search_term: String,
        sort_by: String,
        sort_order: String,
        start_index: u32,
        limit: u32,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let query = LibraryQuery {
                    parent_id: (!parent_id.is_empty()).then_some(ItemId(parent_id)),
                    search_term: (!search_term.is_empty()).then_some(search_term),
                    include_item_types: vec![MediaKind::Movie, MediaKind::Series, MediaKind::Album],
                    genres: Vec::new(),
                    is_played: None,
                    is_favorite: None,
                    sort_by: parse_sort_by(&sort_by),
                    sort_order: parse_sort_order(&sort_order),
                    start_index,
                    limit,
                };
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.query_items(&server, &token, &user_id, &query) {
                    Ok(page) => encode_ok(page),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (
                this,
                parent_id,
                search_term,
                sort_by,
                sort_order,
                start_index,
                limit,
            );
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Queries paginated library items with explicit item-type, genre, and watched filters.
    /// `include_types`: comma-separated (`"movie,series,album"`); empty defaults to browsable items.
    /// `genres`: pipe-separated (`"Sci-Fi|Action, Adventure"`); `watched_filter`: `""`, `"watched"`, or `"unwatched"`.
    #[expect(clippy::too_many_arguments, reason = "JS FFI bridge signature")]
    pub async fn query_items_filtered_json(
        this: Instance<Self>,
        parent_id: String,
        search_term: String,
        include_types: String,
        genres: String,
        watched_filter: String,
        sort_by: String,
        sort_order: String,
        start_index: u32,
        limit: u32,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let parsed_types = parse_media_kinds(&include_types);
                let include_item_types = if parsed_types.is_empty() {
                    vec![MediaKind::Movie, MediaKind::Series, MediaKind::Album]
                } else {
                    parsed_types
                };
                let parsed_genres: Vec<String> = genres
                    .split('|')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect();
                let is_played = match watched_filter.as_str() {
                    "watched" => Some(true),
                    "unwatched" => Some(false),
                    _ => None,
                };
                let query = LibraryQuery {
                    parent_id: (!parent_id.is_empty()).then_some(ItemId(parent_id)),
                    search_term: (!search_term.is_empty()).then_some(search_term),
                    include_item_types,
                    genres: parsed_genres,
                    is_played,
                    is_favorite: None,
                    sort_by: parse_sort_by(&sort_by),
                    sort_order: parse_sort_order(&sort_order),
                    start_index,
                    limit,
                };
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.query_items(&server, &token, &user_id, &query) {
                    Ok(page) => encode_ok(page),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (
                this,
                parent_id,
                search_term,
                include_types,
                genres,
                watched_filter,
                sort_by,
                sort_order,
                start_index,
                limit,
            );
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Queries paginated library items using a JSON-encoded [`LibraryQuery`] (supports `is_favorite`, `is_played`, `genres`, `include_item_types`, `parent_id`, `search_term`, `sort_by`, `sort_order`, `start_index`, `limit`).
    pub async fn query_items_query_json(this: Instance<Self>, query_json: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let mut query: LibraryQuery = match serde_json::from_str(&query_json) {
                    Ok(q) => q,
                    Err(err) => return encode_err(format!("invalid library query: {err}")),
                };
                if query.include_item_types.is_empty() {
                    query.include_item_types =
                        vec![MediaKind::Movie, MediaKind::Series, MediaKind::Album];
                }
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.query_items(&server, &token, &user_id, &query) {
                    Ok(page) => encode_ok(page),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, query_json);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Fetches full item metadata, cast, scores, and stream tracks as JSON.
    pub async fn get_item_detail_json(this: Instance<Self>, item_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.get_item_detail(&server, &token, &user_id, &ItemId(item_id)) {
                    Ok(detail) => encode_ok(detail),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, item_id);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Lists seasons for a TV series as JSON.
    pub async fn get_seasons_json(this: Instance<Self>, series_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.get_seasons(&server, &token, &user_id, &ItemId(series_id)) {
                    Ok(seasons) => encode_ok(seasons),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, series_id);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                let season = (!season_id.is_empty()).then_some(ItemId(season_id));
                match api.get_episodes(
                    &server,
                    &token,
                    &user_id,
                    &ItemId(series_id),
                    season.as_ref(),
                ) {
                    Ok(episodes) => encode_ok(episodes),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, series_id, season_id);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Negotiates a playable stream (`PlaybackPlan`) via Jellyfin `PlaybackInfo`.
    /// `audio_index`: `< 0` uses server default.
    /// `subtitle_index`: `-1` uses server default, `<= -2` explicitly disables subtitles (`Off`), `>= 0` selects track index.
    pub async fn resolve_playback_json(
        this: Instance<Self>,
        item_id: String,
        platform: String,
        start_position_ms: f64,
        audio_index: i32,
        subtitle_index: i32,
    ) -> String {
        Self::resolve_playback_with_bitrate_json(
            this,
            item_id,
            platform,
            start_position_ms,
            audio_index,
            subtitle_index,
            0.0,
        )
        .await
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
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
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.resolve_playback(&server, &token, &user_id, &request) {
                    Ok(plan) => encode_ok(plan),
                    Err(err) => encode_err(err.to_string()),
                }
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
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let report: PlaybackReport = match serde_json::from_str(&report_json) {
                    Ok(r) => r,
                    Err(err) => return encode_err(format!("invalid playback report: {err}")),
                };
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                let res = match event.as_str() {
                    "start" => api.report_playback_start(&server, &token, &report),
                    "progress" => api.report_playback_progress(&server, &token, &report),
                    "stopped" => api.report_playback_stopped(&server, &token, &report),
                    other => return encode_err(format!("unknown playback event `{other}`")),
                };
                match res {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, event, report_json);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Marks an item `"played"` or `"unplayed"`.
    pub async fn set_played_json(this: Instance<Self>, item_id: String, state: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let mark = if state == "unplayed" {
                    PlayedMark::Unplayed
                } else {
                    PlayedMark::Played
                };
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.set_played(&server, &token, &user_id, &ItemId(item_id), mark) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, item_id, state);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Marks an item `"favorite"` or `"unfavorite"`.
    pub async fn set_favorite_json(this: Instance<Self>, item_id: String, state: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let mark = if state == "unfavorite" {
                    FavoriteMark::Unfavorite
                } else {
                    FavoriteMark::Favorite
                };
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.set_favorite(&server, &token, &user_id, &ItemId(item_id), mark) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, item_id, state);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                let lim = usize::try_from(limit).unwrap_or(12);
                match api.get_similar_items(&server, &token, &user_id, &ItemId(item_id), lim) {
                    Ok(items) => encode_ok(items),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, item_id, limit);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                let lim = usize::try_from(limit).unwrap_or(24);
                match api.get_person_items(&server, &token, &user_id, &ItemId(person_id), lim) {
                    Ok(items) => encode_ok(items),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, person_id, limit);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Fetches Jellyfin 10.10+ intro/outro/recap segments (`GET /MediaSegments/{itemId}`) as JSON.
    pub async fn get_media_segments_json(this: Instance<Self>, item_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.get_media_segments(&server, &token, &ItemId(item_id)) {
                    Ok(segments) => encode_ok(segments),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, item_id);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let Ok(mut guard) = engine.lock() else {
                    return encode_err("engine lock poisoned");
                };
                match guard.configure_seerr(&base_url, &api_key) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, base_url, api_key);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Initiates a Plex OAuth PIN for "Sign in with Plex" on Seerr.
    pub async fn seerr_initiate_plex_pin_json(this: Instance<Self>) -> String {
        drop(this);
        #[cfg(not(target_arch = "wasm32"))]
        {
            offload_blocking(move || {
                let client_id = default_identity().device_id;
                match NativeEngine::seerr_initiate_plex_pin(&client_id) {
                    Ok(pin) => encode_ok(pin),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Polls a Plex OAuth PIN until `auth_token` arrives.
    pub async fn seerr_poll_plex_pin_json(this: Instance<Self>, pin_id: f64) -> String {
        drop(this);
        #[cfg(not(target_arch = "wasm32"))]
        {
            offload_blocking(move || {
                let id_u64 = if pin_id.is_finite() && pin_id > 0.0 {
                    #[expect(
                        clippy::as_conversions,
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "clamped positive JS Plex PIN ID to u64"
                    )]
                    {
                        pin_id as u64
                    }
                } else {
                    return encode_err("invalid pin_id");
                };
                let client_id = default_identity().device_id;
                match NativeEngine::seerr_poll_plex_pin(&client_id, id_u64) {
                    Ok(pin) => encode_ok(pin),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = pin_id;
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let expected_key = {
                    let Ok(guard) = engine.lock() else {
                        return encode_err("engine lock poisoned");
                    };
                    guard.active_seerr_key()
                };
                let client = match HttpSeerrClient::authenticate_plex(&base_url, &plex_token) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err.to_string()),
                };
                let Ok(mut guard) = engine.lock() else {
                    return encode_err("engine lock poisoned");
                };
                match guard.install_seerr_client(&expected_key, client) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, base_url, plex_token);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let expected_key = {
                    let Ok(guard) = engine.lock() else {
                        return encode_err("engine lock poisoned");
                    };
                    guard.active_seerr_key()
                };
                let client = match HttpSeerrClient::authenticate_local(&base_url, &email, &password)
                {
                    Ok(c) => c,
                    Err(err) => return encode_err(err.to_string()),
                };
                let Ok(mut guard) = engine.lock() else {
                    return encode_err("engine lock poisoned");
                };
                match guard.install_seerr_client(&expected_key, client) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, base_url, email, password);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let expected_key = {
                    let Ok(guard) = engine.lock() else {
                        return encode_err("engine lock poisoned");
                    };
                    guard.active_seerr_key()
                };
                let client =
                    match HttpSeerrClient::authenticate_jellyfin(&base_url, &username, &password) {
                        Ok(c) => c,
                        Err(err) => return encode_err(err.to_string()),
                    };
                let Ok(mut guard) = engine.lock() else {
                    return encode_err("engine lock poisoned");
                };
                match guard.install_seerr_client(&expected_key, client) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, base_url, username, password);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Fetches a Seerr discover feed (`"movies"`, `"tv"`, or `"trending"`) as JSON.
    pub async fn seerr_discover_json(this: Instance<Self>, kind: String, page: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let discover_kind = match kind.as_str() {
                    "movies" => finsh_engine::SeerrDiscoverKind::Movies,
                    "tv" => finsh_engine::SeerrDiscoverKind::Tv,
                    _ => finsh_engine::SeerrDiscoverKind::Trending,
                };
                let client = match snapshot_seerr(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match client.discover(discover_kind, page) {
                    Ok(items) => encode_ok(items),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, kind, page);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Searches Seerr across movies and TV shows as JSON.
    pub async fn seerr_search_json(this: Instance<Self>, query: String, page: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let client = match snapshot_seerr(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match client.search(&query, page) {
                    Ok(items) => encode_ok(items),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, query, page);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let mt = if media_type == "tv" {
                    SeerrMediaType::Tv
                } else {
                    SeerrMediaType::Movie
                };
                let id_u64 = if tmdb_id.is_finite() && tmdb_id > 0.0 {
                    #[expect(
                        clippy::as_conversions,
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "clamped positive JS TMDB ID to u64"
                    )]
                    {
                        tmdb_id as u64
                    }
                } else {
                    return encode_err("invalid tmdb_id");
                };
                let seasons: Vec<u32> = seasons_csv
                    .split(',')
                    .filter_map(|s| s.trim().parse::<u32>().ok())
                    .collect();
                let client = match snapshot_seerr(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match client.request_media(mt, id_u64, &seasons) {
                    Ok(req) => encode_ok(req),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, media_type, tmdb_id, seasons_csv);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Lists Seerr media requests as JSON.
    pub async fn seerr_requests_json(this: Instance<Self>, take: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let client = match snapshot_seerr(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match client.list_requests(take) {
                    Ok(reqs) => encode_ok(reqs),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, take);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Lists seasons for a TV series (`tmdb_id`) for the Seerr season picker.
    pub async fn seerr_tv_seasons_json(this: Instance<Self>, tmdb_id: u64) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let client = match snapshot_seerr(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match client.get_tv_seasons(tmdb_id) {
                    Ok(seasons) => encode_ok(seasons),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, tmdb_id);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Returns Seerr configuration status (`{ configured, base_url, display_name }`) for the active account.
    pub async fn seerr_status_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let Ok(guard) = engine.lock() else {
                    return encode_err("engine lock poisoned");
                };
                encode_ok(guard.seerr_status())
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = this;
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Signs out of Seerr for the active account and deletes the saved vault entry.
    pub async fn seerr_sign_out_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let Ok(mut guard) = engine.lock() else {
                    return encode_err("engine lock poisoned");
                };
                match guard.seerr_sign_out() {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = this;
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Returns which external ratings providers currently have API keys saved (`{ tvdb, mdblist }`).
    pub async fn ratings_status_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let Ok(guard) = engine.lock() else {
                    return encode_err("engine lock poisoned");
                };
                encode_ok(guard.ratings_status())
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = this;
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Probes admin privileges and auto-discovered plugin config pages for the active account.
    pub async fn admin_capabilities_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.get_admin_capabilities(&server, &token) {
                    Ok(caps) => encode_ok(caps),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = this;
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Loads the full Admin Dashboard snapshot off-lock (capabilities, sessions, activity, tasks, libraries, plugins).
    pub async fn admin_dashboard_json(this: Instance<Self>, activity_limit: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                let limit = usize::try_from(activity_limit).unwrap_or(20).max(1);
                let capabilities = match api.get_admin_capabilities(&server, &token) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err.to_string()),
                };
                if !capabilities.is_admin {
                    return encode_ok(finsh_core::AdminDashboard {
                        capabilities,
                        ..finsh_core::AdminDashboard::default()
                    });
                }
                let sessions = api.get_admin_sessions(&server, &token).unwrap_or_default();
                let activity = api
                    .get_admin_activity(&server, &token, limit)
                    .unwrap_or_default();
                let tasks = api.get_scheduled_tasks(&server, &token).unwrap_or_default();
                let libraries = api.get_virtual_folders(&server, &token).unwrap_or_default();
                let plugins = api.get_plugins(&server, &token).unwrap_or_default();
                encode_ok(finsh_core::AdminDashboard {
                    capabilities,
                    sessions,
                    activity,
                    tasks,
                    libraries,
                    plugins,
                })
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, activity_limit);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Starts a Jellyfin scheduled task by ID.
    pub async fn admin_start_task_json(this: Instance<Self>, task_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.start_scheduled_task(&server, &token, &task_id) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, task_id);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Stops a running Jellyfin scheduled task by ID.
    pub async fn admin_stop_task_json(this: Instance<Self>, task_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.stop_scheduled_task(&server, &token, &task_id) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, task_id);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Triggers a scan of all libraries on the Jellyfin server.
    pub async fn admin_refresh_libraries_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.refresh_all_libraries(&server, &token) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = this;
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Requests a Jellyfin server restart.
    pub async fn admin_restart_server_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.restart_server(&server, &token) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = this;
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Stops playback on a remote client session.
    pub async fn admin_stop_session_json(this: Instance<Self>, session_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.stop_session_playback(&server, &token, &session_id) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, session_id);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.send_session_message(&server, &token, &session_id, &header, &text) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, session_id, header, text);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Lists Jellyfin server log files (`GET /System/Logs`).
    pub async fn admin_logs_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.get_server_logs(&server, &token) {
                    Ok(logs) => encode_ok(logs),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = this;
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Reads the tail of a Jellyfin server log file (`GET /System/Logs/Log?name=...`).
    pub async fn admin_log_content_json(this: Instance<Self>, name: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.get_server_log_content(&server, &token, &name) {
                    Ok(text) => encode_ok(text),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, name);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Lists all users on the Jellyfin server (`GET /Users`).
    pub async fn admin_users_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.get_admin_users(&server, &token) {
                    Ok(users) => encode_ok(users),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = this;
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Lists all registered client devices (`GET /Devices`).
    pub async fn admin_devices_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.get_admin_devices(&server, &token) {
                    Ok(devices) => encode_ok(devices),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = this;
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Revokes/deletes a registered client device (`DELETE /Devices?id=...`).
    pub async fn admin_delete_device_json(this: Instance<Self>, device_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.delete_admin_device(&server, &token, &device_id) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, device_id);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Triggers metadata and artwork refresh for a single item (`POST /Items/{id}/Refresh`).
    pub async fn admin_refresh_item_json(this: Instance<Self>, item_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.refresh_item_metadata(&server, &token, &ItemId(item_id)) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, item_id);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.create_admin_user(&server, &token, &name, &password) {
                    Ok(user) => encode_ok(user),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, name, password);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Deletes a Jellyfin user account (`DELETE /Users/{id}`).
    pub async fn admin_delete_user_json(this: Instance<Self>, user_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.delete_admin_user(&server, &token, &UserId(user_id)) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, user_id);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            let policy: AdminUserPolicyUpdate = match serde_json::from_str(&policy_json) {
                Ok(p) => p,
                Err(err) => return encode_err(format!("invalid policy json: {err}")),
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.update_admin_user_policy(&server, &token, &UserId(user_id), policy) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, user_id, policy_json);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.reset_admin_user_password(
                    &server,
                    &token,
                    &UserId(user_id),
                    &new_password,
                ) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, user_id, new_password);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Triggers a Jellyfin server shutdown (`POST /System/Shutdown`).
    pub async fn admin_shutdown_server_json(this: Instance<Self>) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, _user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                match api.shutdown_server(&server, &token) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = this;
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                let ids: Vec<ItemId> = item_ids_csv
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| ItemId(s.to_owned()))
                    .collect();
                match api.create_playlist(&server, &token, &user_id, &name, &ids) {
                    Ok(id) => encode_ok(id.0),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, name, item_ids_csv);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let (api, server, user_id, token) = match snapshot_creds(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                let ids: Vec<ItemId> = item_ids_csv
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| ItemId(s.to_owned()))
                    .collect();
                match api.add_to_playlist(&server, &token, &user_id, &ItemId(playlist_id), &ids) {
                    Ok(()) => encode_ok(true),
                    Err(err) => encode_err(err.to_string()),
                }
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, playlist_id, item_ids_csv);
            encode_err("native http client is not available on wasm32")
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
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
            };
            offload_blocking(move || {
                let Ok(mut guard) = engine.lock() else {
                    return encode_err("engine lock poisoned");
                };
                guard.configure_ratings(
                    (!tvdb_api_key.is_empty()).then_some(tvdb_api_key),
                    (!mdblist_api_key.is_empty()).then_some(mdblist_api_key),
                );
                encode_ok(true)
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, tvdb_api_key, mdblist_api_key);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Fetches merged external ratings (TVDB, IMDb, RT, Metacritic, AniList) for `provider_ids_json`.
    pub async fn get_external_ratings_json(
        this: Instance<Self>,
        kind: String,
        provider_ids_json: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = clone_engine(&this) else {
                return encode_err("native engine unavailable");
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
                let client = match snapshot_ratings(&engine) {
                    Ok(c) => c,
                    Err(err) => return encode_err(err),
                };
                encode_ok(client.fetch(media_kind, &provider_ids))
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (this, kind, provider_ids_json);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Returns a primary poster image URL for `item_id` on the active server (never blocks on HTTP).
    pub fn primary_image_url(&self, item_id: String, tag: String, max_width: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Ok(meta) = self.meta.read() else {
                return String::new();
            };
            let Some(server) = &meta.server else {
                return String::new();
            };
            let tag_opt = (!tag.is_empty()).then_some(tag.as_str());
            let width_opt = (max_width > 0).then_some(max_width);
            urls::primary_image_url(server, &ItemId(item_id), tag_opt, width_opt)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (item_id, tag, max_width);
            String::new()
        }
    }

    /// Returns a backdrop image URL for `item_id` on the active server (never blocks on HTTP).
    pub fn backdrop_image_url(&self, item_id: String, tag: String, max_width: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Ok(meta) = self.meta.read() else {
                return String::new();
            };
            let Some(server) = &meta.server else {
                return String::new();
            };
            let tag_opt = (!tag.is_empty()).then_some(tag.as_str());
            let width_opt = (max_width > 0).then_some(max_width);
            urls::backdrop_image_url(server, &ItemId(item_id), tag_opt, width_opt)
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
            let Ok(meta) = self.meta.read() else {
                return String::new();
            };
            let Some(server) = &meta.server else {
                return String::new();
            };
            urls::subtitle_url(
                server,
                &ItemId(item_id),
                &media_source_id,
                stream_index,
                &format,
                meta.access_token.as_deref(),
            )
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
            let Ok(meta) = self.meta.read() else {
                return String::new();
            };
            let Some(server) = &meta.server else {
                return String::new();
            };
            urls::audio_stream_url(server, &ItemId(item_id), meta.access_token.as_deref())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = item_id;
            String::new()
        }
    }

    /// Returns a trickplay sprite tile URL for timeline scrubbing previews (never blocks on HTTP).
    pub fn trickplay_tile_url(&self, item_id: String, width: u32, tile_index: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Ok(meta) = self.meta.read() else {
                return String::new();
            };
            let Some(server) = &meta.server else {
                return String::new();
            };
            urls::trickplay_tile_url(
                server,
                &ItemId(item_id),
                None,
                width,
                tile_index,
                meta.access_token.as_deref(),
            )
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (item_id, width, tile_index);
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
            let Ok(meta) = self.meta.read() else {
                return String::new();
            };
            let Some(server) = &meta.server else {
                return String::new();
            };
            let ms = (!media_source_id.is_empty()).then_some(media_source_id.as_str());
            urls::trickplay_tile_url(
                server,
                &ItemId(item_id),
                ms,
                width,
                tile_index,
                meta.access_token.as_deref(),
            )
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (item_id, media_source_id, width, tile_index);
            String::new()
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_sort_by(raw: &str) -> LibrarySort {
    match raw {
        "date_created" => LibrarySort::DateCreated,
        "premiere_date" => LibrarySort::PremiereDate,
        "community_rating" => LibrarySort::CommunityRating,
        _ => LibrarySort::Name,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_sort_order(raw: &str) -> SortOrder {
    if raw == "desc" {
        SortOrder::Descending
    } else {
        SortOrder::Ascending
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_media_kinds(raw: &str) -> Vec<MediaKind> {
    raw.split(',')
        .filter_map(|token| match token.trim().to_ascii_lowercase().as_str() {
            "movie" => Some(MediaKind::Movie),
            "series" => Some(MediaKind::Series),
            "season" => Some(MediaKind::Season),
            "episode" => Some(MediaKind::Episode),
            "album" | "musicalbum" => Some(MediaKind::Album),
            "audio" => Some(MediaKind::Audio),
            "box_set" | "boxset" => Some(MediaKind::BoxSet),
            "playlist" => Some(MediaKind::Playlist),
            _ => None,
        })
        .collect()
}
