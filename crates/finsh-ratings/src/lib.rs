//! External ratings client (TVDB v4 + MDBList) keyed by Jellyfin `ProviderIds`.

use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex, PoisonError};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

#[cfg(not(target_arch = "wasm32"))]
const TVDB_TOKEN_TTL: Duration = Duration::from_hours(24);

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
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatingsConfig {
    /// TVDB v4 API key (optional).
    pub tvdb_api_key: Option<String>,
    /// MDBList API key (optional; supplies IMDb, Rotten Tomatoes, Metacritic, TMDB, AniList).
    pub mdblist_api_key: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
struct CachedToken {
    token: String,
    fetched_at: Instant,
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
        let cfg = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(12)))
            .http_status_as_error(false)
            .build();
        Self {
            agent: ureq::Agent::new_with_config(cfg),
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
    /// # Errors
    ///
    /// Returns [`RatingsError`] only if all configured lookups fail due to network errors.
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
            .filter(|k| !k.is_empty())
            && let Some(imdb_id) = provider_ids
                .get("Imdb")
                .or_else(|| provider_ids.get("imdb"))
            && let Ok(mdb) = self.fetch_mdblist_by_imdb(imdb_id, mdblist_key)
        {
            merge_mdblist(&mut out, &mdb);
        }

        if let Some(tvdb_key) = self
            .config
            .tvdb_api_key
            .as_deref()
            .filter(|k| !k.is_empty())
            && let Some(tvdb_id) = provider_ids
                .get("Tvdb")
                .or_else(|| provider_ids.get("tvdb"))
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
        serde_json::from_reader(resp.body_mut().as_reader())
            .map_err(|err| RatingsError::Protocol(err.to_string()))
    }

    fn tvdb_token(&self, api_key: &str, lookup: TokenLookup) -> Result<String, RatingsError> {
        if lookup == TokenLookup::Cached {
            let guard = self
                .tvdb_token
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(cached) = guard.as_ref()
                && cached.fetched_at.elapsed() < TVDB_TOKEN_TTL
            {
                return Ok(cached.token.clone());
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
        let login: TvdbLoginDto = serde_json::from_reader(login_resp.body_mut().as_reader())
            .map_err(|err| RatingsError::Protocol(err.to_string()))?;
        let token = login.data.token;
        let mut guard = self
            .tvdb_token
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *guard = Some(CachedToken {
            token: token.clone(),
            fetched_at: Instant::now(),
        });
        Ok(token)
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
            let token = self.tvdb_token(api_key, lookup)?;
            let mut resp = self
                .agent
                .get(&url)
                .header("Authorization", format!("Bearer {token}"))
                .header("Accept", "application/json")
                .call()
                .map_err(|err| RatingsError::Network(err.to_string()))?;
            let status = resp.status().as_u16();
            if status == 401 && lookup == TokenLookup::Cached {
                continue;
            }
            if !(200..300).contains(&status) {
                return Err(RatingsError::Protocol(format!("TVDB HTTP {status}")));
            }
            let parsed: TvdbItemDto = serde_json::from_reader(resp.body_mut().as_reader())
                .map_err(|err| RatingsError::Protocol(err.to_string()))?;
            return parsed
                .data
                .score
                .ok_or_else(|| RatingsError::Protocol("TVDB item has no score".to_owned()));
        }
        Err(RatingsError::Protocol("TVDB HTTP 401".to_owned()))
    }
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
    #[serde(default)]
    ratings: Vec<MdbListRatingDto>,
}

#[derive(Deserialize)]
struct MdbListRatingDto {
    #[serde(default)]
    source: String,
    #[serde(default)]
    value: Option<f32>,
    #[serde(default)]
    votes: Option<u64>,
}

fn clamp_pct(v: f32) -> Option<u8> {
    if v.is_finite() && (0.0..=100.0).contains(&v) {
        #[expect(
            clippy::as_conversions,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped finite 0..=100 score to u8"
        )]
        Some(v.round() as u8)
    } else {
        None
    }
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
}
