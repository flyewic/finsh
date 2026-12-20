//! NSH native module (`nshm`) bridging Finsh's Rust core/engine to TSX views.
//!
//! TypeScript declarations are generated into `.nsh/types/finsh-native.d.ts`
//! from the `#[native_module]`, `#[module]`, `#[class]`, and `#[component]`
//! items registered here.

#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

use finsh_core::{
    ClientIdentity, DeviceProfile, ItemId, LibraryQuery, LibrarySort, PlaybackReport,
    PlaybackRequest, ServerProfile, SortOrder,
};
#[cfg(not(target_arch = "wasm32"))]
use finsh_engine::NativeEngine;
use nsh_core::prelude::*;
use serde::Serialize;

/// Exports the `finsh-native` NSH module to TSX.
#[native_module("finsh-native")]
fn native(registry: &mut Registry) {
    registry.module::<FinshMeta>().class::<FinshSession>();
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

    /// Returns the baseline device profile as JSON for inspection and debugging.
    pub fn baseline_device_profile_json(name: String) -> String {
        let profile = DeviceProfile::baseline(name);
        serde_json::to_string(&profile).unwrap_or_default()
    }
}

/// Stateful bridge handle owned by the TSX UI.
#[derive(Debug)]
#[class]
pub struct FinshSession {
    server_url: Option<String>,
    username: Option<String>,
    #[cfg(not(target_arch = "wasm32"))]
    engine: Option<NativeEngine>,
}

impl Default for FinshSession {
    fn default() -> Self {
        Self::new()
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "nsh #[class] FFI methods take owned String values from QuickJS"
)]
#[class]
impl FinshSession {
    /// Creates an unauthenticated [`FinshSession`] backed by the native engine.
    pub fn new() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let engine = NativeEngine::open_native(default_identity(), &default_data_dir()).ok();
        Self {
            server_url: None,
            username: None,
            #[cfg(not(target_arch = "wasm32"))]
            engine,
        }
    }

    /// Records the active server URL if valid; returns whether it was accepted.
    pub fn set_server_url(&mut self, raw: String) -> bool {
        match ServerProfile::new("active", "Server", raw) {
            Ok(profile) => {
                self.server_url = Some(profile.base_url);
                true
            }
            Err(_) => false,
        }
    }

    /// Returns the currently configured server URL, or an empty string if unset.
    #[getter]
    pub fn server_url(&self) -> String {
        self.server_url.clone().unwrap_or_default()
    }

    /// Returns the signed-in username, or an empty string when signed out.
    #[getter]
    pub fn username(&self) -> String {
        self.username.clone().unwrap_or_default()
    }

    /// Returns whether a user session is active.
    #[getter]
    pub fn is_signed_in(&self) -> bool {
        self.username.is_some()
    }

    /// Probes a Jellyfin server's public metadata (`GET /System/Info/Public`).
    pub fn probe_server_json(&self, raw_url: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &self.engine else {
                return encode_err("native engine unavailable");
            };
            let profile = match ServerProfile::new("probe", "Server", raw_url) {
                Ok(p) => p,
                Err(err) => return encode_err(err.to_string()),
            };
            match engine.probe_server(&profile) {
                Ok(info) => encode_ok(info),
                Err(err) => encode_err(err.to_string()),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = raw_url;
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Signs into a Jellyfin server with username and password.
    pub fn sign_in_json(&mut self, raw_url: String, username: String, password: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &mut self.engine else {
                return encode_err("native engine unavailable");
            };
            let profile = match ServerProfile::new("active", "Server", raw_url) {
                Ok(p) => p,
                Err(err) => return encode_err(err.to_string()),
            };
            match engine.sign_in(profile, &username, &password) {
                Ok(summary) => {
                    self.server_url = Some(summary.server.base_url.clone());
                    self.username = Some(summary.username.clone());
                    encode_ok(summary)
                }
                Err(err) => encode_err(err.to_string()),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (raw_url, username, password);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Initiates a Quick Connect challenge on the given server URL.
    pub fn initiate_quick_connect_json(&self, raw_url: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &self.engine else {
                return encode_err("native engine unavailable");
            };
            let profile = match ServerProfile::new("active", "Server", raw_url) {
                Ok(p) => p,
                Err(err) => return encode_err(err.to_string()),
            };
            match engine.initiate_quick_connect(&profile) {
                Ok(state) => encode_ok(state),
                Err(err) => encode_err(err.to_string()),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = raw_url;
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Polls a Quick Connect challenge by its `secret`.
    pub fn poll_quick_connect_json(&self, raw_url: String, secret: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &self.engine else {
                return encode_err("native engine unavailable");
            };
            let profile = match ServerProfile::new("active", "Server", raw_url) {
                Ok(p) => p,
                Err(err) => return encode_err(err.to_string()),
            };
            match engine.poll_quick_connect(&profile, &secret) {
                Ok(state) => encode_ok(state),
                Err(err) => encode_err(err.to_string()),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (raw_url, secret);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Exchanges an approved Quick Connect `secret` for an active session.
    pub fn complete_quick_connect_json(&mut self, raw_url: String, secret: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &mut self.engine else {
                return encode_err("native engine unavailable");
            };
            let profile = match ServerProfile::new("active", "Server", raw_url) {
                Ok(p) => p,
                Err(err) => return encode_err(err.to_string()),
            };
            match engine.complete_quick_connect(profile, &secret) {
                Ok(summary) => {
                    self.server_url = Some(summary.server.base_url.clone());
                    self.username = Some(summary.username.clone());
                    encode_ok(summary)
                }
                Err(err) => encode_err(err.to_string()),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (raw_url, secret);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Signs out of the active session and clears stored credentials.
    pub fn sign_out(&mut self) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(engine) = &mut self.engine
            && let Err(err) = engine.sign_out()
        {
            return encode_err(err.to_string());
        }
        self.username = None;
        encode_ok(true)
    }

    /// Loads Home hub rows (libraries, Continue Watching, Next Up, Recently Added) as JSON.
    pub fn load_home_hub_json(&mut self, row_limit: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &mut self.engine else {
                return encode_err("native engine unavailable");
            };
            let limit = usize::try_from(row_limit).unwrap_or(12);
            match engine.load_home_hub(limit) {
                Ok(hub) => encode_ok(hub),
                Err(err) => encode_err(err.to_string()),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = row_limit;
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Queries paginated library items or search results as JSON.
    pub fn query_items_json(
        &self,
        parent_id: String,
        search_term: String,
        sort_by: String,
        sort_order: String,
        start_index: u32,
        limit: u32,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &self.engine else {
                return encode_err("native engine unavailable");
            };
            let query = LibraryQuery {
                parent_id: (!parent_id.is_empty()).then_some(ItemId(parent_id)),
                search_term: (!search_term.is_empty()).then_some(search_term),
                sort_by: match sort_by.as_str() {
                    "date_created" => LibrarySort::DateCreated,
                    "premiere_date" => LibrarySort::PremiereDate,
                    "community_rating" => LibrarySort::CommunityRating,
                    _ => LibrarySort::Name,
                },
                sort_order: if sort_order == "desc" {
                    SortOrder::Descending
                } else {
                    SortOrder::Ascending
                },
                start_index,
                limit,
            };
            match engine.query_items(&query) {
                Ok(page) => encode_ok(page),
                Err(err) => encode_err(err.to_string()),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (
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

    /// Fetches full item metadata and stream tracks as JSON.
    pub fn get_item_detail_json(&self, item_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &self.engine else {
                return encode_err("native engine unavailable");
            };
            match engine.get_item_detail(&ItemId(item_id)) {
                Ok(detail) => encode_ok(detail),
                Err(err) => encode_err(err.to_string()),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = item_id;
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Returns a primary poster image URL for `item_id` on the active server.
    pub fn primary_image_url(&self, item_id: String, tag: String, max_width: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &self.engine else {
                return String::new();
            };
            let tag_opt = (!tag.is_empty()).then_some(tag.as_str());
            let width_opt = (max_width > 0).then_some(max_width);
            engine
                .primary_image_url(&ItemId(item_id), tag_opt, width_opt)
                .unwrap_or_default()
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (item_id, tag, max_width);
            String::new()
        }
    }

    /// Returns a backdrop image URL for `item_id` on the active server.
    pub fn backdrop_image_url(&self, item_id: String, tag: String, max_width: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &self.engine else {
                return String::new();
            };
            let tag_opt = (!tag.is_empty()).then_some(tag.as_str());
            let width_opt = (max_width > 0).then_some(max_width);
            engine
                .backdrop_image_url(&ItemId(item_id), tag_opt, width_opt)
                .unwrap_or_default()
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (item_id, tag, max_width);
            String::new()
        }
    }

    /// Lists seasons for a TV series as JSON.
    pub fn get_seasons_json(&self, series_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &self.engine else {
                return encode_err("native engine unavailable");
            };
            match engine.get_seasons(&ItemId(series_id)) {
                Ok(seasons) => encode_ok(seasons),
                Err(err) => encode_err(err.to_string()),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = series_id;
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Lists episodes for a TV series (pass empty `season_id` for all seasons) as JSON.
    pub fn get_episodes_json(&self, series_id: String, season_id: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &self.engine else {
                return encode_err("native engine unavailable");
            };
            let season = (!season_id.is_empty()).then_some(ItemId(season_id));
            match engine.get_episodes(&ItemId(series_id), season.as_ref()) {
                Ok(episodes) => encode_ok(episodes),
                Err(err) => encode_err(err.to_string()),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (series_id, season_id);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Negotiates a playable stream (`PlaybackPlan`) via Jellyfin `PlaybackInfo`.
    /// Pass negative `audio_index` / `subtitle_index` for server defaults.
    pub fn resolve_playback_json(
        &self,
        item_id: String,
        platform: String,
        start_position_ms: f64,
        audio_index: i32,
        subtitle_index: i32,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &self.engine else {
                return encode_err("native engine unavailable");
            };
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
            let request = PlaybackRequest {
                item_id: ItemId(item_id),
                device_profile: DeviceProfile::for_platform(&platform),
                start_position_ms: start_ms,
                audio_stream_index: u32::try_from(audio_index).ok(),
                subtitle_stream_index: u32::try_from(subtitle_index).ok(),
            };
            match engine.resolve_playback(&request) {
                Ok(plan) => encode_ok(plan),
                Err(err) => encode_err(err.to_string()),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (
                item_id,
                platform,
                start_position_ms,
                audio_index,
                subtitle_index,
            );
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Reports playback lifecycle (`"start"`, `"progress"`, or `"stopped"`) using a JSON-encoded `PlaybackReport`.
    pub fn report_playback_json(&self, event: String, report_json: String) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &self.engine else {
                return encode_err("native engine unavailable");
            };
            let report: PlaybackReport = match serde_json::from_str(&report_json) {
                Ok(r) => r,
                Err(err) => return encode_err(format!("invalid playback report: {err}")),
            };
            let res = match event.as_str() {
                "start" => engine.report_playback_start(&report),
                "progress" => engine.report_playback_progress(&report),
                "stopped" => engine.report_playback_stopped(&report),
                other => return encode_err(format!("unknown playback event `{other}`")),
            };
            match res {
                Ok(()) => encode_ok(true),
                Err(err) => encode_err(err.to_string()),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (event, report_json);
            encode_err("native http client is not available on wasm32")
        }
    }

    /// Returns an external subtitle URL for the active server.
    pub fn subtitle_url(
        &self,
        item_id: String,
        media_source_id: String,
        stream_index: u32,
        format: String,
    ) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &self.engine else {
                return String::new();
            };
            engine
                .subtitle_url(&ItemId(item_id), &media_source_id, stream_index, &format)
                .unwrap_or_default()
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (item_id, media_source_id, stream_index, format);
            String::new()
        }
    }

    /// Returns a trickplay sprite tile URL for timeline scrubbing previews.
    pub fn trickplay_tile_url(&self, item_id: String, width: u32, tile_index: u32) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(engine) = &self.engine else {
                return String::new();
            };
            engine
                .trickplay_tile_url(&ItemId(item_id), width, tile_index)
                .unwrap_or_default()
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (item_id, width, tile_index);
            String::new()
        }
    }
}
