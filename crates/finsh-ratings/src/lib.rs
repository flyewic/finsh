//! External ratings client (TVDB v4 + MDBList) keyed by Jellyfin `ProviderIds`.

use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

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

/// Native HTTP ratings aggregator backed by `ureq`.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
pub struct HttpRatingsClient {
    agent: ureq::Agent,
    config: RatingsConfig,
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
        let url = format!("https://api.mdblist.com/imdb/{imdb_id}?apikey={api_key}");
        let mut resp = self
            .agent
            .get(&url)
            .header("Accept", "application/json")
            .call()
            .map_err(|err| RatingsError::Network(err.to_string()))?;
        if !(200..300).contains(&resp.status().as_u16()) {
            return Err(RatingsError::Protocol(format!(
                "MDBList HTTP {}",
                resp.status().as_u16()
            )));
        }
        let body = resp
            .body_mut()
            .read_to_string()
            .map_err(|err| RatingsError::Network(err.to_string()))?;
        serde_json::from_str(&body).map_err(|err| RatingsError::Protocol(err.to_string()))
    }

    fn fetch_tvdb_score(
        &self,
        kind: MediaKind,
        tvdb_id: &str,
        api_key: &str,
    ) -> Result<f32, RatingsError> {
        let login_payload = serde_json::json!({ "apikey": api_key }).to_string();
        let mut login_resp = self
            .agent
            .post("https://api4.thetvdb.com/v4/login")
            .header("Content-Type", "application/json")
            .send(login_payload)
            .map_err(|err| RatingsError::Network(err.to_string()))?;
        let login_body = login_resp
            .body_mut()
            .read_to_string()
            .map_err(|err| RatingsError::Network(err.to_string()))?;
        let login: TvdbLoginDto = serde_json::from_str(&login_body)
            .map_err(|err| RatingsError::Protocol(err.to_string()))?;

        let resource = if matches!(kind, MediaKind::Movie) {
            "movies"
        } else {
            "series"
        };
        let url = format!("https://api4.thetvdb.com/v4/{resource}/{tvdb_id}");
        let mut resp = self
            .agent
            .get(&url)
            .header("Authorization", format!("Bearer {}", login.data.token))
            .header("Accept", "application/json")
            .call()
            .map_err(|err| RatingsError::Network(err.to_string()))?;
        let body = resp
            .body_mut()
            .read_to_string()
            .map_err(|err| RatingsError::Network(err.to_string()))?;
        let parsed: TvdbItemDto =
            serde_json::from_str(&body).map_err(|err| RatingsError::Protocol(err.to_string()))?;
        parsed
            .data
            .score
            .ok_or_else(|| RatingsError::Protocol("TVDB item has no score".to_owned()))
    }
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
