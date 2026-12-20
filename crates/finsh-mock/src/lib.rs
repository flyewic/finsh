//! Local HTTP mock Jellyfin server for realistic end-to-end development and tests.
//!
//! Serves real Jellyfin REST endpoints, procedural PNG artwork (posters, backdrops,
//! cast portraits), stateful watch-progress updates, Quick Connect, and `PlaybackInfo`
//! negotiation so every Finsh component runs against real HTTP traffic.

mod artwork;
mod catalog;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use thiserror::Error;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

use crate::artwork::{ArtworkKind, render_png};
use crate::catalog::{MockCatalog, MockItem, MockQuickConnect};

const SAMPLE_MP4: &[u8] = include_bytes!("../assets/sample.mp4");
const SAMPLE_TS: &[u8] = include_bytes!("../assets/sample.mpegts");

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
    while !shutdown.load(Ordering::SeqCst) {
        match server.recv_timeout(Duration::from_millis(50)) {
            Ok(Some(req)) => {
                let state = Arc::clone(state);
                let config = config.clone();
                drop(thread::spawn(move || {
                    if config.latency_ms > 0 {
                        thread::sleep(Duration::from_millis(config.latency_ms));
                    }
                    handle_request(req, &state, &config);
                }));
            }
            Ok(None) => {}
            Err(_) => break,
        }
    }
}

#[expect(clippy::too_many_lines, reason = "central HTTP route dispatch table")]
fn handle_request(mut req: Request, state: &Arc<Mutex<MockCatalog>>, config: &MockConfig) {
    let method = req.method().clone();
    let is_head = method == Method::Head;
    let is_post = method == Method::Post;
    let full_url = req.url().to_owned();
    let range_header = req
        .headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case("Range"))
        .map(|h| h.value.as_str().to_owned());
    let (path, query_str) = full_url.split_once('?').unwrap_or((full_url.as_str(), ""));
    let query = parse_query(query_str);

    if method == Method::Options {
        respond_empty(req, 204);
        return;
    }

    let mut body = String::new();
    drop(req.as_reader().read_to_string(&mut body));

    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();

    match (method, segments.as_slice()) {
        (Method::Get, ["System", "Info", "Public"]) => {
            respond_json(
                req,
                200,
                &json!({
                    "Id": "finsh-mock-server",
                    "ServerName": "Finsh Mock Server",
                    "Version": "10.10.3",
                    "QuickConnectEnabled": true
                }),
            );
        }
        (Method::Get, ["Users", "Public"]) => {
            respond_json(
                req,
                200,
                &json!([
                    { "Id": "user-alice", "Name": "Alice", "PrimaryImageTag": "tag-alice", "HasPassword": true },
                    { "Id": "user-bob", "Name": "Bob", "PrimaryImageTag": "tag-bob", "HasPassword": true },
                    { "Id": "user-kids", "Name": "Kids", "PrimaryImageTag": "tag-kids", "HasPassword": false }
                ]),
            );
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
                respond_empty(req, 204);
                return;
            }
            respond_empty(req, 404);
        }
        (Method::Post, ["_mock", "reset"]) => {
            if let Ok(mut guard) = state.lock() {
                *guard = MockCatalog::default_seed();
            }
            respond_empty(req, 204);
        }
        (Method::Get, ["Users", _user_id, "Views"]) => {
            let libs = state
                .lock()
                .map(|g| g.libraries.clone())
                .unwrap_or_default();
            respond_json(
                req,
                200,
                &json!({
                    "Items": libs,
                    "TotalRecordCount": libs.len(),
                    "StartIndex": 0
                }),
            );
        }
        (Method::Get, ["Users", _user_id, "Items", "Resume"]) => {
            let limit = parse_usize(query.get("Limit"), 12);
            let items: Vec<MockItem> = state
                .lock()
                .map(|g| {
                    g.items
                        .iter()
                        .filter(|i| i.user_data.playback_position_ticks > 0 && !i.user_data.played)
                        .take(limit)
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            respond_json(
                req,
                200,
                &json!({
                    "Items": items,
                    "TotalRecordCount": items.len(),
                    "StartIndex": 0
                }),
            );
        }
        (Method::Get, ["Shows", "NextUp"]) => {
            let limit = parse_usize(query.get("Limit"), 12);
            let items: Vec<MockItem> = state
                .lock()
                .map(|g| {
                    g.items
                        .iter()
                        .filter(|i| i.item_type == "Episode" && !i.user_data.played)
                        .take(limit)
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            respond_json(
                req,
                200,
                &json!({
                    "Items": items,
                    "TotalRecordCount": items.len(),
                    "StartIndex": 0
                }),
            );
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
            respond_json(
                req,
                200,
                &json!({
                    "Items": items,
                    "TotalRecordCount": items.len(),
                    "StartIndex": 0
                }),
            );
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
            respond_json(
                req,
                200,
                &json!({
                    "Items": items,
                    "TotalRecordCount": items.len(),
                    "StartIndex": 0
                }),
            );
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
            let items: Vec<MockItem> = state
                .lock()
                .map(|g| {
                    g.items
                        .iter()
                        .filter(|i| {
                            i.id != *item_id && matches!(i.item_type.as_str(), "Movie" | "Series")
                        })
                        .take(limit)
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            respond_json(
                req,
                200,
                &json!({
                    "Items": items,
                    "TotalRecordCount": items.len(),
                    "StartIndex": 0
                }),
            );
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
            let mut resp = Response::from_string(r#"{"id":1,"displayName":"Alice"}"#)
                .with_status_code(StatusCode(200));
            if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]) {
                resp = resp.with_header(h);
            }
            if let Ok(h) = Header::from_bytes(
                &b"Set-Cookie"[..],
                &b"connect.sid=mock-seerr-sid; Path=/; HttpOnly"[..],
            ) {
                resp = resp.with_header(h);
            }
            for h in cors_headers() {
                resp = resp.with_header(h);
            }
            drop(req.respond(resp));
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
            respond_json(req, 200, &json!({ "id": 1, "displayName": "Alice" }));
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
            respond_png(req, &render_png(item_id, kind));
        }
        (
            Method::Get,
            ["Items", item_id, "Images", "Backdrop", _] | ["Items", item_id, "Images", "Thumb"],
        ) => {
            let seed = format!("backdrop-{item_id}");
            respond_png(req, &render_png(&seed, ArtworkKind::Backdrop));
        }
        (Method::Get, ["Videos", item_id, "Trickplay", _width, tile]) => {
            let seed = format!("trickplay-{item_id}-{tile}");
            respond_png(req, &render_png(&seed, ArtworkKind::Backdrop));
        }
        (Method::Get | Method::Head, ["Videos", _item_id, file]) if file.starts_with("stream.") => {
            respond_range_bytes(
                req,
                "video/mp4",
                SAMPLE_MP4,
                range_header.as_deref(),
                is_head,
            );
        }
        (Method::Get | Method::Head, ["Audio", _item_id, "universal"]) => {
            respond_range_bytes(
                req,
                "video/mp4",
                SAMPLE_MP4,
                range_header.as_deref(),
                is_head,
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
        (Method::Get | Method::Head, ["Videos", _item_id, "seg0.ts"]) => {
            respond_range_bytes(
                req,
                "video/mp2t",
                SAMPLE_TS,
                range_header.as_deref(),
                is_head,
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
                    "Version": "10.10.7",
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
    let created = state.lock().ok().map(|mut g| {
        let id = format!("user-custom-{}", g.next_user_seq);
        g.next_user_seq += 1;
        let user = catalog::MockAdminUser {
            id,
            name,
            is_admin: false,
            is_disabled: false,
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
        .unwrap_or("New Playlist")
        .trim()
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

    respond_json(
        req,
        200,
        &json!({
            "Items": page,
            "TotalRecordCount": total,
            "StartIndex": start_index
        }),
    );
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
    let supported_containers = req_json
        .pointer("/DeviceProfile/DirectPlayProfiles/0/Container")
        .and_then(Value::as_str)
        .unwrap_or("");
    let supports_direct_play = max_bitrate.is_none()
        && supported_containers
            .split(',')
            .any(|c| c.trim().eq_ignore_ascii_case(&item.container));

    let play_session_id = format!("mock-ps-{item_id}");
    let media_source_id = format!("ms-{item_id}");
    let bitrate_q = max_bitrate.map_or_else(String::new, |bps| format!("&VideoBitrate={bps}"));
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
                "SupportsDirectStream": !supports_direct_play && max_bitrate.is_none(),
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

fn cors_headers() -> Vec<Header> {
    let mut headers = Vec::new();
    if let Ok(h) = Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]) {
        headers.push(h);
    }
    if let Ok(h) = Header::from_bytes(
        &b"Access-Control-Allow-Headers"[..],
        &b"Authorization, Content-Type, Accept, X-Api-Key, X-Emby-Token, X-Emby-Authorization"[..],
    ) {
        headers.push(h);
    }
    if let Ok(h) = Header::from_bytes(
        &b"Access-Control-Allow-Methods"[..],
        &b"GET, POST, DELETE, OPTIONS"[..],
    ) {
        headers.push(h);
    }
    if let Ok(h) = Header::from_bytes(&b"Connection"[..], &b"close"[..]) {
        headers.push(h);
    }
    headers
}

fn respond_json(req: Request, status: u16, value: &Value) {
    let body = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_owned());
    let mut resp = Response::from_string(body).with_status_code(StatusCode(status));
    if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]) {
        resp = resp.with_header(h);
    }
    for h in cors_headers() {
        resp = resp.with_header(h);
    }
    drop(req.respond(resp));
}

fn respond_text(req: Request, status: u16, content_type: &str, body: &str) {
    let mut resp = Response::from_string(body).with_status_code(StatusCode(status));
    if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], content_type.as_bytes()) {
        resp = resp.with_header(h);
    }
    for h in cors_headers() {
        resp = resp.with_header(h);
    }
    drop(req.respond(resp));
}

fn respond_png(req: Request, bytes: &[u8]) {
    let mut resp = Response::from_data(bytes.to_vec()).with_status_code(StatusCode(200));
    if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], &b"image/png"[..]) {
        resp = resp.with_header(h);
    }
    if let Ok(h) = Header::from_bytes(&b"Cache-Control"[..], &b"public, max-age=3600"[..]) {
        resp = resp.with_header(h);
    }
    for h in cors_headers() {
        resp = resp.with_header(h);
    }
    drop(req.respond(resp));
}

fn respond_empty(req: Request, status: u16) {
    let mut resp = Response::empty(StatusCode(status));
    for h in cors_headers() {
        resp = resp.with_header(h);
    }
    drop(req.respond(resp));
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "internal helper taking head_only flag"
)]
fn respond_range_bytes(
    req: Request,
    content_type: &str,
    data: &[u8],
    range_header: Option<&str>,
    head_only: bool,
) {
    let total = data.len();
    let parsed_range = range_header
        .and_then(|h| h.strip_prefix("bytes="))
        .and_then(|spec| spec.split_once('-'))
        .and_then(|(start_s, end_s)| {
            let start = start_s.trim().parse::<usize>().ok()?;
            let end = if end_s.trim().is_empty() {
                total.saturating_sub(1)
            } else {
                end_s
                    .trim()
                    .parse::<usize>()
                    .ok()?
                    .min(total.saturating_sub(1))
            };
            (start <= end && start < total).then_some((start, end))
        });

    let (status, slice, content_range) = match parsed_range {
        Some((start, end)) => {
            let slice = data.get(start..=end).unwrap_or(&[]);
            (206, slice, Some(format!("bytes {start}-{end}/{total}")))
        }
        None => (200, data, None),
    };

    let mut headers = cors_headers();
    if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], content_type.as_bytes()) {
        headers.push(h);
    }
    if let Ok(h) = Header::from_bytes(&b"Accept-Ranges"[..], &b"bytes"[..]) {
        headers.push(h);
    }
    if let Some(cr) = content_range
        && let Ok(h) = Header::from_bytes(&b"Content-Range"[..], cr.as_bytes())
    {
        headers.push(h);
    }

    if head_only {
        let resp = Response::new(
            StatusCode(status),
            headers,
            std::io::empty(),
            Some(slice.len()),
            None,
        )
        .with_chunked_threshold(usize::MAX);
        drop(req.respond(resp));
    } else {
        let mut resp = Response::from_data(slice.to_vec())
            .with_status_code(StatusCode(status))
            .with_chunked_threshold(usize::MAX);
        for h in headers {
            resp = resp.with_header(h);
        }
        drop(req.respond(resp));
    }
}
