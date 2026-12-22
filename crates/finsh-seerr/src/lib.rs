//! Seerr / Jellyseerr / Overseerr `/api/v1/*` client for Finsh.

#[cfg(not(target_arch = "wasm32"))]
use std::collections::{HashMap, HashSet};
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
const MAX_ERROR_BODY_BYTES: u64 = 16 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const MAX_JSON_BYTES: u64 = 16 * 1024 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const MAX_SUMMARY_CACHE_ENTRIES: usize = 512;

use finsh_core::{SeerrItem, SeerrMediaType, SeerrRequest, SeerrSeason, SeerrStatus};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors returned by Seerr API operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SeerrError {
    /// Invalid or missing Seerr server URL.
    #[error("invalid seerr url: {0}")]
    InvalidUrl(String),
    /// Seerr rejected the API key or session (HTTP 401).
    #[error("seerr authentication failed")]
    Unauthorized,
    /// Seerr denied the request due to permissions or quota (HTTP 403).
    #[error("seerr forbidden: {0}")]
    Forbidden(String),
    /// Network transport error.
    #[error("seerr network error: {0}")]
    Network(String),
    /// Unexpected response payload.
    #[error("seerr protocol error: {0}")]
    Protocol(String),
}

/// Authentication credential for a Seerr / Jellyseerr / Overseerr instance.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum SeerrAuth {
    /// Admin or user API key (`X-Api-Key` header).
    ApiKey(String),
    /// Session cookie (`connect.sid=...`) returned by Plex, Local, or Jellyfin login.
    SessionCookie(String),
}

impl fmt::Debug for SeerrAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ApiKey(_) => f.debug_tuple("ApiKey").field(&"[REDACTED]").finish(),
            Self::SessionCookie(_) => f.debug_tuple("SessionCookie").field(&"[REDACTED]").finish(),
        }
    }
}

/// Connection configuration for a Seerr / Jellyseerr / Overseerr instance.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeerrConfig {
    /// Base URL without trailing slash (e.g. `https://seerr.example.com`).
    pub base_url: String,
    /// Authentication credential (API key or `connect.sid` session cookie).
    pub auth: SeerrAuth,
    /// Signed-in user display name, if known.
    #[serde(default)]
    pub display_name: Option<String>,
}

impl fmt::Debug for SeerrConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SeerrConfig")
            .field("base_url", &self.base_url)
            .field("auth", &self.auth)
            .field("display_name", &self.display_name)
            .finish()
    }
}

/// Plex OAuth PIN challenge used for "Sign in with Plex" on Seerr.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlexPin {
    /// Numeric Plex PIN ID for polling.
    pub id: u64,
    /// Short PIN code shown to the user.
    pub code: String,
    /// Browser authorization URL (`https://app.plex.tv/auth#?...`).
    pub auth_url: String,
    /// Populated once the user approves the PIN on `plex.tv`.
    pub auth_token: Option<String>,
}

impl fmt::Debug for PlexPin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlexPin")
            .field("id", &self.id)
            .field("code", &self.code)
            .field("auth_url", &self.auth_url)
            .field(
                "auth_token",
                &self.auth_token.as_ref().map(|_| "[REDACTED]"),
            )
            .finish()
    }
}

impl SeerrConfig {
    /// Validates and normalizes a [`SeerrConfig`] using an API key.
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError::InvalidUrl`] if `base_url` is not a valid `http://` or `https://` URL.
    pub fn new(base_url: impl AsRef<str>, api_key: impl Into<String>) -> Result<Self, SeerrError> {
        Self::with_auth(base_url, SeerrAuth::ApiKey(api_key.into()))
    }

    /// Validates and normalizes a [`SeerrConfig`] with an explicit [`SeerrAuth`] credential.
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError::InvalidUrl`] if `base_url` is not a valid `http://` or `https://` URL.
    pub fn with_auth(base_url: impl AsRef<str>, auth: SeerrAuth) -> Result<Self, SeerrError> {
        let base_url = validate_base_url(base_url.as_ref())?;
        Ok(Self {
            base_url,
            auth,
            display_name: None,
        })
    }
}

/// Discover feed category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoverKind {
    /// Popular movies.
    Movies,
    /// Popular TV series.
    Tv,
    /// Trending across movies and TV.
    Trending,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum SeerrMediaKind {
    Movie,
    Tv,
}

#[cfg(not(target_arch = "wasm32"))]
impl From<SeerrMediaType> for SeerrMediaKind {
    fn from(kind: SeerrMediaType) -> Self {
        match kind {
            SeerrMediaType::Movie => Self::Movie,
            SeerrMediaType::Tv => Self::Tv,
        }
    }
}

/// Native HTTP Seerr client backed by `ureq`.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
pub struct HttpSeerrClient {
    agent: ureq::Agent,
    config: SeerrConfig,
    summary_cache: Arc<Mutex<HashMap<(SeerrMediaKind, u64), SeerrTitleSummary>>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl HttpSeerrClient {
    /// Creates a new [`HttpSeerrClient`] for `config`.
    pub fn new(config: SeerrConfig) -> Self {
        Self {
            agent: default_agent().clone(),
            config,
            summary_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Fetches a discover feed (`movies`, `tv`, or `trending`).
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError`] on transport, auth, or protocol failure.
    pub fn discover(&self, kind: DiscoverKind, page: u32) -> Result<Vec<SeerrItem>, SeerrError> {
        let path = match kind {
            DiscoverKind::Movies => "discover/movies",
            DiscoverKind::Tv => "discover/tv",
            DiscoverKind::Trending => "discover/trending",
        };
        let url = format!(
            "{}/api/v1/{path}?page={}",
            self.config.base_url,
            page.max(1)
        );
        let resp: SearchEnvelopeDto = self.get_json(&url)?;
        Ok(resp
            .results
            .into_iter()
            .filter_map(ResultItemDto::into_seerr_item)
            .collect())
    }

    /// Searches Seerr across movies and TV shows.
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError`] on transport, auth, or protocol failure.
    pub fn search(&self, query: &str, page: u32) -> Result<Vec<SeerrItem>, SeerrError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let encoded = urlencoding::encode(trimmed);
        let url = format!(
            "{}/api/v1/search?query={encoded}&page={}",
            self.config.base_url,
            page.max(1)
        );
        let resp: SearchEnvelopeDto = self.get_json(&url)?;
        Ok(resp
            .results
            .into_iter()
            .filter_map(ResultItemDto::into_seerr_item)
            .collect())
    }

    /// Submits a media request (`POST /api/v1/request`).
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError`] on transport, auth, or protocol failure.
    pub fn request_media(
        &self,
        media_type: SeerrMediaType,
        tmdb_id: u64,
        seasons: &[u32],
    ) -> Result<SeerrRequest, SeerrError> {
        let url = format!("{}/api/v1/request", self.config.base_url);
        let media_type_str = match media_type {
            SeerrMediaType::Movie => "movie",
            SeerrMediaType::Tv => "tv",
        };
        let seasons_field = match media_type {
            SeerrMediaType::Tv if seasons.is_empty() => Some(SeasonsField::All("all")),
            SeerrMediaType::Tv => Some(SeasonsField::Specific(seasons)),
            SeerrMediaType::Movie => None,
        };
        let body = RequestMediaBody {
            media_type: media_type_str,
            media_id: tmdb_id,
            seasons: seasons_field,
        };
        let dto: RequestItemDto = self.post_json(&url, &body)?;
        Ok(dto.into_request())
    }

    /// Lists existing requests (`GET /api/v1/request`), enriching missing title/poster via TMDB details.
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError`] on transport, auth, or protocol failure.
    pub fn list_requests(&self, take: u32) -> Result<Vec<SeerrRequest>, SeerrError> {
        let url = format!(
            "{}/api/v1/request?take={}",
            self.config.base_url,
            take.max(1)
        );
        let resp: RequestsEnvelopeDto = self.get_json(&url)?;
        let mut out: Vec<SeerrRequest> = resp
            .results
            .into_iter()
            .map(RequestItemDto::into_request)
            .collect();
        let mut missing_this_call: HashSet<(SeerrMediaKind, u64)> = HashSet::new();
        for req in out.iter_mut().take(20) {
            if (req.title.is_none() || req.poster_url.is_none()) && req.tmdb_id > 0 {
                let key = (SeerrMediaKind::from(req.media_type), req.tmdb_id);
                let cached = {
                    let guard = self
                        .summary_cache
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    guard.get(&key).cloned()
                };
                let summary = if let Some(hit) = cached {
                    Some(hit)
                } else if missing_this_call.contains(&key) {
                    None
                } else if let Ok(fetched) = self.fetch_media_summary(req.media_type, req.tmdb_id) {
                    let mut guard = self
                        .summary_cache
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    if guard.len() >= MAX_SUMMARY_CACHE_ENTRIES {
                        guard.clear();
                    }
                    guard.insert(key, fetched.clone());
                    Some(fetched)
                } else {
                    missing_this_call.insert(key);
                    None
                };
                if let Some(meta) = summary {
                    if req.title.is_none() {
                        req.title = meta.title;
                    }
                    if req.poster_url.is_none() {
                        req.poster_url = meta.poster_url;
                    }
                }
            }
        }
        Ok(out)
    }

    /// Lists seasons for a TV series (`GET /api/v1/tv/{tmdb_id}`) for the season picker.
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError`] on transport, auth, or protocol failure.
    pub fn get_tv_seasons(&self, tmdb_id: u64) -> Result<Vec<SeerrSeason>, SeerrError> {
        let url = format!("{}/api/v1/tv/{tmdb_id}", self.config.base_url);
        let dto: TvDetailsDto = self.get_json(&url)?;
        Ok(dto
            .seasons
            .into_iter()
            .filter(|s| s.season_number > 0)
            .map(|s| SeerrSeason {
                season_number: s.season_number,
                name: s.name,
                episode_count: s.episode_count,
            })
            .collect())
    }

    /// Fetches the current Seerr user's display name (`GET /api/v1/auth/me`).
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError`] on transport or auth failure.
    pub fn fetch_me_display_name(&self) -> Result<Option<String>, SeerrError> {
        let url = format!("{}/api/v1/auth/me", self.config.base_url);
        let dto: AuthMeDto = self.get_json(&url)?;
        Ok(dto.best_display_name())
    }

    fn fetch_media_summary(
        &self,
        media_type: SeerrMediaType,
        tmdb_id: u64,
    ) -> Result<SeerrTitleSummary, SeerrError> {
        let kind = match media_type {
            SeerrMediaType::Movie => "movie",
            SeerrMediaType::Tv => "tv",
        };
        let url = format!("{}/api/v1/{kind}/{tmdb_id}", self.config.base_url);
        let dto: MediaSummaryDto = self.get_json(&url)?;
        Ok(SeerrTitleSummary {
            title: dto.title.or(dto.name),
            poster_url: dto.poster_path.and_then(normalize_poster_url),
        })
    }

    /// Initiates a Plex OAuth PIN (`POST https://plex.tv/api/v2/pins?strong=true`).
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError`] if `plex.tv` is unreachable or returns invalid JSON.
    pub fn initiate_plex_pin(client_id: &str) -> Result<PlexPin, SeerrError> {
        let agent = default_agent();
        let mut resp = agent
            .post("https://plex.tv/api/v2/pins?strong=true")
            .header("Accept", "application/json")
            .header("X-Plex-Product", "Finsh")
            .header("X-Plex-Client-Identifier", client_id)
            .send_empty()
            .map_err(|err| SeerrError::Network(err.to_string()))?;
        let dto: PlexPinDto = decode_seerr(&mut resp)?;
        Ok(dto.into_pin(client_id))
    }

    /// Polls a Plex OAuth PIN (`GET https://plex.tv/api/v2/pins/{pin_id}`).
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError`] on network or protocol errors.
    pub fn poll_plex_pin(client_id: &str, pin_id: u64) -> Result<PlexPin, SeerrError> {
        let agent = default_agent();
        let url = format!("https://plex.tv/api/v2/pins/{pin_id}");
        let mut resp = agent
            .get(&url)
            .header("Accept", "application/json")
            .header("X-Plex-Product", "Finsh")
            .header("X-Plex-Client-Identifier", client_id)
            .call()
            .map_err(|err| SeerrError::Network(err.to_string()))?;
        let dto: PlexPinDto = decode_seerr(&mut resp)?;
        Ok(dto.into_pin(client_id))
    }

    /// Exchanges a Plex `auth_token` for a Seerr `connect.sid` session (`POST /api/v1/auth/plex`).
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError`] on invalid URL, auth failure, or missing session cookie.
    pub fn authenticate_plex(base_url: &str, plex_token: &str) -> Result<Self, SeerrError> {
        Self::authenticate_session(
            base_url,
            "/api/v1/auth/plex",
            &PlexAuthBody {
                auth_token: plex_token,
            },
        )
    }

    /// Signs into Seerr with a local email and password (`POST /api/v1/auth/local`).
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError`] on invalid URL, auth failure, or missing session cookie.
    pub fn authenticate_local(
        base_url: &str,
        email: &str,
        password: &str,
    ) -> Result<Self, SeerrError> {
        Self::authenticate_session(
            base_url,
            "/api/v1/auth/local",
            &LocalAuthBody { email, password },
        )
    }

    /// Signs into Seerr using Jellyfin credentials (`POST /api/v1/auth/jellyfin`).
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError`] on invalid URL, auth failure, or missing session cookie.
    pub fn authenticate_jellyfin(
        base_url: &str,
        username: &str,
        password: &str,
    ) -> Result<Self, SeerrError> {
        Self::authenticate_session(
            base_url,
            "/api/v1/auth/jellyfin",
            &JellyfinAuthBody { username, password },
        )
    }

    fn authenticate_session<B: Serialize>(
        base_url: &str,
        path: &str,
        body: &B,
    ) -> Result<Self, SeerrError> {
        let trimmed = validate_base_url(base_url)?;
        let url = format!("{trimmed}{path}");
        let (cookie, display_name) = post_for_session_auth(&url, body)?;
        let mut cfg = SeerrConfig::with_auth(trimmed, SeerrAuth::SessionCookie(cookie))?;
        cfg.display_name = display_name;
        Ok(Self::new(cfg))
    }

    /// Returns the active [`SeerrConfig`] (for persisting credentials in `finsh-vault`).
    pub fn config(&self) -> &SeerrConfig {
        &self.config
    }

    fn get_json<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<T, SeerrError> {
        let req = apply_auth(
            self.agent.get(url).header("Accept", "application/json"),
            &self.config.auth,
        );
        let mut resp = req
            .call()
            .map_err(|err| SeerrError::Network(err.to_string()))?;
        decode_seerr(&mut resp)
    }

    fn post_json<B: Serialize, T: serde::de::DeserializeOwned>(
        &self,
        url: &str,
        body: &B,
    ) -> Result<T, SeerrError> {
        let payload =
            serde_json::to_string(body).map_err(|err| SeerrError::Protocol(err.to_string()))?;
        let req = apply_auth(
            self.agent
                .post(url)
                .header("Accept", "application/json")
                .header("Content-Type", "application/json"),
            &self.config.auth,
        );
        let mut resp = req
            .send(payload)
            .map_err(|err| SeerrError::Network(err.to_string()))?;
        decode_seerr(&mut resp)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn default_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let cfg = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .max_redirects(0)
            .build();
        ureq::Agent::new_with_config(cfg)
    })
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RequestMediaBody<'a> {
    media_type: &'a str,
    media_id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    seasons: Option<SeasonsField<'a>>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Serialize)]
#[serde(untagged)]
enum SeasonsField<'a> {
    All(&'a str),
    Specific(&'a [u32]),
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlexAuthBody<'a> {
    auth_token: &'a str,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Serialize)]
struct LocalAuthBody<'a> {
    email: &'a str,
    password: &'a str,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Serialize)]
struct JellyfinAuthBody<'a> {
    username: &'a str,
    password: &'a str,
}

fn validate_base_url(raw: &str) -> Result<String, SeerrError> {
    if raw.chars().any(char::is_control) {
        return Err(SeerrError::InvalidUrl(raw.to_owned()));
    }
    let trimmed = raw.trim().trim_end_matches('/');
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| SeerrError::InvalidUrl(raw.to_owned()))?;
    if trimmed
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, '?' | '#'))
    {
        return Err(SeerrError::InvalidUrl(raw.to_owned()));
    }
    let authority = rest.split('/').next().unwrap_or("");
    let host = authority.split(':').next().unwrap_or("");
    if authority.is_empty() || host.is_empty() {
        return Err(SeerrError::InvalidUrl(raw.to_owned()));
    }
    Ok(trimmed.to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
fn apply_auth<B>(req: ureq::RequestBuilder<B>, auth: &SeerrAuth) -> ureq::RequestBuilder<B> {
    match auth {
        SeerrAuth::ApiKey(key) if !key.is_empty() => req.header("X-Api-Key", key),
        SeerrAuth::SessionCookie(cookie) if !cookie.is_empty() => req.header("Cookie", cookie),
        SeerrAuth::ApiKey(_) | SeerrAuth::SessionCookie(_) => req,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn check_seerr_status(resp: &mut ureq::http::Response<ureq::Body>) -> Result<(), SeerrError> {
    let status = resp.status().as_u16();
    if status == 401 {
        drop(
            resp.body_mut()
                .with_config()
                .limit(MAX_ERROR_BODY_BYTES)
                .read_to_vec(),
        );
        return Err(SeerrError::Unauthorized);
    }
    if status == 403 {
        let text = resp
            .body_mut()
            .with_config()
            .limit(MAX_ERROR_BODY_BYTES)
            .read_to_string()
            .unwrap_or_default();
        return Err(SeerrError::Forbidden(extract_seerr_message(&text)));
    }
    if !(200..300).contains(&status) {
        let text = resp
            .body_mut()
            .with_config()
            .limit(MAX_ERROR_BODY_BYTES)
            .read_to_string()
            .unwrap_or_default();
        return Err(SeerrError::Protocol(format!("HTTP {status}: {text}")));
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn post_for_session_auth<B: Serialize>(
    url: &str,
    body: &B,
) -> Result<(String, Option<String>), SeerrError> {
    let agent = default_agent();
    let payload =
        serde_json::to_string(body).map_err(|err| SeerrError::Protocol(err.to_string()))?;
    let mut resp = agent
        .post(url)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .send(payload)
        .map_err(|err| SeerrError::Network(err.to_string()))?;
    check_seerr_status(&mut resp)?;
    let cookie = resp
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|raw| raw.split(';').next())
        .find(|pair| pair.starts_with("connect.sid="))
        .map(ToOwned::to_owned)
        .ok_or_else(|| SeerrError::Protocol("missing connect.sid session cookie".to_owned()))?;
    let resp_bytes = resp
        .body_mut()
        .with_config()
        .limit(MAX_JSON_BYTES)
        .read_to_vec()
        .unwrap_or_default();
    let display_name = serde_json::from_slice::<AuthMeDto>(&resp_bytes)
        .ok()
        .and_then(AuthMeDto::best_display_name);
    Ok((cookie, display_name))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlexPinDto {
    id: u64,
    code: String,
    #[serde(default)]
    auth_token: Option<String>,
}

impl PlexPinDto {
    fn into_pin(self, client_id: &str) -> PlexPin {
        let auth_url = format!(
            "https://app.plex.tv/auth#?clientID={}&code={}&context%5Bdevice%5D%5Bproduct%5D=Finsh",
            urlencoding::encode(client_id),
            urlencoding::encode(&self.code)
        );
        PlexPin {
            id: self.id,
            code: self.code,
            auth_url,
            auth_token: self.auth_token,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn decode_seerr<T: serde::de::DeserializeOwned>(
    resp: &mut ureq::http::Response<ureq::Body>,
) -> Result<T, SeerrError> {
    check_seerr_status(resp)?;
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(MAX_JSON_BYTES)
        .read_to_vec()
        .map_err(|err| SeerrError::Network(err.to_string()))?;
    serde_json::from_slice(&bytes).map_err(|err| SeerrError::Protocol(err.to_string()))
}

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

fn extract_seerr_message(body: &str) -> String {
    #[derive(Deserialize)]
    struct ErrBody {
        #[serde(default)]
        message: Option<String>,
        #[serde(default)]
        error: Option<String>,
    }
    if let Ok(parsed) = serde_json::from_str::<ErrBody>(body)
        && let Some(msg) = parsed
            .message
            .or(parsed.error)
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
    {
        return msg;
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        "permission denied".to_owned()
    } else {
        trimmed.to_owned()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchEnvelopeDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    results: Vec<ResultItemDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResultItemDto {
    id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    media_type: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    release_date: Option<String>,
    #[serde(default)]
    first_air_date: Option<String>,
    #[serde(default)]
    overview: Option<String>,
    #[serde(default)]
    poster_path: Option<String>,
    #[serde(default)]
    vote_average: Option<f32>,
    #[serde(default)]
    media_info: Option<MediaInfoDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MediaInfoDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    status: u8,
}

impl ResultItemDto {
    fn into_seerr_item(self) -> Option<SeerrItem> {
        let media_type = match self.media_type.as_str() {
            "movie" => SeerrMediaType::Movie,
            "tv" => SeerrMediaType::Tv,
            "" => {
                if self.title.is_some() {
                    SeerrMediaType::Movie
                } else if self.name.is_some() {
                    SeerrMediaType::Tv
                } else {
                    return None;
                }
            }
            _ => return None,
        };
        let title = self.title.or(self.name)?;
        let year = self
            .release_date
            .or(self.first_air_date)
            .and_then(|d| d.get(0..4).and_then(|y| y.parse::<u16>().ok()));
        let poster_url = self.poster_path.and_then(normalize_poster_url);
        let status = map_seerr_status(self.media_info.map_or(1, |m| m.status));
        Some(SeerrItem {
            tmdb_id: self.id,
            media_type,
            title,
            year,
            overview: self.overview,
            poster_url,
            rating: self.vote_average,
            status,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestsEnvelopeDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    results: Vec<RequestItemDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestItemDto {
    id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    status: u8,
    #[serde(
        rename = "type",
        default,
        deserialize_with = "deserialize_null_default"
    )]
    media_type: String,
    #[serde(default)]
    media: Option<RequestMediaDto>,
    #[serde(default)]
    requested_by: Option<RequestUserDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestMediaDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    tmdb_id: u64,
    #[serde(default)]
    status: Option<u8>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    poster_path: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestUserDto {
    #[serde(default)]
    display_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthMeDto {
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    plex_username: Option<String>,
    #[serde(default)]
    jellyfin_username: Option<String>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    email: Option<String>,
}

impl AuthMeDto {
    fn best_display_name(self) -> Option<String> {
        [
            self.display_name,
            self.plex_username,
            self.jellyfin_username,
            self.username,
            self.email,
        ]
        .into_iter()
        .flatten()
        .find(|s| !s.trim().is_empty())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TvDetailsDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    seasons: Vec<TvSeasonDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TvSeasonDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    season_number: u32,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    episode_count: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MediaSummaryDto {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    poster_path: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
struct SeerrTitleSummary {
    title: Option<String>,
    poster_url: Option<String>,
}

fn normalize_poster_url(path: String) -> Option<String> {
    if path.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    if path.starts_with('/') && !path.starts_with("//") {
        Some(format!("https://image.tmdb.org/t/p/w500{path}"))
    } else if path.starts_with("https://image.tmdb.org/") {
        Some(path)
    } else {
        None
    }
}

impl RequestItemDto {
    fn into_request(self) -> SeerrRequest {
        let media_type = if self.media_type == "tv" {
            SeerrMediaType::Tv
        } else {
            SeerrMediaType::Movie
        };
        let (tmdb_id, media_status, title, poster_url) = match self.media {
            Some(m) => (
                m.tmdb_id,
                m.status,
                m.title.or(m.name),
                m.poster_path.and_then(normalize_poster_url),
            ),
            None => (0, None, None, None),
        };
        SeerrRequest {
            id: self.id,
            tmdb_id,
            media_type,
            title,
            poster_url,
            status: map_request_status(self.status, media_status),
            requested_by: self.requested_by.and_then(|u| u.display_name),
        }
    }
}

/// Maps Seerr `MediaInfo.status` codes (`1` unknown, `2` pending, `3` processing,
/// `4` partially available, `5` available).
const fn map_seerr_status(code: u8) -> SeerrStatus {
    match code {
        2 => SeerrStatus::Pending,
        3 => SeerrStatus::Processing,
        4 => SeerrStatus::PartiallyAvailable,
        5 => SeerrStatus::Available,
        _ => SeerrStatus::Unknown,
    }
}

/// Maps Seerr `MediaRequest.status` codes (`1` pending approval, `2` approved,
/// `3` declined, `4` failed, `5` completed), falling through to `media.status`
/// when an approved request is already partially or fully available.
const fn map_request_status(request_status: u8, media_status: Option<u8>) -> SeerrStatus {
    match request_status {
        1 => SeerrStatus::Pending,
        2 => match media_status {
            Some(4) => SeerrStatus::PartiallyAvailable,
            Some(5) => SeerrStatus::Available,
            _ => SeerrStatus::Processing,
        },
        3 | 4 => SeerrStatus::Declined,
        5 => SeerrStatus::Available,
        _ => SeerrStatus::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_seerr_search_result_and_status() {
        let json = r#"{
            "results": [{
                "id": 693134,
                "mediaType": "movie",
                "title": "Dune: Part Two",
                "releaseDate": "2024-02-27",
                "overview": "Follow the mythic journey...",
                "posterPath": "/poster.jpg",
                "voteAverage": 8.4,
                "mediaInfo": { "status": 5 }
            }]
        }"#;
        let dto: SearchEnvelopeDto = serde_json::from_str(json).expect("valid seerr dto");
        let item = dto
            .results
            .into_iter()
            .next()
            .and_then(ResultItemDto::into_seerr_item)
            .expect("seerr item");
        assert_eq!(item.tmdb_id, 693_134);
        assert_eq!(item.year, Some(2024));
        assert_eq!(item.status, SeerrStatus::Available);
    }

    #[test]
    fn maps_media_request_status_codes_separately_from_media_info() {
        assert_eq!(map_request_status(1, None), SeerrStatus::Pending);
        assert_eq!(map_request_status(2, None), SeerrStatus::Processing);
        assert_eq!(map_request_status(2, Some(3)), SeerrStatus::Processing);
        assert_eq!(
            map_request_status(2, Some(4)),
            SeerrStatus::PartiallyAvailable
        );
        assert_eq!(map_request_status(2, Some(5)), SeerrStatus::Available);
        assert_eq!(map_request_status(3, None), SeerrStatus::Declined);
        assert_eq!(map_request_status(4, None), SeerrStatus::Declined);
        assert_eq!(map_request_status(5, None), SeerrStatus::Available);
        assert_eq!(map_request_status(0, None), SeerrStatus::Unknown);
        assert_eq!(
            serde_json::to_string(&SeerrStatus::Declined).expect("serialize declined"),
            "\"declined\""
        );
    }

    #[test]
    fn extracts_seerr_forbidden_message() {
        assert_eq!(
            extract_seerr_message(r#"{"message":"Movie request quota exceeded."}"#),
            "Movie request quota exceeded."
        );
        assert_eq!(
            extract_seerr_message(r#"{"error":"Missing REQUEST permission"}"#),
            "Missing REQUEST permission"
        );
        assert_eq!(extract_seerr_message("   "), "permission denied");
    }

    #[test]
    fn validates_base_url_strictly() {
        assert_eq!(
            validate_base_url(" https://seerr.example.com/ ").expect("valid"),
            "https://seerr.example.com"
        );
        assert!(validate_base_url("https://").is_err());
        assert!(validate_base_url("https:///path").is_err());
        assert!(validate_base_url("https://:5055").is_err());
        assert!(validate_base_url("https://seerr.local?foo=1").is_err());
        assert!(validate_base_url("https://seerr.local#frag").is_err());
        assert!(validate_base_url("https://seerr.local/a b").is_err());
        assert!(validate_base_url("https://seerr.local/\n").is_err());
    }

    #[test]
    fn normalizes_only_safe_poster_urls() {
        assert_eq!(
            normalize_poster_url("/abc.jpg".to_owned()).as_deref(),
            Some("https://image.tmdb.org/t/p/w500/abc.jpg")
        );
        assert_eq!(
            normalize_poster_url("https://image.tmdb.org/t/p/original/abc.jpg".to_owned())
                .as_deref(),
            Some("https://image.tmdb.org/t/p/original/abc.jpg")
        );
        assert_eq!(normalize_poster_url("//evil.com/x.jpg".to_owned()), None);
        assert_eq!(
            normalize_poster_url("https://evil.com/x.jpg".to_owned()),
            None
        );
        assert_eq!(
            normalize_poster_url("http://image.tmdb.org/t/p/w500/a.jpg".to_owned()),
            None
        );
    }

    #[test]
    fn redacts_secrets_in_debug() {
        let cfg = SeerrConfig::new("https://seerr.local", "super-secret-api-key").expect("valid");
        let cfg_dbg = format!("{cfg:?}");
        assert!(!cfg_dbg.contains("super-secret-api-key"));
        assert!(cfg_dbg.contains("[REDACTED]"));

        let cookie_auth = SeerrAuth::SessionCookie("connect.sid=secret-cookie".to_owned());
        let cookie_dbg = format!("{cookie_auth:?}");
        assert!(!cookie_dbg.contains("secret-cookie"));
        assert!(cookie_dbg.contains("[REDACTED]"));

        let pin = PlexPin {
            id: 1,
            code: "ABCD".to_owned(),
            auth_url: "https://app.plex.tv/auth#?code=ABCD".to_owned(),
            auth_token: Some("plex-secret-token".to_owned()),
        };
        let pin_dbg = format!("{pin:?}");
        assert!(!pin_dbg.contains("plex-secret-token"));
        assert!(pin_dbg.contains("[REDACTED]"));
    }

    #[test]
    fn tolerates_null_dto_fields() {
        let json = r#"{ "results": null }"#;
        let dto: SearchEnvelopeDto = serde_json::from_str(json).expect("null results");
        assert!(dto.results.is_empty());

        let req_json = r#"{ "results": [{ "id": 1, "status": null, "type": null, "media": { "tmdbId": null } }] }"#;
        let reqs: RequestsEnvelopeDto = serde_json::from_str(req_json).expect("null req fields");
        assert_eq!(reqs.results.len(), 1);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn empty_search_short_circuits() {
        let cfg = SeerrConfig::new("https://seerr.local", "k").expect("valid");
        let client = HttpSeerrClient::new(cfg);
        let res = client.search("   ", 1).expect("empty query ok");
        assert_eq!(res.len(), 0);
    }
}
