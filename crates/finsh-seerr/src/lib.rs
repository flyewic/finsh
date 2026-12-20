//! Seerr / Jellyseerr / Overseerr `/api/v1/*` client for Finsh.

#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
const MAX_ERROR_BODY_BYTES: u64 = 16 * 1024;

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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum SeerrAuth {
    /// Admin or user API key (`X-Api-Key` header).
    ApiKey(String),
    /// Session cookie (`connect.sid=...`) returned by Plex, Local, or Jellyfin login.
    SessionCookie(String),
}

/// Connection configuration for a Seerr / Jellyseerr / Overseerr instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeerrConfig {
    /// Base URL without trailing slash (e.g. `https://seerr.example.com`).
    pub base_url: String,
    /// Authentication credential (API key or `connect.sid` session cookie).
    pub auth: SeerrAuth,
    /// Signed-in user display name, if known.
    #[serde(default)]
    pub display_name: Option<String>,
}

/// Plex OAuth PIN challenge used for "Sign in with Plex" on Seerr.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

impl SeerrConfig {
    /// Validates and normalizes a [`SeerrConfig`] using an API key.
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError::InvalidUrl`] if `base_url` lacks `http://` or `https://`.
    pub fn new(base_url: impl AsRef<str>, api_key: impl Into<String>) -> Result<Self, SeerrError> {
        Self::with_auth(base_url, SeerrAuth::ApiKey(api_key.into()))
    }

    /// Validates and normalizes a [`SeerrConfig`] with an explicit [`SeerrAuth`] credential.
    ///
    /// # Errors
    ///
    /// Returns [`SeerrError::InvalidUrl`] if `base_url` lacks `http://` or `https://`.
    pub fn with_auth(base_url: impl AsRef<str>, auth: SeerrAuth) -> Result<Self, SeerrError> {
        let trimmed = base_url.as_ref().trim().trim_end_matches('/');
        if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
            return Err(SeerrError::InvalidUrl(base_url.as_ref().to_owned()));
        }
        Ok(Self {
            base_url: trimmed.to_owned(),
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

/// Native HTTP Seerr client backed by `ureq`.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
pub struct HttpSeerrClient {
    agent: ureq::Agent,
    config: SeerrConfig,
}

#[cfg(not(target_arch = "wasm32"))]
impl HttpSeerrClient {
    /// Creates a new [`HttpSeerrClient`] for `config`.
    pub fn new(config: SeerrConfig) -> Self {
        let cfg = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .build();
        Self {
            agent: ureq::Agent::new_with_config(cfg),
            config,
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
        let encoded = urlencoding::encode(query.trim());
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
        let mut summaries: HashMap<(u8, u64), Option<MediaSummary>> = HashMap::new();
        for req in out.iter_mut().take(20) {
            if (req.title.is_none() || req.poster_url.is_none()) && req.tmdb_id > 0 {
                let kind_key = match req.media_type {
                    SeerrMediaType::Movie => 0_u8,
                    SeerrMediaType::Tv => 1_u8,
                };
                let key = (kind_key, req.tmdb_id);
                let cached = summaries
                    .entry(key)
                    .or_insert_with(|| self.fetch_media_summary(req.media_type, req.tmdb_id).ok());
                if let Some(meta) = cached {
                    if req.title.is_none() {
                        req.title.clone_from(&meta.title);
                    }
                    if req.poster_url.is_none() {
                        req.poster_url.clone_from(&meta.poster_url);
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
    ) -> Result<MediaSummary, SeerrError> {
        let kind = match media_type {
            SeerrMediaType::Movie => "movie",
            SeerrMediaType::Tv => "tv",
        };
        let url = format!("{}/api/v1/{kind}/{tmdb_id}", self.config.base_url);
        let dto: MediaSummaryDto = self.get_json(&url)?;
        Ok(MediaSummary {
            title: dto.title.or(dto.name),
            poster_url: dto.poster_path.map(normalize_poster_url),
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
        let trimmed = validate_base_url(base_url)?;
        let url = format!("{trimmed}/api/v1/auth/plex");
        let body = PlexAuthBody {
            auth_token: plex_token,
        };
        let (cookie, display_name) = post_for_session_auth(&url, &body)?;
        let mut cfg = SeerrConfig::with_auth(trimmed, SeerrAuth::SessionCookie(cookie))?;
        cfg.display_name = display_name;
        Ok(Self::new(cfg))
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
        let trimmed = validate_base_url(base_url)?;
        let url = format!("{trimmed}/api/v1/auth/local");
        let body = LocalAuthBody { email, password };
        let (cookie, display_name) = post_for_session_auth(&url, &body)?;
        let mut cfg = SeerrConfig::with_auth(trimmed, SeerrAuth::SessionCookie(cookie))?;
        cfg.display_name = display_name;
        Ok(Self::new(cfg))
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
        let trimmed = validate_base_url(base_url)?;
        let url = format!("{trimmed}/api/v1/auth/jellyfin");
        let body = JellyfinAuthBody { username, password };
        let (cookie, display_name) = post_for_session_auth(&url, &body)?;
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

#[cfg(not(target_arch = "wasm32"))]
fn validate_base_url(raw: &str) -> Result<String, SeerrError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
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
    let status = resp.status().as_u16();
    if status == 401 {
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
    let cookie = resp
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|raw| raw.split(';').next())
        .find(|pair| pair.starts_with("connect.sid="))
        .map(ToOwned::to_owned)
        .ok_or_else(|| SeerrError::Protocol("missing connect.sid session cookie".to_owned()))?;
    let resp_text = resp.body_mut().read_to_string().unwrap_or_default();
    let display_name = serde_json::from_str::<AuthMeDto>(&resp_text)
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
    let status = resp.status().as_u16();
    if status == 401 {
        return Err(SeerrError::Unauthorized);
    }
    if status == 403 {
        let body = resp
            .body_mut()
            .with_config()
            .limit(MAX_ERROR_BODY_BYTES)
            .read_to_string()
            .unwrap_or_default();
        return Err(SeerrError::Forbidden(extract_seerr_message(&body)));
    }
    if !(200..300).contains(&status) {
        let body = resp
            .body_mut()
            .with_config()
            .limit(MAX_ERROR_BODY_BYTES)
            .read_to_string()
            .unwrap_or_default();
        return Err(SeerrError::Protocol(format!("HTTP {status}: {body}")));
    }
    serde_json::from_reader(resp.body_mut().as_reader())
        .map_err(|err| SeerrError::Protocol(err.to_string()))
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
    #[serde(default)]
    results: Vec<ResultItemDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResultItemDto {
    id: u64,
    #[serde(default)]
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
    #[serde(default)]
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
        let poster_url = self.poster_path.map(normalize_poster_url);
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
    #[serde(default)]
    results: Vec<RequestItemDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestItemDto {
    id: u64,
    #[serde(default)]
    status: u8,
    #[serde(rename = "type", default)]
    media_type: String,
    #[serde(default)]
    media: Option<RequestMediaDto>,
    #[serde(default)]
    requested_by: Option<RequestUserDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestMediaDto {
    #[serde(default)]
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
    #[serde(default)]
    seasons: Vec<TvSeasonDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TvSeasonDto {
    #[serde(default)]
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

struct MediaSummary {
    title: Option<String>,
    poster_url: Option<String>,
}

fn normalize_poster_url(path: String) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        path
    } else {
        format!("https://image.tmdb.org/t/p/w500{path}")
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
                m.poster_path.map(normalize_poster_url),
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
}
