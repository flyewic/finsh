//! External ratings client (TVDB v4 + MDBList) keyed by Jellyfin `ProviderIds`.

use std::collections::BTreeMap;
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

#[cfg(not(target_arch = "wasm32"))]
const TVDB_TOKEN_TTL: Duration = Duration::from_hours(24);
#[cfg(not(target_arch = "wasm32"))]
const MAX_JSON_BYTES: u64 = 4 * 1024 * 1024;

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenLookup {
    Cached,
    Refresh,
}

use finsh_core::{ExternalRatings, MediaKind, RatingsStatus};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors returned by external ratings lookups.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RatingsError {
    /// Network failure reaching ratings provider.
    #[error("ratings network error: {0}")]
    Network(String),
    /// Unexpected response payload.
    #[error("ratings protocol error: {0}")]
    Protocol(String),
}

/// Optional API credentials for external ratings providers.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatingsConfig {
    /// TVDB v4 API key (optional).
    pub tvdb_api_key: Option<String>,
    /// MDBList API key (optional; supplies IMDb, Rotten Tomatoes, Metacritic, TMDB, AniList).
    pub mdblist_api_key: Option<String>,
}

impl fmt::Debug for RatingsConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RatingsConfig")
            .field(
                "tvdb_api_key",
                &self.tvdb_api_key.as_ref().map(|_| "[REDACTED]"),
            )
            .field(
                "mdblist_api_key",
                &self.mdblist_api_key.as_ref().map(|_| "[REDACTED]"),
            )
            .finish()
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct CachedToken {
    auth_header: String,
    fetched_at: Instant,
}

#[cfg(not(target_arch = "wasm32"))]
impl fmt::Debug for CachedToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CachedToken")
            .field("auth_header", &"[REDACTED]")
            .field("fetched_at", &self.fetched_at)
            .finish()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn default_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let cfg = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(12)))
            .http_status_as_error(false)
            .max_redirects(0)
            .build();
        ureq::Agent::new_with_config(cfg)
    })
}

/// Native HTTP ratings aggregator backed by `ureq`.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
pub struct HttpRatingsClient {
    agent: ureq::Agent,
    config: RatingsConfig,
    tvdb_token: Arc<Mutex<Option<CachedToken>>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl HttpRatingsClient {
    /// Creates a new [`HttpRatingsClient`] with optional TVDB / MDBList keys.
    pub fn new(config: RatingsConfig) -> Self {
        Self {
            agent: default_agent().clone(),
            config,
            tvdb_token: Arc::new(Mutex::new(None)),
        }
    }

    /// Returns which external ratings providers currently have API keys configured.
    pub fn status(&self) -> RatingsStatus {
        RatingsStatus {
            tvdb: self
                .config
                .tvdb_api_key
                .as_deref()
                .is_some_and(|k| !k.trim().is_empty()),
            mdblist: self
                .config
                .mdblist_api_key
                .as_deref()
                .is_some_and(|k| !k.trim().is_empty()),
        }
    }

    /// Fetches merged [`ExternalRatings`] from configured providers using Jellyfin `provider_ids`.
    ///
    /// Unconfigured providers, missing provider IDs, and individual provider lookup errors are
    /// silently skipped so partial ratings can still be returned.
    pub fn fetch(
        &self,
        kind: MediaKind,
        provider_ids: &BTreeMap<String, String>,
    ) -> ExternalRatings {
        let mut out = ExternalRatings::default();

        if let Some(mdblist_key) = self
            .config
            .mdblist_api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            && let Some(imdb_id) = find_provider_id(provider_ids, "imdb")
            && let Ok(mdb) = self.fetch_mdblist_by_imdb(imdb_id, mdblist_key)
        {
            merge_mdblist(&mut out, &mdb);
        }

        if let Some(tvdb_key) = self
            .config
            .tvdb_api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            && let Some(tvdb_id) = find_provider_id(provider_ids, "tvdb")
            && let Ok(score) = self.fetch_tvdb_score(kind, tvdb_id, tvdb_key)
        {
            out.tvdb_score = Some(score);
        }

        out
    }

    fn fetch_mdblist_by_imdb(
        &self,
        imdb_id: &str,
        api_key: &str,
    ) -> Result<MdbListResponseDto, RatingsError> {
        let url = format!(
            "https://api.mdblist.com/imdb/{}?apikey={}",
            urlencoding::encode(imdb_id),
            urlencoding::encode(api_key)
        );
        let mut resp = self
            .agent
            .get(&url)
            .header("Accept", "application/json")
            .call()
            .map_err(|err| {
                let raw = err.to_string();
                let sanitized = raw.split('?').next().unwrap_or("request failed");
                RatingsError::Network(sanitized.to_owned())
            })?;
        if !(200..300).contains(&resp.status().as_u16()) {
            return Err(RatingsError::Protocol(format!(
                "MDBList HTTP {}",
                resp.status().as_u16()
            )));
        }
        read_json(&mut resp)
    }

    fn tvdb_token(
        &self,
        api_key: &str,
        lookup: TokenLookup,
    ) -> Result<(String, bool), RatingsError> {
        if lookup == TokenLookup::Cached {
            let guard = self
                .tvdb_token
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(cached) = guard.as_ref()
                && cached.fetched_at.elapsed() < TVDB_TOKEN_TTL
            {
                return Ok((cached.auth_header.clone(), true));
            }
        }
        let login_payload = serde_json::to_string(&TvdbLoginRequest { apikey: api_key })
            .map_err(|err| RatingsError::Protocol(err.to_string()))?;
        let mut login_resp = self
            .agent
            .post("https://api4.thetvdb.com/v4/login")
            .header("Content-Type", "application/json")
            .send(login_payload)
            .map_err(|err| RatingsError::Network(err.to_string()))?;
        let login_status = login_resp.status().as_u16();
        if !(200..300).contains(&login_status) {
            return Err(RatingsError::Protocol(format!(
                "TVDB login HTTP {login_status}"
            )));
        }
        let login: TvdbLoginDto = read_json(&mut login_resp)?;
        let token = login.data.token.trim();
        if token.is_empty() {
            return Err(RatingsError::Protocol(
                "TVDB login returned empty token".to_owned(),
            ));
        }
        let auth_header = format!("Bearer {token}");
        let mut guard = self
            .tvdb_token
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *guard = Some(CachedToken {
            auth_header: auth_header.clone(),
            fetched_at: Instant::now(),
        });
        Ok((auth_header, false))
    }

    fn fetch_tvdb_score(
        &self,
        kind: MediaKind,
        tvdb_id: &str,
        api_key: &str,
    ) -> Result<f32, RatingsError> {
        let resource = match kind {
            MediaKind::Movie => "movies",
            MediaKind::Series => "series",
            MediaKind::Episode => "episodes",
            MediaKind::Season
            | MediaKind::Album
            | MediaKind::Audio
            | MediaKind::BoxSet
            | MediaKind::Playlist
            | MediaKind::Other => {
                return Err(RatingsError::Protocol(
                    "unsupported kind for TVDB".to_owned(),
                ));
            }
        };
        let url = format!(
            "https://api4.thetvdb.com/v4/{resource}/{}",
            urlencoding::encode(tvdb_id)
        );
        for lookup in [TokenLookup::Cached, TokenLookup::Refresh] {
            let (auth_header, from_cache) = self.tvdb_token(api_key, lookup)?;
            let mut resp = self
                .agent
                .get(&url)
                .header("Authorization", &auth_header)
                .header("Accept", "application/json")
                .call()
                .map_err(|err| RatingsError::Network(err.to_string()))?;
            let status = resp.status().as_u16();
            if status == 401 && from_cache {
                continue;
            }
            if !(200..300).contains(&status) {
                return Err(RatingsError::Protocol(format!("TVDB HTTP {status}")));
            }
            let parsed: TvdbItemDto = read_json(&mut resp)?;
            return parsed
                .data
                .score
                .ok_or_else(|| RatingsError::Protocol("TVDB item has no score".to_owned()));
        }
        Err(RatingsError::Protocol("TVDB HTTP 401".to_owned()))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read_json<T: serde::de::DeserializeOwned>(
    resp: &mut ureq::http::Response<ureq::Body>,
) -> Result<T, RatingsError> {
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(MAX_JSON_BYTES)
        .read_to_vec()
        .map_err(|err| RatingsError::Network(err.to_string()))?;
    serde_json::from_slice(&bytes).map_err(|err| RatingsError::Protocol(err.to_string()))
}

fn find_provider_id<'a>(provider_ids: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    provider_ids
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
}

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Serialize)]
struct TvdbLoginRequest<'a> {
    apikey: &'a str,
}

#[derive(Deserialize)]
struct TvdbLoginDto {
    data: TvdbLoginDataDto,
}

#[derive(Deserialize)]
struct TvdbLoginDataDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    token: String,
}

#[derive(Deserialize)]
struct TvdbItemDto {
    data: TvdbItemDataDto,
}

#[derive(Deserialize)]
struct TvdbItemDataDto {
    #[serde(default)]
    score: Option<f32>,
}

#[derive(Deserialize)]
struct MdbListResponseDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    ratings: Vec<MdbListRatingDto>,
}

#[derive(Deserialize)]
struct MdbListRatingDto {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    source: String,
    #[serde(default)]
    value: Option<f32>,
    #[serde(default)]
    votes: Option<u64>,
}

fn clamp_pct(v: f32) -> Option<u8> {
    finsh_core::clamp_score_0_100(v)
}

fn merge_mdblist(out: &mut ExternalRatings, mdb: &MdbListResponseDto) {
    for entry in &mdb.ratings {
        let Some(val) = entry.value else {
            continue;
        };
        match entry.source.as_str() {
            "imdb" => {
                out.imdb_score = Some(val);
                out.imdb_votes = entry.votes;
            }
            "tomatoes" => out.rotten_tomatoes_critics = clamp_pct(val),
            "tomatoesaudience" => out.rotten_tomatoes_audience = clamp_pct(val),
            "metacritic" => out.metacritic = clamp_pct(val),
            "tmdb" => out.tmdb_score = Some(val),
            "anilist" => out.anilist_score = clamp_pct(val),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mdblist_ratings_into_external_ratings() {
        let json = r#"{
            "ratings": [
                { "source": "imdb", "value": 8.7, "votes": 210000 },
                { "source": "tomatoes", "value": 97 },
                { "source": "tomatoesaudience", "value": 91 },
                { "source": "metacritic", "value": 83 },
                { "source": "anilist", "value": 92 }
            ]
        }"#;
        let dto: MdbListResponseDto = serde_json::from_str(json).expect("valid mdblist");
        let mut out = ExternalRatings::default();
        merge_mdblist(&mut out, &dto);
        assert_eq!(out.imdb_score, Some(8.7));
        assert_eq!(out.imdb_votes, Some(210_000));
        assert_eq!(out.rotten_tomatoes_critics, Some(97));
        assert_eq!(out.rotten_tomatoes_audience, Some(91));
        assert_eq!(out.metacritic, Some(83));
        assert_eq!(out.anilist_score, Some(92));
    }

    #[test]
    fn tolerates_null_ratings_and_source() {
        let json = r#"{ "ratings": null }"#;
        let dto: MdbListResponseDto = serde_json::from_str(json).expect("null ratings");
        assert!(dto.ratings.is_empty());

        let json2 = r#"{ "ratings": [{ "source": null, "value": 8.0 }] }"#;
        let dto2: MdbListResponseDto = serde_json::from_str(json2).expect("null source");
        assert_eq!(dto2.ratings.len(), 1);
        assert_eq!(dto2.ratings[0].source, "");
    }

    #[test]
    fn redacts_secrets_in_debug() {
        let cfg = RatingsConfig {
            tvdb_api_key: Some("tvdb-secret".to_owned()),
            mdblist_api_key: Some("mdb-secret".to_owned()),
        };
        let dbg = format!("{cfg:?}");
        assert!(!dbg.contains("tvdb-secret"));
        assert!(!dbg.contains("mdb-secret"));
        assert!(dbg.contains("[REDACTED]"));

        #[cfg(not(target_arch = "wasm32"))]
        {
            let tok = CachedToken {
                auth_header: "Bearer super-secret-jwt".to_owned(),
                fetched_at: Instant::now(),
            };
            let tok_dbg = format!("{tok:?}");
            assert!(!tok_dbg.contains("super-secret-jwt"));
            assert!(tok_dbg.contains("[REDACTED]"));
        }
    }

    #[test]
    fn finds_provider_ids_case_insensitively_and_ignores_blank() {
        let mut ids = BTreeMap::new();
        ids.insert("IMDB".to_owned(), "  tt1234567  ".to_owned());
        ids.insert("TvDb".to_owned(), "   ".to_owned());
        assert_eq!(find_provider_id(&ids, "imdb"), Some("tt1234567"));
        assert_eq!(find_provider_id(&ids, "tvdb"), None);
    }
}
