use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use reqwest::Url;
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};

use crate::cache::{DiskCache, current_epoch_secs};
use crate::error::DataError;

/// Hosts allowed for the optional BrawlAPI hydration source.
pub const BRAWLAPI_HOST_ALLOWLIST: [&str; 1] = ["api.brawlapi.com"];

const MAPS_CACHE_KEY: &str = "brawlapi_maps";
const BRAWLERS_CACHE_KEY: &str = "brawlapi_brawlers";
const CONNECT_TIMEOUT_SECS: u64 = 10;
const REQUEST_TIMEOUT_SECS: u64 = 15;
const OUTER_TIMEOUT_SECS: u64 = 20;
const MAX_REDIRECT_HOPS: usize = 5;

/// Minimal normalized map/mode descriptor for optional hydration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapModeDescriptor {
    pub name: String,
    pub mode: String,
}

fn validate_allowed_url(
    url: &Url,
    raw_url: &str,
    require_no_query_fragment: bool,
) -> Result<(), DataError> {
    if url.scheme() != "https" {
        return Err(DataError::DisallowedHost {
            url: raw_url.to_string(),
            reason: format!("scheme must be https, got '{}'", url.scheme()),
        });
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(DataError::DisallowedHost {
            url: raw_url.to_string(),
            reason: "userinfo is not allowed in URLs".to_string(),
        });
    }
    let Some(host) = url.host_str() else {
        return Err(DataError::DisallowedHost {
            url: raw_url.to_string(),
            reason: "URL has no host".to_string(),
        });
    };
    if !BRAWLAPI_HOST_ALLOWLIST
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
    {
        return Err(DataError::DisallowedHost {
            url: raw_url.to_string(),
            reason: format!("host '{host}' is not in the BrawlAPI allowlist"),
        });
    }
    if require_no_query_fragment {
        if url.query().is_some() {
            return Err(DataError::DisallowedHost {
                url: raw_url.to_string(),
                reason: "query strings are not allowed in the base URL".to_string(),
            });
        }
        if url.fragment().is_some() {
            return Err(DataError::DisallowedHost {
                url: raw_url.to_string(),
                reason: "fragments are not allowed in the base URL".to_string(),
            });
        }
    }
    Ok(())
}

/// Validate an HTTPS base URL against the BrawlAPI host allowlist.
pub fn validate_base_url(base_url: &str) -> Result<Url, DataError> {
    let url = Url::parse(base_url).map_err(|_| DataError::DisallowedHost {
        url: base_url.to_string(),
        reason: "invalid URL".to_string(),
    })?;
    validate_allowed_url(&url, base_url, true)?;
    Ok(url)
}

/// Validate one BrawlAPI redirect hop against its allowlist.
pub fn validate_redirect_url(url: &Url) -> Result<(), DataError> {
    validate_allowed_url(url, url.as_str(), false)
}

fn build_endpoint_url(base_url: &str, endpoint: &str) -> Result<String, DataError> {
    let base = validate_base_url(base_url)?;
    let trimmed_base = base.as_str().trim_end_matches('/');
    let trimmed_endpoint = endpoint.trim_start_matches('/');
    Ok(format!("{trimmed_base}/{trimmed_endpoint}"))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct BrawlApiMapsPayload {
    list: Vec<BrawlApiMapDto>,
    items: Vec<BrawlApiMapDto>,
    maps: Vec<BrawlApiMapDto>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct BrawlApiMapDto {
    name: String,
    mode: Option<String>,
    game_mode: Option<BrawlApiGameModeField>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct BrawlApiGameModeDto {
    slug: String,
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum BrawlApiGameModeField {
    Object(BrawlApiGameModeDto),
    Name(String),
}

/// Parse a BrawlAPI maps response into minimal normalized descriptors.
///
/// Accepts both a top-level array and object wrappers (`list`, `items`, or
/// `maps`). Unknown and missing fields are tolerated.
pub fn parse_brawlapi_maps_json(bytes: &[u8]) -> Result<Vec<MapModeDescriptor>, DataError> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|source| DataError::Json {
            context: "parse brawlapi maps response".to_string(),
            source,
        })?;

    let maps: Vec<BrawlApiMapDto> = if value.is_array() {
        serde_json::from_value(value).map_err(|source| DataError::Json {
            context: "parse brawlapi maps array".to_string(),
            source,
        })?
    } else {
        let payload: BrawlApiMapsPayload =
            serde_json::from_value(value).map_err(|source| DataError::Json {
                context: "parse brawlapi maps payload".to_string(),
                source,
            })?;
        if !payload.list.is_empty() {
            payload.list
        } else if !payload.items.is_empty() {
            payload.items
        } else {
            payload.maps
        }
    };

    Ok(maps
        .into_iter()
        .map(|map| {
            let from_game_mode = match map.game_mode {
                Some(BrawlApiGameModeField::Object(game_mode)) => {
                    if !game_mode.slug.trim().is_empty() {
                        game_mode.slug
                    } else {
                        game_mode.name
                    }
                }
                Some(BrawlApiGameModeField::Name(name)) => name,
                None => String::new(),
            };
            let mode = if from_game_mode.trim().is_empty() {
                map.mode.unwrap_or_default()
            } else {
                from_game_mode
            };
            MapModeDescriptor {
                name: map.name.trim().to_string(),
                mode: mode.trim().to_string(),
            }
        })
        .collect())
}

fn sanitize_reqwest_error(err: &reqwest::Error) -> String {
    if err.is_timeout() {
        "request timed out".to_string()
    } else if err.is_connect() {
        "connection failed".to_string()
    } else if err.is_redirect() {
        "redirect blocked or failed".to_string()
    } else if err.is_body() || err.is_decode() {
        "response body error".to_string()
    } else {
        "request failed".to_string()
    }
}

/// Configuration for [`BrawlApiClient`].
#[derive(Debug, Clone)]
pub struct BrawlApiClientConfig {
    pub base_url: String,
    pub cache_dir: PathBuf,
    pub static_ttl_secs: u64,
}

impl Default for BrawlApiClientConfig {
    fn default() -> Self {
        Self {
            base_url: "https://api.brawlapi.com/v1".to_string(),
            cache_dir: PathBuf::from(".cache"),
            static_ttl_secs: 86_400,
        }
    }
}

/// Optional BrawlAPI client for map/brawler metadata hydration.
#[derive(Clone)]
pub struct BrawlApiClient {
    config: BrawlApiClientConfig,
    http: reqwest::Client,
    cache: DiskCache,
}

impl fmt::Debug for BrawlApiClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BrawlApiClient")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl BrawlApiClient {
    pub fn new(config: BrawlApiClientConfig) -> Result<Self, DataError> {
        validate_base_url(&config.base_url)?;

        let redirect_policy = Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_REDIRECT_HOPS {
                return attempt.error("too many redirects");
            }
            match validate_redirect_url(attempt.url()) {
                Ok(()) => attempt.follow(),
                Err(_) => attempt.error("redirect blocked by BrawlAPI host allowlist"),
            }
        });

        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(CONNECT_TIMEOUT_SECS))
            .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
            .redirect(redirect_policy)
            .build()
            .map_err(|err| DataError::Http(sanitize_reqwest_error(&err)))?;

        let cache = DiskCache::new(&config.cache_dir);
        Ok(Self {
            config,
            http,
            cache,
        })
    }

    pub fn config(&self) -> &BrawlApiClientConfig {
        &self.config
    }

    pub async fn fetch_maps(
        &self,
        force_refresh: bool,
    ) -> Result<Vec<MapModeDescriptor>, DataError> {
        if !force_refresh {
            let now = current_epoch_secs();
            if let Some(cached) = self.cache.read_if_fresh::<Vec<MapModeDescriptor>>(
                MAPS_CACHE_KEY,
                self.config.static_ttl_secs,
                now,
            )? {
                return Ok(cached);
            }
        }

        let url = build_endpoint_url(&self.config.base_url, "maps")?;
        let bytes = self.fetch_bytes(&url).await?;
        let maps = parse_brawlapi_maps_json(&bytes)?;
        self.cache.write_now(MAPS_CACHE_KEY, &maps)?;
        Ok(maps)
    }

    pub async fn fetch_brawlers(
        &self,
        force_refresh: bool,
    ) -> Result<serde_json::Value, DataError> {
        if !force_refresh {
            let now = current_epoch_secs();
            if let Some(cached) = self.cache.read_if_fresh::<serde_json::Value>(
                BRAWLERS_CACHE_KEY,
                self.config.static_ttl_secs,
                now,
            )? {
                return Ok(cached);
            }
        }

        let url = build_endpoint_url(&self.config.base_url, "brawlers")?;
        let bytes = self.fetch_bytes(&url).await?;
        let payload: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|source| DataError::Json {
                context: "parse brawlapi brawlers response".to_string(),
                source,
            })?;
        self.cache.write_now(BRAWLERS_CACHE_KEY, &payload)?;
        Ok(payload)
    }

    async fn fetch_bytes(&self, url: &str) -> Result<Vec<u8>, DataError> {
        let request = self.http.get(url);
        let response =
            tokio::time::timeout(Duration::from_secs(OUTER_TIMEOUT_SECS), request.send())
                .await
                .map_err(|_| DataError::Http("request timed out".to_string()))?
                .map_err(|err| DataError::Http(sanitize_reqwest_error(&err)))?;

        let status = response.status();
        if status != reqwest::StatusCode::OK {
            return Err(DataError::UpstreamStatus {
                status: status.as_u16(),
                url: url.to_string(),
            });
        }

        let bytes = response
            .bytes()
            .await
            .map_err(|err| DataError::Http(sanitize_reqwest_error(&err)))?;
        Ok(bytes.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_brawlapi_allowlist() {
        assert!(validate_base_url("https://api.brawlapi.com/v1").is_ok());
        assert!(validate_base_url("https://api.brawlapi.com").is_ok());

        for bad in [
            "http://api.brawlapi.com/v1",
            "https://api.brawlstars.com/v1",
            "https://bsproxy.royaleapi.dev/v1",
            "https://example.com/v1",
            "https://api.brawlapi.com.evil.example/v1",
            "https://user:pass@api.brawlapi.com/v1",
            "https://api.brawlapi.com/v1?token=x",
            "https://api.brawlapi.com/v1#frag",
        ] {
            assert!(
                matches!(
                    validate_base_url(bad),
                    Err(DataError::DisallowedHost { .. })
                ),
                "expected DisallowedHost for {bad:?}"
            );
        }
    }

    #[test]
    fn parses_minimal_brawlapi_maps_json() {
        let payload = br#"{
            "list": [
                {
                    "id": 1,
                    "name": "Hard Rock Mine",
                    "gameMode": {"id": 1, "name": "Gem Grab", "slug": "gemGrab"},
                    "environment": {"extra": true}
                },
                {
                    "name": "Center Stage",
                    "mode": "brawlBall"
                },
                {
                    "name": "Mystery Map"
                }
            ],
            "unexpectedTopLevel": 42
        }"#;

        let maps = parse_brawlapi_maps_json(payload).expect("parse maps");
        assert_eq!(maps.len(), 3);
        assert_eq!(maps[0].name, "Hard Rock Mine");
        assert_eq!(maps[0].mode, "gemGrab");
        assert_eq!(maps[1].name, "Center Stage");
        assert_eq!(maps[1].mode, "brawlBall");
        assert_eq!(maps[2].name, "Mystery Map");
        assert_eq!(maps[2].mode, "");
    }

    #[test]
    fn parses_array_brawlapi_maps_json_and_rejects_invalid() {
        let payload = br#"[{"name":"Solo Showdown","gameMode":{"slug":"soloShowdown"}}]"#;
        let maps = parse_brawlapi_maps_json(payload).expect("parse array maps");
        assert_eq!(maps.len(), 1);
        assert_eq!(maps[0].name, "Solo Showdown");
        assert_eq!(maps[0].mode, "soloShowdown");

        assert!(matches!(
            parse_brawlapi_maps_json(b"{not json"),
            Err(DataError::Json { .. })
        ));
    }

    #[test]
    fn redirect_validation_restricts_to_brawlapi() {
        let allowed = Url::parse("https://api.brawlapi.com/v1/maps").expect("url");
        assert!(validate_redirect_url(&allowed).is_ok());

        for bad in [
            "http://api.brawlapi.com/v1/maps",
            "https://api.brawlstars.com/v1/maps",
            "https://evil.example/maps",
        ] {
            let url = Url::parse(bad).expect("parse bad");
            assert!(matches!(
                validate_redirect_url(&url),
                Err(DataError::DisallowedHost { .. })
            ));
        }
    }
}
