//! Shared JSON encoding, blocking worker pool, and engine-dispatch helpers for `finsh-native`.

#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashSet;
use std::fmt::Display;
#[cfg(not(target_arch = "wasm32"))]
use std::future::Future;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::pin::Pin;
#[cfg(all(target_os = "linux", not(target_arch = "wasm32")))]
use std::process::Command;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex, OnceLock, RwLock, mpsc};
#[cfg(not(target_arch = "wasm32"))]
use std::task::{Context, Poll, Waker};
#[cfg(not(target_arch = "wasm32"))]
use std::thread;

#[cfg(all(target_os = "linux", not(target_arch = "wasm32")))]
use finsh_core::LinuxGStreamerCaps;
#[cfg(not(target_arch = "wasm32"))]
use finsh_core::{ClientIdentity, DeviceProfile, ItemId, ServerProfile, UserId};
#[cfg(not(target_arch = "wasm32"))]
use finsh_engine::{
    AuthResult, HttpJellyfinClient, HttpRatingsClient, HttpSeerrClient, NativeEngine,
    resolve_server_profile_with_api,
};
use serde::Serialize;

#[cfg(not(target_arch = "wasm32"))]
use crate::SessionMeta;

#[cfg(target_arch = "wasm32")]
pub(crate) const WASM_UNAVAILABLE: &str = "native http client is not available on wasm32";

#[derive(Serialize)]
#[serde(tag = "ok")]
enum BridgeResult<T: Serialize> {
    #[serde(rename = "true")]
    Ok { data: T },
    #[serde(rename = "false")]
    Err { error: String },
}

pub(crate) fn encode_ok<T: Serialize>(data: T) -> String {
    serde_json::to_string(&BridgeResult::Ok { data })
        .unwrap_or_else(|err| encode_err(err.to_string()))
}

pub(crate) fn encode_err(error: impl Into<String>) -> String {
    serde_json::to_string(&BridgeResult::<()>::Err {
        error: error.into(),
    })
    .unwrap_or_else(|_err| "{\"ok\":\"false\",\"error\":\"serialization failed\"}".to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn encode_result<T: Serialize, E: Display>(res: Result<T, E>) -> String {
    match res {
        Ok(data) => encode_ok(data),
        Err(err) => encode_err(err.to_string()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct BlockingSlot {
    result: Option<String>,
    waker: Option<Waker>,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct BlockingFuture {
    slot: Arc<Mutex<BlockingSlot>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Future for BlockingFuture {
    type Output = String;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let Ok(mut guard) = self.slot.lock() else {
            return Poll::Ready(encode_err("internal lock poisoned"));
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
fn blocking_pool() -> Option<&'static Mutex<mpsc::Sender<BlockingJob>>> {
    static POOL: OnceLock<Option<Mutex<mpsc::Sender<BlockingJob>>>> = OnceLock::new();
    POOL.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<BlockingJob>();
        let rx = Arc::new(Mutex::new(rx));
        let mut spawned = 0usize;
        for idx in 0..WORKER_POOL_SIZE {
            let worker_rx = Arc::clone(&rx);
            let res = thread::Builder::new()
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
                        drop(std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)));
                    }
                });
            if res.is_ok() {
                spawned += 1;
            }
        }
        (spawned > 0).then(|| Mutex::new(tx))
    })
    .as_ref()
}

#[cfg(not(target_arch = "wasm32"))]
fn complete_slot(slot: &Mutex<BlockingSlot>, value: String) {
    let waker = if let Ok(mut guard) = slot.lock() {
        guard.result = Some(value);
        guard.waker.take()
    } else {
        None
    };
    if let Some(w) = waker {
        w.wake();
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct ImagePrefetchQueue {
    tx: mpsc::SyncSender<(Arc<Mutex<NativeEngine>>, String, String)>,
    in_flight: Arc<Mutex<HashSet<String>>>,
}

#[cfg(not(target_arch = "wasm32"))]
fn image_prefetch_queue() -> Option<&'static ImagePrefetchQueue> {
    static QUEUE: OnceLock<Option<ImagePrefetchQueue>> = OnceLock::new();
    QUEUE
        .get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel::<(Arc<Mutex<NativeEngine>>, String, String)>(64);
            let rx = Arc::new(Mutex::new(rx));
            let in_flight = Arc::new(Mutex::new(HashSet::<String>::new()));
            let mut spawned = 0usize;
            for idx in 0..2usize {
                let worker_rx = Arc::clone(&rx);
                let worker_in_flight = Arc::clone(&in_flight);
                let res = thread::Builder::new()
                    .name(format!("finsh-img-{idx}"))
                    .spawn(move || {
                        loop {
                            let item = {
                                let Ok(guard) = worker_rx.lock() else {
                                    break;
                                };
                                match guard.recv() {
                                    Ok(item) => item,
                                    Err(_) => break,
                                }
                            };
                            let (engine, key, url) = item;
                            let run =
                                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                    let api = {
                                        let Ok(guard) = engine.lock() else {
                                            return;
                                        };
                                        guard.clone_http_client()
                                    };
                                    if let Ok((bytes, ext)) = api.fetch_image_bytes(&url)
                                        && let Ok(mut guard) = engine.lock()
                                    {
                                        drop(guard.save_image_bytes(&key, ext, &bytes));
                                    }
                                }));
                            drop(run);
                            if let Ok(mut set) = worker_in_flight.lock() {
                                set.remove(&key);
                            }
                        }
                    });
                if res.is_ok() {
                    spawned += 1;
                }
            }
            (spawned > 0).then_some(ImagePrefetchQueue { tx, in_flight })
        })
        .as_ref()
}

/// Enqueues a non-blocking, deduplicated background image download into the local disk cache.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn enqueue_image_prefetch(engine: Arc<Mutex<NativeEngine>>, key: String, url: String) {
    let Some(queue) = image_prefetch_queue() else {
        return;
    };
    let Ok(mut set) = queue.in_flight.lock() else {
        return;
    };
    if !set.insert(key.clone()) {
        return;
    }
    if let Err(
        mpsc::TrySendError::Full((_, key, _)) | mpsc::TrySendError::Disconnected((_, key, _)),
    ) = queue.tx.try_send((engine, key, url))
    {
        set.remove(&key);
    }
}

/// Builds a deterministic immutable cache key for a tagged Jellyfin artwork URL.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn image_cache_key(
    server_id: &str,
    item_id: &str,
    kind: &str,
    tag: &str,
    max_width: u32,
) -> String {
    format!("{server_id}:{item_id}:{kind}:{tag}:{max_width}")
}

/// Runs a blocking JSON-producing closure on the shared fixed-size I/O worker pool
/// without blocking the UI thread. Panics, pool send failures, and lock poisoning
/// always resolve the returned future with a JSON error instead of hanging.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn offload_blocking<F>(work: F) -> BlockingFuture
where
    F: FnOnce() -> String + Send + 'static,
{
    let slot = Arc::new(Mutex::new(BlockingSlot {
        result: None,
        waker: None,
    }));
    let worker_slot = Arc::clone(&slot);
    let job: BlockingJob = Box::new(move || {
        let value = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
            Ok(v) => v,
            Err(_) => encode_err("internal worker error"),
        };
        complete_slot(&worker_slot, value);
    });
    let sent = blocking_pool()
        .and_then(|pool| pool.lock().ok())
        .is_some_and(|tx| tx.send(job).is_ok());
    if !sent {
        complete_slot(&slot, encode_err("internal worker pool unavailable"));
    }
    BlockingFuture { slot }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn snapshot_api(engine: &Mutex<NativeEngine>) -> Result<HttpJellyfinClient, String> {
    let guard = engine
        .lock()
        .map_err(|_poisoned| "engine lock poisoned".to_owned())?;
    Ok(guard.clone_http_client())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn snapshot_creds(
    engine: &Mutex<NativeEngine>,
) -> Result<(HttpJellyfinClient, ServerProfile, UserId, String), String> {
    let guard = engine
        .lock()
        .map_err(|_poisoned| "engine lock poisoned".to_owned())?;
    let (server, user_id, token) = guard.active_credentials().map_err(|err| err.to_string())?;
    Ok((guard.clone_http_client(), server, user_id, token))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn snapshot_seerr(engine: &Mutex<NativeEngine>) -> Result<HttpSeerrClient, String> {
    let guard = engine
        .lock()
        .map_err(|_poisoned| "engine lock poisoned".to_owned())?;
    guard
        .seerr_client()
        .ok_or_else(|| "seerr is not configured".to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn snapshot_ratings(engine: &Mutex<NativeEngine>) -> Result<HttpRatingsClient, String> {
    let guard = engine
        .lock()
        .map_err(|_poisoned| "engine lock poisoned".to_owned())?;
    Ok(guard.ratings_client())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn run_engine_blocking<F>(
    engine: Result<Arc<Mutex<NativeEngine>>, String>,
    work: F,
) -> String
where
    F: FnOnce(&mut NativeEngine) -> String + Send + 'static,
{
    let engine = match engine {
        Ok(e) => e,
        Err(err) => return encode_err(err),
    };
    offload_blocking(move || {
        let Ok(mut guard) = engine.lock() else {
            return encode_err("engine lock poisoned");
        };
        work(&mut guard)
    })
    .await
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn run_with_public_server<F>(
    engine: Result<Arc<Mutex<NativeEngine>>, String>,
    server_id: &'static str,
    raw_url: String,
    work: F,
) -> String
where
    F: FnOnce(&HttpJellyfinClient, &ServerProfile) -> String + Send + 'static,
{
    let engine = match engine {
        Ok(e) => e,
        Err(err) => return encode_err(err),
    };
    offload_blocking(move || {
        let profile = match ServerProfile::new(server_id, "Server", raw_url) {
            Ok(p) => p,
            Err(err) => return encode_err(err.to_string()),
        };
        let api = match snapshot_api(&engine) {
            Ok(a) => a,
            Err(err) => return encode_err(err),
        };
        work(&api, &profile)
    })
    .await
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn run_with_creds<F>(
    engine: Result<Arc<Mutex<NativeEngine>>, String>,
    work: F,
) -> String
where
    F: FnOnce(&HttpJellyfinClient, &ServerProfile, &UserId, &str) -> String + Send + 'static,
{
    let engine = match engine {
        Ok(e) => e,
        Err(err) => return encode_err(err),
    };
    offload_blocking(move || {
        let (api, server, user_id, token) = match snapshot_creds(&engine) {
            Ok(c) => c,
            Err(err) => return encode_err(err),
        };
        work(&api, &server, &user_id, &token)
    })
    .await
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn run_with_seerr<F>(
    engine: Result<Arc<Mutex<NativeEngine>>, String>,
    work: F,
) -> String
where
    F: FnOnce(&HttpSeerrClient) -> String + Send + 'static,
{
    let engine = match engine {
        Ok(e) => e,
        Err(err) => return encode_err(err),
    };
    offload_blocking(move || {
        let client = match snapshot_seerr(&engine) {
            Ok(c) => c,
            Err(err) => return encode_err(err),
        };
        work(&client)
    })
    .await
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn install_seerr_auth<F, E>(
    engine: Result<Arc<Mutex<NativeEngine>>, String>,
    authenticate: F,
) -> String
where
    F: FnOnce() -> Result<HttpSeerrClient, E> + Send + 'static,
    E: Display,
{
    let engine = match engine {
        Ok(e) => e,
        Err(err) => return encode_err(err),
    };
    offload_blocking(move || {
        let expected_key = {
            let Ok(guard) = engine.lock() else {
                return encode_err("engine lock poisoned");
            };
            guard.active_seerr_key()
        };
        let client = match authenticate() {
            Ok(c) => c,
            Err(err) => return encode_err(err.to_string()),
        };
        let Ok(mut guard) = engine.lock() else {
            return encode_err("engine lock poisoned");
        };
        encode_result(
            guard
                .install_seerr_client(&expected_key, client)
                .map(|()| true),
        )
    })
    .await
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn finish_auth_blocking<F, E>(
    engine: Result<Arc<Mutex<NativeEngine>>, String>,
    meta: Arc<RwLock<SessionMeta>>,
    raw_url: String,
    authenticate: F,
) -> String
where
    F: FnOnce(&HttpJellyfinClient, &ServerProfile) -> Result<AuthResult, E> + Send + 'static,
    E: Display,
{
    let engine = match engine {
        Ok(e) => e,
        Err(err) => return encode_err(err),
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
        let server = resolve_server_profile_with_api(&api, profile);
        let auth = match authenticate(&api, &server) {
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

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn with_server_meta(
    meta: &RwLock<SessionMeta>,
    f: impl FnOnce(&ServerProfile, Option<&str>) -> String,
) -> String {
    let Ok(guard) = meta.read() else {
        return String::new();
    };
    let Some(server) = &guard.server else {
        return String::new();
    };
    f(server, guard.access_token.as_deref())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_positive_u64(raw: f64, label: &str) -> Result<u64, String> {
    if raw.is_finite() && raw >= 1.0 && raw.fract() == 0.0 && raw < 18_446_744_073_709_551_616.0 {
        #[expect(
            clippy::as_conversions,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "validated finite positive integral JS number within u64 range"
        )]
        {
            Ok(raw as u64)
        }
    } else {
        Err(format!("invalid {label}"))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn parse_csv_item_ids(csv: &str) -> Vec<ItemId> {
    csv.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| ItemId(s.to_owned()))
        .collect()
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
pub(crate) fn device_profile_for_host(platform: &str) -> DeviceProfile {
    #[cfg(target_os = "linux")]
    if platform == "linux" {
        return DeviceProfile::for_linux(linux_gstreamer_caps());
    }
    DeviceProfile::for_platform(platform)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn resolve_data_dir(hint: &str) -> PathBuf {
    #[cfg(target_os = "linux")]
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("finsh");
    }
    let trimmed = hint.trim();
    if !trimmed.is_empty() {
        return PathBuf::from(trimmed);
    }
    default_data_dir()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn resolve_cache_dir(hint: &str, data_dir: &std::path::Path) -> PathBuf {
    #[cfg(target_os = "linux")]
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("finsh");
    }
    let trimmed = hint.trim();
    if !trimmed.is_empty() {
        return PathBuf::from(trimmed);
    }
    default_cache_dir(data_dir)
}

#[cfg(not(target_arch = "wasm32"))]
fn default_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA")
            && !local.is_empty()
        {
            return PathBuf::from(local).join("finsh");
        }
        if let Ok(roaming) = std::env::var("APPDATA")
            && !roaming.is_empty()
        {
            return PathBuf::from(roaming).join("finsh");
        }
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home).join("Library/Application Support/finsh");
    }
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
fn default_cache_dir(data_dir: &std::path::Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home).join("Library/Caches/finsh");
    }
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("finsh");
    }
    #[cfg(all(
        unix,
        not(target_os = "macos"),
        not(target_os = "ios"),
        not(target_os = "android")
    ))]
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home).join(".cache/finsh");
    }
    data_dir.join("cache")
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn default_identity() -> ClientIdentity {
    ClientIdentity {
        client: "Finsh".to_owned(),
        device: std::env::consts::OS.to_owned(),
        device_id: format!("finsh-{}", std::env::consts::OS),
        version: env!("CARGO_PKG_VERSION").to_owned(),
    }
}

#[cfg(test)]
mod tests {
    #[cfg(not(target_arch = "wasm32"))]
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    fn block_on_future(mut fut: BlockingFuture) -> String {
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        loop {
            if let Poll::Ready(val) = Pin::new(&mut fut).poll(&mut cx) {
                return val;
            }
            thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn parse_positive_u64_rejects_fractions_and_invalid_values() {
        assert_eq!(parse_positive_u64(1.0, "id"), Ok(1));
        assert_eq!(parse_positive_u64(42_000.0, "id"), Ok(42_000));
        assert!(parse_positive_u64(0.0, "id").is_err());
        assert!(parse_positive_u64(-5.0, "id").is_err());
        assert!(parse_positive_u64(1.5, "id").is_err());
        assert!(parse_positive_u64(0.5, "id").is_err());
        assert!(parse_positive_u64(f64::NAN, "id").is_err());
        assert!(parse_positive_u64(f64::INFINITY, "id").is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn offload_blocking_resolves_with_error_when_work_panics() {
        let res = block_on_future(offload_blocking(|| -> String {
            panic!("boom");
        }));
        assert!(res.contains("\"ok\":\"false\""), "got: {res}");
        assert!(res.contains("internal worker error"), "got: {res}");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn parse_csv_item_ids_trims_and_skips_empty() {
        let ids = parse_csv_item_ids(" a, , b ,c ");
        assert_eq!(
            ids,
            vec![
                ItemId("a".to_owned()),
                ItemId("b".to_owned()),
                ItemId("c".to_owned())
            ]
        );
    }
}
