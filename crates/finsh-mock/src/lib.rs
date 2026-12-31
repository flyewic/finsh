//! Local HTTP mock Jellyfin server for realistic end-to-end development and tests.
//!
//! Serves real Jellyfin REST endpoints, procedural PNG artwork (posters, backdrops,
//! cast portraits), stateful watch-progress updates, Quick Connect, and `PlaybackInfo`
//! negotiation so every Finsh component runs against real HTTP traffic.

mod artwork;
mod catalog;

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

use crate::artwork::{ArtworkKind, render_png};
use crate::catalog::{MockCatalog, MockItem, MockQuickConnect};

const SAMPLE_MP4: &[u8] = include_bytes!("../assets/sample.mp4");
const SAMPLE_TS: &[u8] = include_bytes!("../assets/sample.mpegts");
const MAX_WORKERS: usize = 8;
const MAX_BODY_BYTES: u64 = 1024 * 1024;
const MOCK_SERVER_VERSION: &str = "10.10.7";

/// Errors returned by [`MockJellyfinServer`].
#[derive(Debug, Error)]
pub enum MockServerError {
    /// Failed to bind TCP socket.
    #[error("failed to bind mock server on {addr}: {message}")]
    Bind {
        /// Requested socket address.
        addr: String,
        /// Underlying bind error.
        message: String,
    },
}

/// Configuration for [`MockJellyfinServer`].
#[derive(Debug, Clone)]
pub struct MockConfig {
    /// Bind address (e.g. `127.0.0.1:8096` or `127.0.0.1:0` for ephemeral test ports).
    pub bind_addr: String,
    /// Optional artificial latency added to each request in milliseconds.
    pub latency_ms: u64,
    /// Number of `GET /QuickConnect/Connect` polls before auto-approving a code (`0` = manual only).
    pub quick_connect_auto_approve_polls: u32,
}

impl Default for MockConfig {
    fn default() -> Self {
        Self {
            bind_addr: "127.0.0.1:8096".to_owned(),
            latency_ms: 0,
            quick_connect_auto_approve_polls: 2,
        }
    }
}

/// Running local HTTP mock Jellyfin server. Shuts down cleanly on [`Drop`].
#[derive(Debug)]
pub struct MockJellyfinServer {
    base_url: String,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MockJellyfinServer {
    /// Spawns the mock server on a background thread and returns its handle.
    ///
    /// # Errors
    ///
    /// Returns [`MockServerError::Bind`] if the socket cannot be bound.
    pub fn spawn(config: MockConfig) -> Result<Self, MockServerError> {
        let server = Server::http(&config.bind_addr).map_err(|err| MockServerError::Bind {
            addr: config.bind_addr.clone(),
            message: err.to_string(),
        })?;
        let base_url = match server.server_addr() {
            tiny_http::ListenAddr::IP(addr) => format!("http://{addr}"),
            #[cfg(unix)]
            tiny_http::ListenAddr::Unix(addr) => format!("http://{addr:?}"),
        };

        let shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_flag = Arc::clone(&shutdown);
        let state = Arc::new(Mutex::new(MockCatalog::default_seed()));

        let handle = thread::spawn(move || {
            serve_loop(&server, &state, &config, &shutdown_flag);
        });

        Ok(Self {
            base_url,
            shutdown,
            handle: Some(handle),
        })
    }

    /// Runs the mock server in the foreground until terminated (for CLI usage).
    ///
    /// # Errors
    ///
    /// Returns [`MockServerError::Bind`] if the socket cannot be bound.
    pub fn run_blocking(config: &MockConfig) -> Result<(), MockServerError> {
        let server = Server::http(&config.bind_addr).map_err(|err| MockServerError::Bind {
            addr: config.bind_addr.clone(),
            message: err.to_string(),
        })?;
        let shutdown = AtomicBool::new(false);
        let state = Arc::new(Mutex::new(MockCatalog::default_seed()));
        serve_loop(&server, &state, config, &shutdown);
        Ok(())
    }

    /// Returns the base URL (e.g. `http://127.0.0.1:41234`) of the running mock server.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Blocks the current thread until the background server thread exits.
    pub fn wait(mut self) {
        if let Some(handle) = self.handle.take() {
            drop(handle.join());
        }
    }
}

impl Drop for MockJellyfinServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            drop(handle.join());
        }
    }
}

fn serve_loop(
    server: &Server,
    state: &Arc<Mutex<MockCatalog>>,
    config: &MockConfig,
    shutdown: &AtomicBool,
) {
    let (tx, rx) = mpsc::sync_channel::<Request>(MAX_WORKERS * 8);
    let rx = Arc::new(Mutex::new(rx));
    let mut workers = Vec::with_capacity(MAX_WORKERS);

    for _ in 0..MAX_WORKERS {
        let worker_rx = Arc::clone(&rx);
        let worker_state = Arc::clone(state);
        let worker_config = config.clone();
        workers.push(thread::spawn(move || {
            loop {
                let req = {
                    let Ok(guard) = worker_rx.lock() else {
                        break;
                    };
                    guard.recv()
                };
                let Ok(req) = req else {
                    break;
                };
                if worker_config.latency_ms > 0 {
                    thread::sleep(Duration::from_millis(worker_config.latency_ms));
                }
                handle_request(req, &worker_state, &worker_config);
            }
        }));
    }

    while !shutdown.load(Ordering::SeqCst) {
        match server.recv_timeout(Duration::from_millis(50)) {
            Ok(Some(req)) => {
                if tx.send(req).is_err() {
                    break;
                }
            }
            Ok(None) => {}
            Err(_) => break,
        }
    }

    drop(tx);
    for worker in workers {
        drop(worker.join());
    }
}

#[derive(Debug, Clone, Copy)]
enum CorsPolicy<'a> {
    Wildcard,
    Credentialed(Option<&'a str>),
    None,
}

fn cors_policy_for<'a>(segments: &[&str], origin: Option<&'a str>) -> CorsPolicy<'a> {
    match segments {
        ["_mock", ..] => CorsPolicy::None,
        ["api", "v1", "auth", ..] => CorsPolicy::Credentialed(origin),
        _ => CorsPolicy::Wildcard,
    }
}

#[expect(clippy::too_many_lines, reason = "central HTTP route dispatch table")]
fn handle_request(mut req: Request, state: &Arc<Mutex<MockCatalog>>, config: &MockConfig) {
    let method = req.method().clone();
    let is_post = method == Method::Post;
    let full_url = req.url().to_owned();
    let range_header = req
        .headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case("Range"))
        .map(|h| h.value.as_str().to_owned());
    let origin_header = req
        .headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case("Origin"))
        .map(|h| h.value.as_str().to_owned());
    let (path, query_str) = full_url.split_once('?').unwrap_or((full_url.as_str(), ""));
    let query = parse_query(query_str);

    let decoded_segments: Vec<String> = path
        .trim_matches('/')
        .split('/')
        .map(|seg| {
            urlencoding::decode(seg).map_or_else(|_| seg.to_owned(), std::borrow::Cow::into_owned)
        })
        .collect();
    let segments: Vec<&str> = decoded_segments.iter().map(String::as_str).collect();
    let cors = cors_policy_for(&segments, origin_header.as_deref());

    if method == Method::Options {
        respond_empty_with_cors(req, 204, cors);
        return;
    }

    let mut body = String::new();
    if matches!(method, Method::Post | Method::Put | Method::Patch) {
        drop(
            req.as_reader()
                .take(MAX_BODY_BYTES)
                .read_to_string(&mut body),
        );
    }

    match (method, segments.as_slice()) {
        (Method::Get, ["System", "Info", "Public"]) => {
            respond_json(
                req,
                200,
                &json!({
                    "Id": "finsh-mock-server",
                    "ServerName": "Finsh Mock Server",
                    "Version": MOCK_SERVER_VERSION,
                    "QuickConnectEnabled": true
                }),
            );
        }
        (Method::Get, ["Users", "Public"]) => {
            let users: Vec<Value> = state
                .lock()
                .map(|g| {
                    g.admin_users
                        .iter()
                        .filter(|u| !u.is_disabled)
                        .map(|u| {
                            json!({
                                "Id": u.id,
                                "Name": u.name,
                                "PrimaryImageTag": u.primary_image_tag,
                                "HasPassword": u.has_password
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            respond_json(req, 200, &json!(users));
        }
        (Method::Post, ["Users", "AuthenticateByName"]) => {
            handle_auth_by_name(req, &body);
        }
        (Method::Post, ["QuickConnect", "Initiate"]) => {
            handle_qc_initiate(req, state);
        }
        (Method::Get, ["QuickConnect", "Connect"]) => {
            handle_qc_poll(req, state, &query, config);
        }
        (Method::Post, ["Users", "AuthenticateWithQuickConnect"]) => {
            handle_qc_auth(req, state, &body);
        }
        (Method::Post, ["_mock", "quick-connect", "approve"]) => {
            if let Some(secret) = query.get("secret")
                && let Ok(mut guard) = state.lock()
                && let Some(entry) = guard.quick_connect.get_mut(secret)
            {
                entry.authenticated = true;
                respond_empty_with_cors(req, 204, cors);
                return;
            }
            respond_empty_with_cors(req, 404, cors);
        }
        (Method::Post, ["_mock", "reset"]) => {
            if let Ok(mut guard) = state.lock() {
                *guard = MockCatalog::default_seed();
            }
            respond_empty_with_cors(req, 204, cors);
        }
        (Method::Get, ["Users", _user_id, "Views"]) => {
            let libs = state
                .lock()
                .map(|g| g.libraries.clone())
                .unwrap_or_default();
            let total = libs.len();
            respond_paged(req, &libs, total, 0);
        }
        (Method::Get, ["Users", _user_id, "Items", "Resume"]) => {
            let limit = parse_usize(query.get("Limit"), 12);
            let (items, total) = state.lock().map_or_else(
                |_| (Vec::new(), 0),
                |g| {
                    let matching: Vec<MockItem> = g
                        .items
                        .iter()
                        .filter(|i| i.user_data.playback_position_ticks > 0 && !i.user_data.played)
                        .cloned()
                        .collect();
                    let total = matching.len();
                    let page: Vec<MockItem> = matching.into_iter().take(limit).collect();
                    (page, total)
                },
            );
            respond_paged(req, &items, total, 0);
        }
        (Method::Get, ["Shows", "NextUp"]) => {
            let limit = parse_usize(query.get("Limit"), 12);
            let (items, total) = state.lock().map_or_else(
                |_| (Vec::new(), 0),
                |g| {
                    let matching: Vec<MockItem> = g
                        .items
                        .iter()
                        .filter(|i| i.item_type == "Episode" && !i.user_data.played)
                        .cloned()
                        .collect();
                    let total = matching.len();
                    let page: Vec<MockItem> = matching.into_iter().take(limit).collect();
                    (page, total)
                },
            );
            respond_paged(req, &items, total, 0);
        }
        (Method::Get, ["Users", _user_id, "Items", "Latest"]) => {
            let limit = parse_usize(query.get("Limit"), 12);
            let parent_id = query.get("ParentId").map(String::as_str);
            let mut items: Vec<MockItem> = state
                .lock()
                .map(|g| {
                    g.items
                        .iter()
                        .filter(|i| {
                            matches!(i.item_type.as_str(), "Movie" | "Series" | "MusicAlbum")
                                && parent_id.is_none_or(|pid| i.parent_library_id.as_str() == pid)
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            items.sort_by_key(|item| std::cmp::Reverse(item.date_created_order));
            items.truncate(limit);
            respond_json(req, 200, &json!(items));
        }
        (Method::Get, ["Users", _user_id, "Items"]) => {
            handle_query_items(req, state, &query);
        }
        (Method::Get, ["Users", _user_id, "Items", item_id]) => {
            let found = state
                .lock()
                .ok()
                .and_then(|g| g.items.iter().find(|i| i.id == *item_id).cloned());
            match found {
                Some(item) => {
                    let mut val = json!(item);
                    if matches!(item.item_type.as_str(), "Movie" | "Episode")
                        && let Some(obj) = val.as_object_mut()
                    {
                        let ms_id = format!("ms-{}", item.id);
                        obj.insert(
                            "Trickplay".to_owned(),
                            json!({
                                ms_id: {
                                    "320": {
                                        "Width": 320,
                                        "Height": 180,
                                        "TileWidth": 5,
                                        "TileHeight": 5,
                                        "ThumbnailCount": 25,
                                        "Interval": 5000
                                    }
                                }
                            }),
                        );
                    }
                    respond_json(req, 200, &val);
                }
                None => respond_empty(req, 404),
            }
        }
        (Method::Get, ["Shows", series_id, "Seasons"]) => {
            let items: Vec<MockItem> = state
                .lock()
                .map(|g| {
                    g.items
                        .iter()
                        .filter(|i| {
                            i.item_type == "Season" && i.series_id.as_deref() == Some(*series_id)
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            let total = items.len();
            respond_paged(req, &items, total, 0);
        }
        (Method::Get, ["Shows", series_id, "Episodes"]) => {
            let season_filter = query.get("SeasonId").map(String::as_str);
            let items: Vec<MockItem> = state
                .lock()
                .map(|g| {
                    g.items
                        .iter()
                        .filter(|i| {
                            i.item_type == "Episode"
                                && i.series_id.as_deref() == Some(*series_id)
                                && season_filter.is_none_or(|sf| i.season_id.as_deref() == Some(sf))
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            let total = items.len();
            respond_paged(req, &items, total, 0);
        }
        (Method::Post, ["Items", item_id, "PlaybackInfo"]) => {
            handle_playback_info(req, state, item_id, &body);
        }
        (
            Method::Post,
            ["Sessions", "Playing"] | ["Sessions", "Playing", "Progress" | "Stopped"],
        ) => {
            handle_playback_report(req, state, &body);
        }
        (Method::Post | Method::Delete, ["Users", _user_id, "PlayedItems", item_id]) => {
            if let Ok(mut guard) = state.lock()
                && let Some(item) = guard.items.iter_mut().find(|i| i.id == *item_id)
            {
                item.user_data.played = is_post;
                if is_post {
                    item.user_data.playback_position_ticks = 0;
                }
            }
            respond_empty(req, 200);
        }
        (Method::Post | Method::Delete, ["Users", _user_id, "FavoriteItems", item_id]) => {
            if let Ok(mut guard) = state.lock()
                && let Some(item) = guard.items.iter_mut().find(|i| i.id == *item_id)
            {
                item.user_data.is_favorite = is_post;
            }
            respond_empty(req, 200);
        }
        (Method::Get, ["Items", item_id, "Similar"]) => {
            let limit = parse_usize(query.get("Limit"), 12);
            let (items, total) = state.lock().map_or_else(
                |_| (Vec::new(), 0),
                |g| {
                    let matching: Vec<MockItem> = g
                        .items
                        .iter()
                        .filter(|i| {
                            i.id != *item_id && matches!(i.item_type.as_str(), "Movie" | "Series")
                        })
                        .cloned()
                        .collect();
                    let total = matching.len();
                    let page: Vec<MockItem> = matching.into_iter().take(limit).collect();
                    (page, total)
                },
            );
            respond_paged(req, &items, total, 0);
        }
        (Method::Get, ["MediaSegments", _item_id]) => {
            respond_json(
                req,
                200,
                &json!({
                    "Items": [
                        { "Type": "Intro", "StartTicks": 100_000_000_u64, "EndTicks": 280_000_000_u64 },
                        { "Type": "Outro", "StartTicks": 1_050_000_000_u64, "EndTicks": 1_200_000_000_u64 }
                    ]
                }),
            );
        }
        (Method::Post, ["api", "v1", "auth", "plex" | "local" | "jellyfin"]) => {
            let mut headers = response_headers(cors, Some("application/json"));
            push_header(
                &mut headers,
                "Set-Cookie",
                "connect.sid=mock-seerr-sid; Path=/; HttpOnly",
            );
            let body_bytes = br#"{"id":1,"displayName":"Alice"}"#;
            send_response(
                req,
                200,
                headers,
                Cursor::new(&body_bytes[..]),
                Some(body_bytes.len()),
            );
        }
        (
            Method::Get,
            ["api", "v1", "discover", "movies" | "tv" | "trending"] | ["api", "v1", "search"],
        ) => {
            let term = query.get("query").map(|s| s.to_lowercase());
            let mut results = vec![
                json!({
                    "id": 912_649,
                    "mediaType": "movie",
                    "title": "Project Hail Mary",
                    "releaseDate": "2026-03-20",
                    "overview": "An astronaut wakes up alone on a spacecraft with no memory of how he got there.",
                    "posterPath": "/project-hail-mary.jpg",
                    "voteAverage": 8.4,
                    "mediaInfo": { "status": 1 }
                }),
                json!({
                    "id": 139_912,
                    "mediaType": "tv",
                    "name": "Neuromancer",
                    "firstAirDate": "2026-09-01",
                    "overview": "A washed-up console cowboy is hired for one last hack.",
                    "posterPath": "/neuromancer.jpg",
                    "voteAverage": 8.2,
                    "mediaInfo": { "status": 2 }
                }),
            ];
            if let Some(q) = term {
                results.retain(|v| {
                    v.get("title")
                        .or_else(|| v.get("name"))
                        .and_then(Value::as_str)
                        .is_some_and(|t| t.to_lowercase().contains(&q))
                });
            }
            respond_json(req, 200, &json!({ "results": results }));
        }
        (Method::Get, ["api", "v1", "auth", "me"]) => {
            respond_json_with_cors(req, 200, &json!({ "id": 1, "displayName": "Alice" }), cors);
        }
        (Method::Get, ["api", "v1", "tv", tmdb_id]) => {
            let id = tmdb_id.parse::<u64>().unwrap_or(139_912);
            respond_json(
                req,
                200,
                &json!({
                    "id": id,
                    "name": "Neuromancer",
                    "posterPath": "/neuromancer.jpg",
                    "seasons": [
                        { "seasonNumber": 0, "name": "Specials", "episodeCount": 2 },
                        { "seasonNumber": 1, "name": "Season 1", "episodeCount": 10 },
                        { "seasonNumber": 2, "name": "Season 2", "episodeCount": 8 }
                    ]
                }),
            );
        }
        (Method::Get, ["api", "v1", "movie", tmdb_id]) => {
            let id = tmdb_id.parse::<u64>().unwrap_or(912_649);
            respond_json(
                req,
                200,
                &json!({
                    "id": id,
                    "title": "Project Hail Mary",
                    "posterPath": "/project-hail-mary.jpg"
                }),
            );
        }
        (Method::Post, ["api", "v1", "request"]) => {
            let req_val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let mt = req_val
                .get("mediaType")
                .and_then(Value::as_str)
                .unwrap_or("movie");
            let tmdb_id = req_val.get("mediaId").and_then(Value::as_u64).unwrap_or(0);
            let (title, poster) = if mt == "tv" {
                ("Neuromancer", "/neuromancer.jpg")
            } else {
                ("Project Hail Mary", "/project-hail-mary.jpg")
            };
            respond_json(
                req,
                201,
                &json!({
                    "id": 42,
                    "status": 2,
                    "type": mt,
                    "media": { "tmdbId": tmdb_id, "title": title, "posterPath": poster },
                    "requestedBy": { "displayName": "Alice" }
                }),
            );
        }
        (Method::Get, ["api", "v1", "request"]) => {
            respond_json(
                req,
                200,
                &json!({
                    "results": [{
                        "id": 42,
                        "status": 2,
                        "type": "movie",
                        "media": {
                            "tmdbId": 912_649,
                            "title": "Project Hail Mary",
                            "posterPath": "/project-hail-mary.jpg"
                        },
                        "requestedBy": { "displayName": "Alice" }
                    }]
                }),
            );
        }
        (Method::Get, ["Items", item_id, "Images", "Primary"]) => {
            let kind = if item_id.starts_with("p-") || item_id.starts_with("alb-") {
                ArtworkKind::Square
            } else if item_id.starts_with("ep-") {
                ArtworkKind::Backdrop
            } else {
                ArtworkKind::Poster
            };
            respond_png(req, render_png(item_id, kind));
        }
        (
            Method::Get,
            ["Items", item_id, "Images", "Backdrop", _] | ["Items", item_id, "Images", "Thumb"],
        ) => {
            let seed = format!("backdrop-{item_id}");
            respond_png(req, render_png(&seed, ArtworkKind::Backdrop));
        }
        (Method::Get, ["Videos", item_id, "Trickplay", _width, tile]) => {
            let seed = format!("trickplay-{item_id}-{tile}");
            respond_png(req, render_png(&seed, ArtworkKind::Backdrop));
        }
        (ref req_method @ (Method::Get | Method::Head), ["Videos", _item_id, file])
            if file.starts_with("stream.") =>
        {
            respond_range_bytes(
                req,
                "video/mp4",
                SAMPLE_MP4,
                range_header.as_deref(),
                req_method,
            );
        }
        (ref req_method @ (Method::Get | Method::Head), ["Audio", _item_id, "universal"]) => {
            respond_range_bytes(
                req,
                "video/mp4",
                SAMPLE_MP4,
                range_header.as_deref(),
                req_method,
            );
        }
        (Method::Get, ["Videos", item_id, "master.m3u8"]) => {
            let playlist = format!(
                "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=320x180\n/Videos/{item_id}/main.m3u8\n"
            );
            respond_text(req, 200, "application/vnd.apple.mpegurl", &playlist);
        }
        (Method::Get, ["Videos", item_id, "main.m3u8"]) => {
            let mut playlist = String::from(
                "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:4\n#EXT-X-MEDIA-SEQUENCE:0\n",
            );
            for idx in 0..30 {
                if idx > 0 {
                    playlist.push_str("#EXT-X-DISCONTINUITY\n");
                }
                playlist.push_str("#EXTINF:4.0,\n/Videos/");
                playlist.push_str(item_id);
                playlist.push_str("/seg0.ts\n");
            }
            playlist.push_str("#EXT-X-ENDLIST\n");
            respond_text(req, 200, "application/vnd.apple.mpegurl", &playlist);
        }
        (ref req_method @ (Method::Get | Method::Head), ["Videos", _item_id, "seg0.ts"]) => {
            respond_range_bytes(
                req,
                "video/mp2t",
                SAMPLE_TS,
                range_header.as_deref(),
                req_method,
            );
        }
        (Method::Get, ["Videos", _item_id, _ms_id, "Subtitles", _idx, "0", file]) => {
            let is_ass = std::path::Path::new(file)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ass"));
            let content = if is_ass {
                "[Script Info]\nScriptType: v4.00+\n[Events]\nDialogue: 0,0:00:01.00,0:00:05.00,Default,,0,0,0,,Finsh mock ASS subtitle cue\n"
            } else {
                "WEBVTT\n\n00:00:01.000 --> 00:00:05.000\nFinsh mock WebVTT subtitle cue\n"
            };
            respond_text(
                req,
                200,
                if is_ass { "text/plain" } else { "text/vtt" },
                content,
            );
        }
        (other_method, _) => {
            handle_admin_or_not_found(req, &other_method, &segments, state, &body, &query);
        }
    }
}

fn handle_admin_or_not_found(
    req: Request,
    method: &Method,
    segments: &[&str],
    state: &Arc<Mutex<MockCatalog>>,
    body: &str,
    query: &BTreeMap<String, String>,
) {
    match (method, segments) {
        (Method::Get, ["Users", "Me"]) => {
            respond_json(
                req,
                200,
                &json!({
                    "Id": "user-alice",
                    "Name": "Alice",
                    "Policy": { "IsAdministrator": true }
                }),
            );
        }
        (Method::Get, ["System", "Info"]) => {
            respond_json(
                req,
                200,
                &json!({
                    "ServerName": "Finsh Mock Server",
                    "Version": MOCK_SERVER_VERSION,
                    "OperatingSystemDisplayName": "Linux 6.12 (Mock)",
                    "CanSelfRestart": true,
                    "SupportsLibraryMonitor": true
                }),
            );
        }
        (Method::Get, ["web", "ConfigurationPages"]) => {
            respond_json(req, 200, &mock_admin_config_pages_json());
        }
        (Method::Get, ["Sessions"]) => respond_json(req, 200, &mock_admin_sessions_json()),
        (Method::Get, ["System", "ActivityLog", "Entries"]) => {
            respond_json(req, 200, &mock_admin_activity_json());
        }
        (Method::Get, ["ScheduledTasks"]) => respond_json(req, 200, &mock_admin_tasks_json()),
        (Method::Post | Method::Delete, ["ScheduledTasks", "Running", _])
        | (Method::Delete, ["Devices"])
        | (
            Method::Post,
            ["Library", "Refresh"]
            | ["System", "Restart" | "Shutdown"]
            | ["Sessions", _, "Playing", "Stop"]
            | ["Sessions", _, "Message"]
            | ["Items", _, "Refresh"]
            | ["Users", "Password"]
            | ["Users", _, "Password"],
        ) => {
            respond_empty(req, 204);
        }
        (Method::Get, ["Library", "VirtualFolders"]) => {
            let folders: Vec<Value> = state
                .lock()
                .map(|g| {
                    g.libraries
                        .iter()
                        .map(|lib| {
                            json!({
                                "Name": lib.name,
                                "ItemId": lib.id,
                                "CollectionType": lib.collection_type,
                                "Locations": [format!("/media/{}", lib.id)],
                                "RefreshStatus": "Idle"
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            respond_json(req, 200, &json!(folders));
        }
        (Method::Get, ["Plugins"]) => respond_json(req, 200, &mock_admin_plugins_json()),
        (Method::Get, ["System", "Logs"]) => respond_json(
            req,
            200,
            &json!([{
                "Name": "log_20261220.log",
                "Size": 4096,
                "DateModified": "2026-12-20T16:30:00Z"
            }]),
        ),
        (Method::Get, ["System", "Logs", "Log"]) => {
            respond_text(
                req,
                200,
                "text/plain; charset=utf-8",
                "[16:00:01] [INF] Finsh Mock Server started\n[16:12:44] [INF] Library scan completed in 2.4s\n",
            );
        }
        (Method::Get, ["Users"]) => handle_list_admin_users(req, state),
        (Method::Post, ["Users", "New"]) => handle_create_admin_user(req, state, body),
        (Method::Get, ["Users", user_id]) => handle_get_admin_user(req, state, user_id),
        (Method::Delete, ["Users", user_id]) => handle_delete_admin_user(req, state, user_id),
        (Method::Post, ["Users", user_id, "Policy"]) => {
            handle_update_admin_user_policy(req, state, user_id, body);
        }
        (Method::Get, ["Devices"]) => respond_json(req, 200, &mock_admin_devices_json()),
        (Method::Post, ["Playlists"]) => handle_create_playlist(req, state, body),
        (Method::Post, ["Playlists", playlist_id, "Items"]) => {
            handle_add_to_playlist(req, state, playlist_id, query);
        }
        _ => respond_empty(req, 404),
    }
}

fn mock_admin_config_pages_json() -> Value {
    json!([
        {
            "Name": "introskipper",
            "DisplayName": "Intro Skipper",
            "MenuSection": "server",
            "MenuIcon": "fast_forward",
            "PluginId": "c83d86bb-a1e0-4c35-a113-e2101cf4ee6b",
            "EnableInMainMenu": true
        },
        {
            "Name": "tmdb",
            "DisplayName": "TMDb Box Sets",
            "MenuSection": "plugins",
            "MenuIcon": "movie",
            "PluginId": "bc4aad2e-d3d0-4725-a5e2-fd07949e5b42",
            "EnableInMainMenu": false
        }
    ])
}

fn mock_admin_user_to_json(u: &catalog::MockAdminUser) -> Value {
    json!({
        "Id": u.id,
        "Name": u.name,
        "PrimaryImageTag": u.primary_image_tag,
        "LastActivityDate": u.last_activity_date,
        "Policy": {
            "IsAdministrator": u.is_admin,
            "IsDisabled": u.is_disabled
        }
    })
}

fn handle_list_admin_users(req: Request, state: &Arc<Mutex<MockCatalog>>) {
    let users: Vec<Value> = state
        .lock()
        .map(|g| g.admin_users.iter().map(mock_admin_user_to_json).collect())
        .unwrap_or_default();
    respond_json(req, 200, &json!(users));
}

fn handle_get_admin_user(req: Request, state: &Arc<Mutex<MockCatalog>>, user_id: &str) {
    let found = state.lock().ok().and_then(|g| {
        g.admin_users
            .iter()
            .find(|u| u.id == user_id)
            .map(mock_admin_user_to_json)
    });
    match found {
        Some(val) => respond_json(req, 200, &val),
        None => respond_empty(req, 404),
    }
}

fn handle_create_admin_user(req: Request, state: &Arc<Mutex<MockCatalog>>, body: &str) {
    let parsed: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let name = parsed
        .get("Name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("New User")
        .to_owned();
    let has_password = parsed
        .get("Password")
        .and_then(Value::as_str)
        .is_none_or(|p| !p.is_empty());
    let created = state.lock().ok().map(|mut g| {
        let id = format!("user-custom-{}", g.next_user_seq);
        g.next_user_seq = g.next_user_seq.saturating_add(1);
        let user = catalog::MockAdminUser {
            id,
            name,
            is_admin: false,
            is_disabled: false,
            has_password,
            last_activity_date: None,
            primary_image_tag: None,
        };
        let val = mock_admin_user_to_json(&user);
        g.admin_users.push(user);
        val
    });
    match created {
        Some(val) => respond_json(req, 200, &val),
        None => respond_empty(req, 500),
    }
}

fn handle_delete_admin_user(req: Request, state: &Arc<Mutex<MockCatalog>>, user_id: &str) {
    if let Ok(mut g) = state.lock() {
        g.admin_users.retain(|u| u.id != user_id);
    }
    respond_empty(req, 204);
}

fn handle_update_admin_user_policy(
    req: Request,
    state: &Arc<Mutex<MockCatalog>>,
    user_id: &str,
    body: &str,
) {
    let parsed: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    if let Ok(mut g) = state.lock()
        && let Some(user) = g.admin_users.iter_mut().find(|u| u.id == user_id)
    {
        if let Some(is_admin) = parsed.get("IsAdministrator").and_then(Value::as_bool) {
            user.is_admin = is_admin;
        }
        if let Some(is_disabled) = parsed.get("IsDisabled").and_then(Value::as_bool) {
            user.is_disabled = is_disabled;
        }
    }
    respond_empty(req, 204);
}

fn mock_admin_devices_json() -> Value {
    json!({
        "Items": [
            {
                "Id": "dev-living-room",
                "Name": "Living Room TV",
                "AppName": "Finsh",
                "AppVersion": "0.1.0",
                "LastUserName": "Alice",
                "DateLastActivity": "2026-12-20T16:10:00Z"
            },
            {
                "Id": "dev-pixel",
                "Name": "Pixel 9",
                "AppName": "Finsh",
                "AppVersion": "0.1.0",
                "LastUserName": "Bob",
                "DateLastActivity": "2026-12-20T15:18:00Z"
            }
        ]
    })
}

fn handle_create_playlist(req: Request, state: &Arc<Mutex<MockCatalog>>, body: &str) {
    let val: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let name = val
        .get("Name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("New Playlist")
        .to_owned();
    let ids: Vec<String> = val
        .get("Ids")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let created_id = state.lock().map_or_else(
        |_| "pl-1".to_owned(),
        |mut g| {
            let seq = g.next_playlist_seq;
            g.next_playlist_seq = seq.saturating_add(1);
            let id = format!("pl-custom-{seq}");
            g.items.push(catalog::collection_item(
                &id,
                &name,
                "Playlist",
                "User playlist.",
            ));
            g.collection_members.insert(id.clone(), ids);
            id
        },
    );
    respond_json(req, 200, &json!({ "Id": created_id }));
}

fn handle_add_to_playlist(
    req: Request,
    state: &Arc<Mutex<MockCatalog>>,
    playlist_id: &str,
    query: &BTreeMap<String, String>,
) {
    if let Some(raw_ids) = query.get("ids")
        && let Ok(mut g) = state.lock()
    {
        let entry = g
            .collection_members
            .entry(playlist_id.to_owned())
            .or_default();
        for id in raw_ids.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            if !entry.iter().any(|existing| existing == id) {
                entry.push(id.to_owned());
            }
        }
    }
    respond_empty(req, 204);
}

fn mock_admin_sessions_json() -> Value {
    json!([
        {
            "Id": "sess-living-room",
            "UserName": "Alice",
            "Client": "Finsh",
            "DeviceName": "Living Room TV",
            "LastActivityDate": "2026-12-20T15:10:00Z",
            "NowPlayingItem": {
                "Name": "Dune: Part Two",
                "ProductionYear": 2024,
                "RunTimeTicks": 99_600_000_000_u64
            },
            "PlayState": {
                "PositionTicks": 24_000_000_000_u64,
                "IsPaused": false,
                "PlayMethod": "DirectStream"
            }
        },
        {
            "Id": "sess-phone",
            "UserName": "Bob",
            "Client": "Finsh",
            "DeviceName": "Pixel 9",
            "LastActivityDate": "2026-12-20T15:18:00Z"
        }
    ])
}

fn mock_admin_activity_json() -> Value {
    json!({
        "Items": [
            {
                "Id": 101,
                "Name": "Alice started playing Dune: Part Two on Living Room TV",
                "ShortOverview": "DirectStream (HLS)",
                "Severity": "Information",
                "Date": "2026-12-20T15:05:00Z",
                "Type": "VideoPlayback"
            },
            {
                "Id": 100,
                "Name": "Scan Media Library completed",
                "ShortOverview": "4 libraries scanned in 2.4s",
                "Severity": "Information",
                "Date": "2026-12-20T14:00:00Z",
                "Type": "LibraryScan"
            }
        ]
    })
}

fn mock_admin_tasks_json() -> Value {
    json!([
        {
            "Id": "task-scan-library",
            "Name": "Scan Media Library",
            "Category": "Library",
            "Description": "Scans all configured libraries for new and updated files.",
            "State": "Idle",
            "LastExecutionResult": {
                "Status": "Completed",
                "EndTimeUtc": "2026-12-20T14:00:00Z"
            }
        },
        {
            "Id": "task-trickplay",
            "Name": "Generate Trickplay Images",
            "Category": "Library",
            "Description": "Generates thumbnail sprite sheets for timeline scrubbing.",
            "State": "Idle",
            "LastExecutionResult": {
                "Status": "Completed",
                "EndTimeUtc": "2026-12-20T13:30:00Z"
            }
        },
        {
            "Id": "task-intro-skipper",
            "Name": "Analyze Intro & Credit Segments",
            "Category": "Intro Skipper",
            "Description": "Detects intro and outro timestamps for TV episodes.",
            "State": "Running",
            "CurrentProgressPercentage": 64.5
        }
    ])
}

fn mock_admin_plugins_json() -> Value {
    json!([
        {
            "Id": "c83d86bb-a1e0-4c35-a113-e2101cf4ee6b",
            "Name": "Intro Skipper",
            "Version": "1.10.10.0",
            "Status": "Active",
            "Description": "Detects and skips TV intros and credits."
        },
        {
            "Id": "bc4aad2e-d3d0-4725-a5e2-fd07949e5b42",
            "Name": "TMDb Box Sets",
            "Version": "11.0.0.0",
            "Status": "Active",
            "Description": "Automatically creates movie collections from TMDb."
        }
    ])
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AuthReq {
    #[serde(default)]
    username: String,
    #[serde(default)]
    pw: String,
}

fn handle_auth_by_name(req: Request, body: &str) {
    let Ok(parsed) = serde_json::from_str::<AuthReq>(body) else {
        respond_empty(req, 400);
        return;
    };
    if parsed.username.trim().is_empty() || parsed.pw == "wrong" {
        respond_empty(req, 401);
        return;
    }
    let user_id = format!("user-{}", parsed.username.trim().to_lowercase());
    let avatar_tag = format!("avatar-{}", parsed.username.trim().to_lowercase());
    respond_json(
        req,
        200,
        &json!({
            "User": {
                "Id": user_id,
                "Name": parsed.username.trim(),
                "PrimaryImageTag": avatar_tag
            },
            "AccessToken": format!("mock-token-{}", parsed.username.trim())
        }),
    );
}

fn handle_qc_initiate(req: Request, state: &Arc<Mutex<MockCatalog>>) {
    let Ok(mut guard) = state.lock() else {
        respond_empty(req, 500);
        return;
    };
    let seq = guard.next_qc_seq;
    guard.next_qc_seq = seq.saturating_add(1);
    let secret = format!("qc-secret-{seq}");
    let code = format!("{:06}", (482_900 + seq) % 1_000_000);
    guard.quick_connect.insert(
        secret.clone(),
        MockQuickConnect {
            secret: secret.clone(),
            code: code.clone(),
            polls: 0,
            authenticated: false,
        },
    );
    respond_json(
        req,
        200,
        &json!({
            "Secret": secret,
            "Code": code,
            "Authenticated": false
        }),
    );
}

fn handle_qc_poll(
    req: Request,
    state: &Arc<Mutex<MockCatalog>>,
    query: &BTreeMap<String, String>,
    config: &MockConfig,
) {
    let Some(secret) = query.get("secret") else {
        respond_empty(req, 400);
        return;
    };
    let Ok(mut guard) = state.lock() else {
        respond_empty(req, 500);
        return;
    };
    let Some(entry) = guard.quick_connect.get_mut(secret) else {
        respond_empty(req, 404);
        return;
    };
    entry.polls = entry.polls.saturating_add(1);
    if config.quick_connect_auto_approve_polls > 0
        && entry.polls >= config.quick_connect_auto_approve_polls
    {
        entry.authenticated = true;
    }
    respond_json(
        req,
        200,
        &json!({
            "Secret": entry.secret,
            "Code": entry.code,
            "Authenticated": entry.authenticated
        }),
    );
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct QcAuthReq {
    secret: String,
}

fn handle_qc_auth(req: Request, state: &Arc<Mutex<MockCatalog>>, body: &str) {
    let Ok(parsed) = serde_json::from_str::<QcAuthReq>(body) else {
        respond_empty(req, 400);
        return;
    };
    let approved = state
        .lock()
        .ok()
        .and_then(|g| g.quick_connect.get(&parsed.secret).map(|e| e.authenticated))
        .unwrap_or(false);
    if !approved {
        respond_empty(req, 401);
        return;
    }
    respond_json(
        req,
        200,
        &json!({
            "User": { "Id": "user-quickconnect", "Name": "QuickConnectUser" },
            "AccessToken": format!("mock-qc-token-{}", parsed.secret)
        }),
    );
}

fn handle_query_items(
    req: Request,
    state: &Arc<Mutex<MockCatalog>>,
    query: &BTreeMap<String, String>,
) {
    let parent_id = query.get("ParentId").map(String::as_str);
    let person_id = query.get("PersonIds").map(String::as_str);
    let search_term = query.get("SearchTerm").map(|s| s.to_lowercase());
    let include_types: Vec<String> = query
        .get("IncludeItemTypes")
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let genre_filters: Vec<String> = query
        .get("Genres")
        .map(|raw| {
            raw.split('|')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_lowercase)
                .collect()
        })
        .unwrap_or_default();
    let is_played_filter = parse_bool_query(query, &["IsPlayed", "isPlayed"]);
    let is_favorite_filter = parse_bool_query(query, &["IsFavorite", "isFavorite"]);
    let sort_by = query.get("SortBy").map_or("SortName", String::as_str);
    let sort_order = query.get("SortOrder").map_or("Ascending", String::as_str);
    let start_index = parse_usize(query.get("StartIndex"), 0);
    let limit = parse_usize(query.get("Limit"), 40);

    let mut filtered: Vec<MockItem> = state
        .lock()
        .map(|g| {
            g.items
                .iter()
                .filter(|item| {
                    let type_ok = if include_types.is_empty() {
                        matches!(item.item_type.as_str(), "Movie" | "Series" | "MusicAlbum")
                    } else {
                        include_types
                            .iter()
                            .any(|t| t.eq_ignore_ascii_case(&item.item_type))
                    };
                    let parent_ok = parent_id.is_none_or(|pid| {
                        item.parent_library_id.as_str() == pid
                            || g.collection_members
                                .get(pid)
                                .is_some_and(|members| members.iter().any(|id| id == &item.id))
                    });
                    let search_ok = search_term.as_ref().is_none_or(|term| {
                        item.name.to_lowercase().contains(term)
                            || item
                                .overview
                                .as_ref()
                                .is_some_and(|ov| ov.to_lowercase().contains(term))
                            || item
                                .genres
                                .iter()
                                .any(|genre| genre.to_lowercase().contains(term))
                    });
                    let genre_ok = genre_filters.is_empty()
                        || item.genres.iter().any(|genre| {
                            let lower = genre.to_lowercase();
                            genre_filters.iter().any(|wanted| wanted == &lower)
                        });
                    let played_ok =
                        is_played_filter.is_none_or(|wanted| item.user_data.played == wanted);
                    let favorite_ok = is_favorite_filter
                        .is_none_or(|wanted| item.user_data.is_favorite == wanted);
                    let person_ok = person_id.is_none_or(|pid| {
                        item.people.iter().any(|person| person.id.as_str() == pid)
                    });
                    type_ok
                        && parent_ok
                        && search_ok
                        && genre_ok
                        && played_ok
                        && favorite_ok
                        && person_ok
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    sort_mock_items(&mut filtered, sort_by, sort_order);

    let total = filtered.len();
    let page: Vec<MockItem> = filtered.into_iter().skip(start_index).take(limit).collect();

    respond_paged(req, &page, total, start_index);
}

fn parse_bool_query(query: &BTreeMap<String, String>, keys: &[&str]) -> Option<bool> {
    keys.iter()
        .find_map(|k| query.get(*k))
        .and_then(|raw| match raw.as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        })
}

fn sort_mock_items(items: &mut [MockItem], sort_by: &str, sort_order: &str) {
    let descending = sort_order == "Descending";
    items.sort_by(|a, b| {
        let ord = match sort_by {
            "DateCreated" => a.date_created_order.cmp(&b.date_created_order),
            "PremiereDate" => a.production_year.cmp(&b.production_year),
            "CommunityRating" => a
                .community_rating
                .unwrap_or(0.0)
                .total_cmp(&b.community_rating.unwrap_or(0.0)),
            _ => a.name.cmp(&b.name),
        };
        if descending { ord.reverse() } else { ord }
    });
}

fn handle_playback_info(req: Request, state: &Arc<Mutex<MockCatalog>>, item_id: &str, body: &str) {
    const MOCK_SOURCE_BITRATE_BPS: u64 = 20_000_000;

    let found = state
        .lock()
        .ok()
        .and_then(|g| g.items.iter().find(|i| i.id == item_id).cloned());
    let Some(item) = found else {
        respond_empty(req, 404);
        return;
    };

    let req_json: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let max_bitrate = req_json.get("MaxStreamingBitrate").and_then(Value::as_u64);
    let bitrate_capped = max_bitrate.is_some_and(|bps| bps < MOCK_SOURCE_BITRATE_BPS);
    let supported_containers = req_json
        .pointer("/DeviceProfile/DirectPlayProfiles/0/Container")
        .and_then(Value::as_str)
        .unwrap_or("");
    let supports_direct_play = !bitrate_capped
        && supported_containers
            .split(',')
            .any(|c| c.trim().eq_ignore_ascii_case(&item.container));

    let play_session_id = format!("mock-ps-{item_id}");
    let media_source_id = format!("ms-{item_id}");
    let bitrate_q = if bitrate_capped {
        max_bitrate.map_or_else(String::new, |bps| format!("&VideoBitrate={bps}"))
    } else {
        String::new()
    };
    let transcoding_url = if supports_direct_play {
        Value::Null
    } else {
        Value::String(format!(
            "/Videos/{item_id}/master.m3u8?MediaSourceId={media_source_id}&PlaySessionId={play_session_id}{bitrate_q}"
        ))
    };

    respond_json(
        req,
        200,
        &json!({
            "PlaySessionId": play_session_id,
            "MediaSources": [{
                "Id": media_source_id,
                "Container": item.container,
                "RunTimeTicks": item.run_time_ticks,
                "SupportsDirectPlay": supports_direct_play,
                "SupportsDirectStream": !supports_direct_play && !bitrate_capped,
                "TranscodingUrl": transcoding_url,
                "MediaStreams": item.media_streams,
                "Chapters": item.chapters
            }]
        }),
    );
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ReportDto {
    item_id: String,
    #[serde(default)]
    position_ticks: u64,
}

fn handle_playback_report(req: Request, state: &Arc<Mutex<MockCatalog>>, body: &str) {
    let Ok(parsed) = serde_json::from_str::<ReportDto>(body) else {
        respond_empty(req, 400);
        return;
    };
    if let Ok(mut guard) = state.lock()
        && let Some(item) = guard.items.iter_mut().find(|i| i.id == parsed.item_id)
    {
        item.user_data.playback_position_ticks = parsed.position_ticks;
        if let Some(runtime) = item.run_time_ticks
            && runtime > 0
            && parsed.position_ticks.saturating_mul(10) >= runtime.saturating_mul(9)
        {
            item.user_data.played = true;
            item.user_data.playback_position_ticks = 0;
        }
    }
    respond_empty(req, 204);
}

fn parse_query(query: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let k_space = k.replace('+', " ");
            let v_space = v.replace('+', " ");
            let decoded_k = urlencoding::decode(&k_space)
                .map_or_else(|_| k_space.clone(), std::borrow::Cow::into_owned);
            let decoded_v = urlencoding::decode(&v_space)
                .map_or_else(|_| v_space.clone(), std::borrow::Cow::into_owned);
            map.insert(decoded_k, decoded_v);
        }
    }
    map
}

fn parse_usize(val: Option<&String>, default: usize) -> usize {
    val.and_then(|s| s.parse::<usize>().ok()).unwrap_or(default)
}

fn push_header(headers: &mut Vec<Header>, name: &str, value: &str) {
    if let Ok(h) = Header::from_bytes(name.as_bytes(), value.as_bytes()) {
        headers.push(h);
    }
}

fn response_headers(cors: CorsPolicy<'_>, content_type: Option<&str>) -> Vec<Header> {
    let mut headers = Vec::new();
    match cors {
        CorsPolicy::Wildcard => {
            push_header(&mut headers, "Access-Control-Allow-Origin", "*");
            push_header(
                &mut headers,
                "Access-Control-Allow-Headers",
                "Authorization, Content-Type, Accept, X-Api-Key, X-Emby-Token, X-Emby-Authorization",
            );
            push_header(
                &mut headers,
                "Access-Control-Allow-Methods",
                "GET, POST, DELETE, OPTIONS",
            );
        }
        CorsPolicy::Credentialed(origin) => {
            if let Some(origin) = origin {
                push_header(&mut headers, "Access-Control-Allow-Origin", origin);
                push_header(&mut headers, "Access-Control-Allow-Credentials", "true");
                push_header(&mut headers, "Vary", "Origin");
                push_header(
                    &mut headers,
                    "Access-Control-Allow-Headers",
                    "Authorization, Content-Type, Accept, X-Api-Key, X-Emby-Token, X-Emby-Authorization",
                );
                push_header(
                    &mut headers,
                    "Access-Control-Allow-Methods",
                    "GET, POST, DELETE, OPTIONS",
                );
            }
        }
        CorsPolicy::None => {}
    }
    push_header(&mut headers, "Connection", "close");
    if let Some(ct) = content_type {
        push_header(&mut headers, "Content-Type", ct);
    }
    headers
}

fn send_response<R: Read>(
    req: Request,
    status: u16,
    headers: Vec<Header>,
    body: R,
    len: Option<usize>,
) {
    let resp = Response::new(StatusCode(status), headers, body, len, None)
        .with_chunked_threshold(usize::MAX);
    drop(req.respond(resp));
}

fn respond_json_with_cors(req: Request, status: u16, value: &Value, cors: CorsPolicy<'_>) {
    let body = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_owned());
    let len = body.len();
    let headers = response_headers(cors, Some("application/json"));
    send_response(
        req,
        status,
        headers,
        Cursor::new(body.into_bytes()),
        Some(len),
    );
}

fn respond_json(req: Request, status: u16, value: &Value) {
    respond_json_with_cors(req, status, value, CorsPolicy::Wildcard);
}

fn respond_paged<T: Serialize>(req: Request, items: &[T], total: usize, start_index: usize) {
    respond_json(
        req,
        200,
        &json!({
            "Items": items,
            "TotalRecordCount": total,
            "StartIndex": start_index
        }),
    );
}

fn respond_text(req: Request, status: u16, content_type: &str, body: &str) {
    let bytes = body.as_bytes().to_vec();
    let len = bytes.len();
    let headers = response_headers(CorsPolicy::Wildcard, Some(content_type));
    send_response(req, status, headers, Cursor::new(bytes), Some(len));
}

fn respond_png(req: Request, bytes: Arc<[u8]>) {
    let len = bytes.len();
    let mut headers = response_headers(CorsPolicy::Wildcard, Some("image/png"));
    push_header(&mut headers, "Cache-Control", "public, max-age=3600");
    send_response(req, 200, headers, Cursor::new(bytes), Some(len));
}

fn respond_empty_with_cors(req: Request, status: u16, cors: CorsPolicy<'_>) {
    let headers = response_headers(cors, None);
    send_response(req, status, headers, std::io::empty(), Some(0));
}

fn respond_empty(req: Request, status: u16) {
    respond_empty_with_cors(req, status, CorsPolicy::Wildcard);
}

enum ByteRange {
    Full,
    Partial(usize, usize),
    Unsatisfiable,
}

fn parse_byte_range(range_header: Option<&str>, total: usize) -> ByteRange {
    let Some(spec) = range_header.and_then(|h| h.strip_prefix("bytes=")) else {
        return ByteRange::Full;
    };
    let first = spec.split(',').next().unwrap_or(spec).trim();
    let Some((start_raw, end_raw)) = first.split_once('-') else {
        return ByteRange::Unsatisfiable;
    };
    let start_s = start_raw.trim();
    let end_s = end_raw.trim();

    if total == 0 {
        return ByteRange::Unsatisfiable;
    }

    if start_s.is_empty() {
        let Ok(suffix) = end_s.parse::<usize>() else {
            return ByteRange::Unsatisfiable;
        };
        if suffix == 0 {
            return ByteRange::Unsatisfiable;
        }
        let start = total.saturating_sub(suffix);
        return ByteRange::Partial(start, total.saturating_sub(1));
    }

    let Ok(start) = start_s.parse::<usize>() else {
        return ByteRange::Unsatisfiable;
    };
    if start >= total {
        return ByteRange::Unsatisfiable;
    }

    let end = if end_s.is_empty() {
        total.saturating_sub(1)
    } else {
        let Ok(parsed_end) = end_s.parse::<usize>() else {
            return ByteRange::Unsatisfiable;
        };
        if parsed_end < start {
            return ByteRange::Unsatisfiable;
        }
        parsed_end.min(total.saturating_sub(1))
    };

    ByteRange::Partial(start, end)
}

fn respond_range_bytes(
    req: Request,
    content_type: &str,
    data: &'static [u8],
    range_header: Option<&str>,
    method: &Method,
) {
    let total = data.len();
    let mut headers = response_headers(CorsPolicy::Wildcard, Some(content_type));
    push_header(&mut headers, "Accept-Ranges", "bytes");

    let (status, slice): (u16, &'static [u8]) = match parse_byte_range(range_header, total) {
        ByteRange::Full => (200, data),
        ByteRange::Partial(start, end) => {
            push_header(
                &mut headers,
                "Content-Range",
                &format!("bytes {start}-{end}/{total}"),
            );
            (206, data.get(start..=end).unwrap_or(&[]))
        }
        ByteRange::Unsatisfiable => {
            push_header(&mut headers, "Content-Range", &format!("bytes */{total}"));
            send_response(req, 416, headers, std::io::empty(), Some(0));
            return;
        }
    };

    if *method == Method::Head {
        send_response(req, status, headers, std::io::empty(), Some(slice.len()));
    } else {
        send_response(req, status, headers, Cursor::new(slice), Some(slice.len()));
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::io::Write as _;
    use std::net::TcpStream;

    use super::*;

    fn spawn_test_server() -> MockJellyfinServer {
        MockJellyfinServer::spawn(MockConfig {
            bind_addr: "127.0.0.1:0".to_owned(),
            latency_ms: 0,
            quick_connect_auto_approve_polls: 2,
        })
        .expect("spawn mock server")
    }

    fn http_request(
        base_url: &str,
        method: &str,
        path: &str,
        extra_headers: &[(&str, &str)],
        body: Option<&str>,
    ) -> (u16, String, Vec<u8>) {
        let addr = base_url.strip_prefix("http://").expect("http url");
        let mut stream = TcpStream::connect(addr).expect("connect");
        let body_bytes = body.map_or(&[][..], str::as_bytes);
        let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
        for (k, v) in extra_headers {
            write!(req, "{k}: {v}\r\n").expect("format header");
        }
        if !body_bytes.is_empty() {
            write!(req, "Content-Length: {}\r\n", body_bytes.len()).expect("format content-length");
        }
        req.push_str("\r\n");
        stream.write_all(req.as_bytes()).expect("write headers");
        if !body_bytes.is_empty() {
            stream.write_all(body_bytes).expect("write body");
        }
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).expect("read response");

        let split = buf
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("header/body separator");
        let header_str = String::from_utf8_lossy(&buf[..split]).into_owned();
        let status: u16 = header_str
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|s| s.parse().ok())
            .expect("status code");
        (status, header_str, buf[split + 4..].to_vec())
    }

    #[test]
    fn system_info_versions_match() {
        let srv = spawn_test_server();
        let (s1, _, b1) = http_request(srv.base_url(), "GET", "/System/Info/Public", &[], None);
        let (s2, _, b2) = http_request(srv.base_url(), "GET", "/System/Info", &[], None);
        assert_eq!(s1, 200);
        assert_eq!(s2, 200);
        let v1: Value = serde_json::from_slice(&b1).expect("json");
        let v2: Value = serde_json::from_slice(&b2).expect("json");
        assert_eq!(v1["Version"], "10.10.7");
        assert_eq!(v2["Version"], "10.10.7");
    }

    #[test]
    fn cors_policy_for_mock_and_auth_endpoints() {
        let srv = spawn_test_server();

        let (reset_status, reset_headers, _) =
            http_request(srv.base_url(), "POST", "/_mock/reset", &[], None);
        assert_eq!(reset_status, 204);
        assert!(
            !reset_headers
                .to_lowercase()
                .contains("access-control-allow-origin")
        );

        let (auth_status, auth_headers, _) = http_request(
            srv.base_url(),
            "POST",
            "/api/v1/auth/local",
            &[("Origin", "http://localhost:3000")],
            Some("{}"),
        );
        assert_eq!(auth_status, 200);
        let lower = auth_headers.to_lowercase();
        assert!(lower.contains("access-control-allow-origin: http://localhost:3000"));
        assert!(lower.contains("access-control-allow-credentials: true"));
        assert!(lower.contains("set-cookie: connect.sid="));

        let (no_origin_status, no_origin_headers, _) = http_request(
            srv.base_url(),
            "POST",
            "/api/v1/auth/local",
            &[],
            Some("{}"),
        );
        assert_eq!(no_origin_status, 200);
        assert!(
            !no_origin_headers
                .to_lowercase()
                .contains("access-control-allow-origin")
        );
    }

    #[test]
    fn paged_endpoints_report_total_before_limit() {
        let srv = spawn_test_server();

        let (s1, _, b1) = http_request(
            srv.base_url(),
            "GET",
            "/Users/user-alice/Items/Resume?Limit=1",
            &[],
            None,
        );
        assert_eq!(s1, 200);
        let v1: Value = serde_json::from_slice(&b1).expect("json");
        assert_eq!(v1["Items"].as_array().expect("arr").len(), 1);
        assert!(v1["TotalRecordCount"].as_u64().expect("total") > 1);

        let (s2, _, b2) = http_request(srv.base_url(), "GET", "/Shows/NextUp?Limit=1", &[], None);
        assert_eq!(s2, 200);
        let v2: Value = serde_json::from_slice(&b2).expect("json");
        assert_eq!(v2["Items"].as_array().expect("arr").len(), 1);
        assert!(v2["TotalRecordCount"].as_u64().expect("total") > 1);

        let (s3, _, b3) = http_request(
            srv.base_url(),
            "GET",
            "/Items/mov-dune-part-two/Similar?Limit=1",
            &[],
            None,
        );
        assert_eq!(s3, 200);
        let v3: Value = serde_json::from_slice(&b3).expect("json");
        assert_eq!(v3["Items"].as_array().expect("arr").len(), 1);
        assert!(v3["TotalRecordCount"].as_u64().expect("total") > 1);
    }

    #[test]
    fn public_users_unified_with_admin_users() {
        let srv = spawn_test_server();

        let (s1, _, b1) = http_request(srv.base_url(), "GET", "/Users/Public", &[], None);
        assert_eq!(s1, 200);
        let initial_users: Vec<Value> = serde_json::from_slice(&b1).expect("json");
        assert_eq!(initial_users.len(), 3);
        assert_eq!(initial_users[0]["PrimaryImageTag"], "avatar-alice");
        assert_eq!(initial_users[2]["Name"], "Kids");
        assert_eq!(initial_users[2]["HasPassword"], false);

        let (s2, _, created_body) = http_request(
            srv.base_url(),
            "POST",
            "/Users/New",
            &[("Content-Type", "application/json")],
            Some(r#"{"Name":"Charlie","Password":"secret"}"#),
        );
        assert_eq!(s2, 200);
        let created: Value = serde_json::from_slice(&created_body).expect("json");
        let new_id = created["Id"].as_str().expect("id");

        let (_, _, b3) = http_request(srv.base_url(), "GET", "/Users/Public", &[], None);
        let after_create: Vec<Value> = serde_json::from_slice(&b3).expect("json");
        assert_eq!(after_create.len(), 4);

        let (s4, _, _) = http_request(
            srv.base_url(),
            "DELETE",
            &format!("/Users/{new_id}"),
            &[],
            None,
        );
        assert_eq!(s4, 204);

        let (_, _, b5) = http_request(srv.base_url(), "GET", "/Users/Public", &[], None);
        let after_delete: Vec<Value> = serde_json::from_slice(&b5).expect("json");
        assert_eq!(after_delete.len(), 3);
    }

    #[test]
    fn percent_decoded_path_segments_work() {
        let srv = spawn_test_server();
        let (status, _, body) = http_request(
            srv.base_url(),
            "GET",
            "/Users/user-alice/Items/mov%2Ddune%2Dpart%2Dtwo",
            &[],
            None,
        );
        assert_eq!(status, 200);
        let item: Value = serde_json::from_slice(&body).expect("json");
        assert_eq!(item["Id"], "mov-dune-part-two");
    }

    #[test]
    fn range_requests_follow_rfc9110() {
        let srv = spawn_test_server();
        let total = SAMPLE_MP4.len();

        let (s1, h1, b1) = http_request(
            srv.base_url(),
            "GET",
            "/Videos/mov-dune-part-two/stream.mp4",
            &[("Range", "bytes=0-15")],
            None,
        );
        assert_eq!(s1, 206);
        assert_eq!(b1.len(), 16);
        assert!(h1.contains(&format!("Content-Range: bytes 0-15/{total}")));

        let (s2, h2, b2) = http_request(
            srv.base_url(),
            "GET",
            "/Videos/mov-dune-part-two/stream.mp4",
            &[("Range", "bytes=-16")],
            None,
        );
        assert_eq!(s2, 206);
        assert_eq!(b2.len(), 16);
        assert!(h2.contains(&format!(
            "Content-Range: bytes {}-{}/{total}",
            total - 16,
            total - 1
        )));

        let (s3, h3, b3) = http_request(
            srv.base_url(),
            "GET",
            "/Videos/mov-dune-part-two/stream.mp4",
            &[("Range", "bytes=999999999-")],
            None,
        );
        assert_eq!(s3, 416);
        assert_eq!(b3, Vec::<u8>::new());
        assert!(h3.contains(&format!("Content-Range: bytes */{total}")));
    }

    #[test]
    fn whitespace_playlist_name_falls_back_to_default() {
        let srv = spawn_test_server();
        let (create_status, _, body) = http_request(
            srv.base_url(),
            "POST",
            "/Playlists",
            &[("Content-Type", "application/json")],
            Some(r#"{"Name":"   ","Ids":[]}"#),
        );
        assert_eq!(create_status, 200);
        let created: Value = serde_json::from_slice(&body).expect("json");
        let id = created["Id"].as_str().expect("id");

        let (get_status, _, item_body) = http_request(
            srv.base_url(),
            "GET",
            &format!("/Users/user-alice/Items/{id}"),
            &[],
            None,
        );
        assert_eq!(get_status, 200);
        let item: Value = serde_json::from_slice(&item_body).expect("json");
        assert_eq!(item["Name"], "New Playlist");
    }

    #[test]
    fn season_is_not_favorite_and_artwork_is_cached() {
        let cat = MockCatalog::default_seed();
        for item in &cat.items {
            if item.item_type == "Season" {
                assert!(!item.user_data.is_favorite);
            }
        }
        let a = render_png("cache-test-seed", ArtworkKind::Poster);
        let b = render_png("cache-test-seed", ArtworkKind::Poster);
        assert!(Arc::ptr_eq(&a, &b));
    }
}
