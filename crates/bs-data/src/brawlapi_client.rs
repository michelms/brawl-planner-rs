use std::collections::BTreeMap;
#[cfg(feature = "native")]
use std::collections::HashMap;
#[cfg(feature = "native")]
use std::fmt;
#[cfg(feature = "native")]
use std::path::PathBuf;
#[cfg(feature = "native")]
use std::time::Duration;

#[cfg(feature = "native")]
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use url::Url;

#[cfg(feature = "native")]
use crate::cache::{DiskCache, current_epoch_secs};
use crate::error::DataError;

/// Hosts allowed for the optional BrawlAPI hydration source.
pub const BRAWLAPI_HOST_ALLOWLIST: [&str; 1] = ["api.brawlapi.com"];

/// Hosts allowed for BrawlAPI brawler portrait CDN assets.
pub const BRAWL_CDN_HOST_ALLOWLIST: [&str; 1] = ["cdn.brawlify.com"];

/// Maximum accepted icon payload size (512 KiB).
pub const MAX_ICON_BYTES: usize = 512 * 1024;

#[cfg(feature = "native")]
const MAPS_CACHE_KEY: &str = "brawlapi_maps";
#[cfg(feature = "native")]
const BRAWLERS_CACHE_KEY: &str = "brawlapi_brawlers";
#[cfg(feature = "native")]
const BRAWLER_ICON_URLS_CACHE_KEY: &str = "brawlapi_brawler_icon_urls";
#[cfg(feature = "native")]
const ICON_URLS_CACHE_TTL_SECS: u64 = 86_400;
#[cfg(feature = "native")]
const CONNECT_TIMEOUT_SECS: u64 = 10;
#[cfg(feature = "native")]
const REQUEST_TIMEOUT_SECS: u64 = 15;
#[cfg(feature = "native")]
const OUTER_TIMEOUT_SECS: u64 = 20;
#[cfg(feature = "native")]
const CDN_CONNECT_TIMEOUT_SECS: u64 = 5;
#[cfg(feature = "native")]
const CDN_REQUEST_TIMEOUT_SECS: u64 = 10;
#[cfg(feature = "native")]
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

fn validate_cdn_url(url: &Url) -> Result<(), DataError> {
    let raw_url = url.as_str();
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
    if url.port().is_some() {
        return Err(DataError::DisallowedHost {
            url: raw_url.to_string(),
            reason: "explicit ports are not allowed in URLs".to_string(),
        });
    }
    let Some(host) = url.host_str() else {
        return Err(DataError::DisallowedHost {
            url: raw_url.to_string(),
            reason: "URL has no host".to_string(),
        });
    };
    if !BRAWL_CDN_HOST_ALLOWLIST
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
    {
        return Err(DataError::DisallowedHost {
            url: raw_url.to_string(),
            reason: format!("host '{host}' is not in the Brawl CDN allowlist"),
        });
    }
    if url.query().is_some() {
        return Err(DataError::DisallowedHost {
            url: raw_url.to_string(),
            reason: "query strings are not allowed in icon URLs".to_string(),
        });
    }
    if url.fragment().is_some() {
        return Err(DataError::DisallowedHost {
            url: raw_url.to_string(),
            reason: "fragments are not allowed in icon URLs".to_string(),
        });
    }
    Ok(())
}

/// Validate an HTTPS Brawl CDN icon URL.
pub fn validate_icon_url(raw: &str) -> Result<Url, DataError> {
    let url = Url::parse(raw).map_err(|_| DataError::DisallowedHost {
        url: raw.to_string(),
        reason: "invalid URL".to_string(),
    })?;
    validate_icon_redirect_url(&url)?;
    Ok(url)
}

/// Validate one CDN redirect hop against the Brawl CDN allowlist.
pub fn validate_icon_redirect_url(url: &Url) -> Result<(), DataError> {
    validate_cdn_url(url)
}

/// Build `<base_url>/<endpoint>` after validating the BrawlAPI base URL allowlist.
pub fn build_endpoint_url(base_url: &str, endpoint: &str) -> Result<String, DataError> {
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

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct BrawlApiBrawlersPayload {
    list: Vec<BrawlApiBrawlerDto>,
}

/// Minimal BrawlAPI `/v1/brawlers` class descriptor.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct BrawlApiClassDto {
    #[serde(default)]
    pub id: Option<u64>,
    #[serde(default)]
    pub name: Option<String>,
}

/// Minimal BrawlAPI `/v1/brawlers` rarity descriptor.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct BrawlApiRarityDto {
    #[serde(default)]
    pub id: Option<u64>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
}

/// Normalized brawler metadata forwarded by the API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrawlerMetadataDto {
    pub id: u64,
    pub name: String,
    #[serde(rename = "class")]
    pub brawler_class: Option<String>,
    pub rarity: Option<String>,
    pub rarity_color: Option<String>,
}

/// Minimal BrawlAPI `/v1/brawlers` wire entry with portrait URL fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BrawlApiBrawlerDto {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub image_url: Option<String>,
    #[serde(default)]
    pub image_url2: Option<String>,
    #[serde(default)]
    pub image_url3: Option<String>,
    #[serde(default, skip_serializing)]
    pub class: Option<BrawlApiClassDto>,
    #[serde(default, skip_serializing)]
    pub rarity: Option<BrawlApiRarityDto>,
}

fn parse_brawlapi_brawlers_value(
    value: serde_json::Value,
) -> Result<Vec<BrawlApiBrawlerDto>, DataError> {
    let brawlers: Vec<BrawlApiBrawlerDto> = if value.is_array() {
        serde_json::from_value(value).map_err(|source| DataError::Json {
            context: "parse brawlapi brawlers array".to_string(),
            source,
        })?
    } else {
        let payload: BrawlApiBrawlersPayload =
            serde_json::from_value(value).map_err(|source| DataError::Json {
                context: "parse brawlapi brawlers payload".to_string(),
                source,
            })?;
        payload.list
    };

    Ok(brawlers)
}

/// Parse a BrawlAPI `/v1/brawlers` response into brawler wire DTOs.
pub fn parse_brawlapi_brawlers_json(bytes: &[u8]) -> Result<Vec<BrawlApiBrawlerDto>, DataError> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|source| DataError::Json {
            context: "parse brawlapi brawlers response".to_string(),
            source,
        })?;
    parse_brawlapi_brawlers_value(value)
}

fn trimmed_non_empty(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn valid_rarity_color(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() == 7
        && bytes[0] == b'#'
        && bytes[1..].iter().all(|byte| byte.is_ascii_hexdigit())
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

/// Normalize class/rarity metadata from parsed BrawlAPI brawler entries.
pub fn extract_brawler_metadata_map(
    list: &[BrawlApiBrawlerDto],
) -> BTreeMap<u64, BrawlerMetadataDto> {
    let mut metadata = BTreeMap::new();
    for brawler in list {
        let brawler_class = brawler
            .class
            .as_ref()
            .and_then(|class| trimmed_non_empty(class.name.as_deref()));
        let rarity = brawler
            .rarity
            .as_ref()
            .and_then(|rarity| trimmed_non_empty(rarity.name.as_deref()));
        let rarity_color = brawler
            .rarity
            .as_ref()
            .and_then(|rarity| valid_rarity_color(rarity.color.as_deref()));
        metadata.insert(
            brawler.id,
            BrawlerMetadataDto {
                id: brawler.id,
                name: brawler.name.trim().to_string(),
                brawler_class,
                rarity,
                rarity_color,
            },
        );
    }
    metadata
}

/// Prefer borderless `imageUrl2`, falling back to bordered `imageUrl`.
pub fn select_brawler_icon_url(brawler: &BrawlApiBrawlerDto) -> Option<&str> {
    let borderless = brawler
        .image_url2
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    borderless.or_else(|| {
        brawler
            .image_url
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    })
}

/// Sniff a supported image content type from magic bytes only.
pub fn detect_image_content_type(bytes: &[u8]) -> Option<&'static str> {
    const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if bytes.starts_with(&PNG_MAGIC) {
        return Some("image/png");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    None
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

#[cfg(feature = "native")]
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
#[cfg(feature = "native")]
#[derive(Debug, Clone)]
pub struct BrawlApiClientConfig {
    pub base_url: String,
    pub cache_dir: PathBuf,
    pub static_ttl_secs: u64,
}

#[cfg(feature = "native")]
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
#[cfg(feature = "native")]
#[derive(Clone)]
pub struct BrawlApiClient {
    config: BrawlApiClientConfig,
    http: reqwest::Client,
    cdn_http: reqwest::Client,
    cache: DiskCache,
}

#[cfg(feature = "native")]
impl fmt::Debug for BrawlApiClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BrawlApiClient")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "native")]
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

        let cdn_redirect_policy = Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_REDIRECT_HOPS {
                return attempt.error("too many redirects");
            }
            match validate_icon_redirect_url(attempt.url()) {
                Ok(()) => attempt.follow(),
                Err(_) => attempt.error("redirect blocked by Brawl CDN host allowlist"),
            }
        });
        let cdn_http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(CDN_CONNECT_TIMEOUT_SECS))
            .timeout(Duration::from_secs(CDN_REQUEST_TIMEOUT_SECS))
            .redirect(cdn_redirect_policy)
            .build()
            .map_err(|err| DataError::Http(sanitize_reqwest_error(&err)))?;

        let cache = DiskCache::new(&config.cache_dir);
        Ok(Self {
            config,
            http,
            cdn_http,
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

    /// Fetch normalized class/rarity metadata, reusing the cached `/v1/brawlers` payload.
    pub async fn fetch_brawler_metadata(
        &self,
        force_refresh: bool,
    ) -> Result<BTreeMap<u64, BrawlerMetadataDto>, DataError> {
        let value = self.fetch_brawlers(force_refresh).await?;
        let brawlers = parse_brawlapi_brawlers_value(value)?;
        Ok(extract_brawler_metadata_map(&brawlers))
    }

    /// Fetch and cache the validated `brawler_id -> icon_url` map from BrawlAPI.
    pub async fn fetch_brawler_icon_urls(
        &self,
        force_refresh: bool,
    ) -> Result<HashMap<u64, String>, DataError> {
        if !force_refresh {
            let now = current_epoch_secs();
            if let Some(cached) = self.cache.read_if_fresh::<HashMap<u64, String>>(
                BRAWLER_ICON_URLS_CACHE_KEY,
                ICON_URLS_CACHE_TTL_SECS,
                now,
            )? {
                return Ok(cached);
            }
        }

        let url = build_endpoint_url(&self.config.base_url, "brawlers")?;
        let bytes = self.fetch_bytes(&url).await?;
        let brawlers = parse_brawlapi_brawlers_json(&bytes)?;

        let mut urls = HashMap::new();
        for brawler in brawlers {
            if brawler.id == 0 {
                continue;
            }
            let Some(raw_icon_url) = select_brawler_icon_url(&brawler) else {
                continue;
            };
            if let Ok(validated) = validate_icon_url(raw_icon_url) {
                urls.insert(brawler.id, validated.to_string());
            }
        }

        self.cache.write_now(BRAWLER_ICON_URLS_CACHE_KEY, &urls)?;
        Ok(urls)
    }

    /// Fetch a bounded, magic-byte-validated brawler portrait from the CDN.
    pub async fn fetch_icon_bytes(&self, url: &str) -> Result<(Vec<u8>, &'static str), DataError> {
        let validated = validate_icon_url(url)?;
        let mut response = self
            .cdn_http
            .get(validated)
            .send()
            .await
            .map_err(|err| DataError::Http(sanitize_reqwest_error(&err)))?;

        let status = response.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(DataError::IconNotFound);
        }
        if status != reqwest::StatusCode::OK {
            return Err(DataError::Http(format!(
                "icon upstream returned HTTP {}",
                status.as_u16()
            )));
        }
        if response
            .content_length()
            .is_some_and(|len| len > MAX_ICON_BYTES as u64)
        {
            return Err(DataError::IconTooLarge);
        }

        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|err| DataError::Http(sanitize_reqwest_error(&err)))?
        {
            if bytes.len().saturating_add(chunk.len()) > MAX_ICON_BYTES {
                return Err(DataError::IconTooLarge);
            }
            bytes.extend_from_slice(&chunk);
        }

        let content_type =
            detect_image_content_type(&bytes).ok_or(DataError::UnsupportedIconContentType)?;
        Ok((bytes, content_type))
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

    #[test]
    fn parses_brawlapi_brawlers_and_prefers_borderless_icon() {
        let payload = br#"{
            "list": [
                {
                    "id": 16000110,
                    "name": "Vince",
                    "imageUrl": "https://cdn.brawlify.com/brawlers/borders/16000110.png",
                    "imageUrl2": "https://cdn.brawlify.com/brawlers/borderless/16000110.png",
                    "imageUrl3": "https://cdn.brawlify.com/brawlers/emoji/16000110.png"
                },
                {
                    "id": 16000111,
                    "name": "Fallback",
                    "imageUrl": "https://cdn.brawlify.com/brawlers/borders/16000111.png"
                },
                {
                    "id": 16000112,
                    "name": "EmptyBorderless",
                    "imageUrl": "https://cdn.brawlify.com/brawlers/borders/16000112.png",
                    "imageUrl2": "   "
                },
                {
                    "id": 16000113,
                    "name": "NoImages"
                }
            ]
        }"#;

        let brawlers = parse_brawlapi_brawlers_json(payload).expect("parse brawlers");
        assert_eq!(brawlers.len(), 4);
        assert_eq!(brawlers[0].id, 16000110);
        assert_eq!(brawlers[0].name, "Vince");
        assert_eq!(
            brawlers[0].image_url3.as_deref(),
            Some("https://cdn.brawlify.com/brawlers/emoji/16000110.png")
        );
        assert_eq!(
            select_brawler_icon_url(&brawlers[0]),
            Some("https://cdn.brawlify.com/brawlers/borderless/16000110.png")
        );
        assert_eq!(
            select_brawler_icon_url(&brawlers[1]),
            Some("https://cdn.brawlify.com/brawlers/borders/16000111.png")
        );
        assert_eq!(
            select_brawler_icon_url(&brawlers[2]),
            Some("https://cdn.brawlify.com/brawlers/borders/16000112.png")
        );
        assert_eq!(select_brawler_icon_url(&brawlers[3]), None);
    }

    #[test]
    fn validates_icon_url_and_redirects_strictly() {
        let good = "https://cdn.brawlify.com/brawlers/borderless/16000110.png";
        let parsed = validate_icon_url(good).expect("valid icon URL");
        assert_eq!(parsed.host_str(), Some("cdn.brawlify.com"));
        assert!(validate_icon_redirect_url(&parsed).is_ok());

        for bad in [
            "http://cdn.brawlify.com/brawlers/borderless/16000110.png",
            "https://evil.example/brawlers/borderless/16000110.png",
            "https://api.brawlapi.com/brawlers/borderless/16000110.png",
            "https://user:pass@cdn.brawlify.com/brawlers/borderless/16000110.png",
            "https://cdn.brawlify.com/brawlers/borderless/16000110.png?token=x",
            "https://cdn.brawlify.com/brawlers/borderless/16000110.png#frag",
            "https://cdn.brawlify.com:8443/brawlers/borderless/16000110.png",
        ] {
            assert!(
                matches!(
                    validate_icon_url(bad),
                    Err(DataError::DisallowedHost { .. })
                ),
                "expected DisallowedHost for {bad:?}"
            );
            let url = Url::parse(bad).expect("parse bad icon URL");
            assert!(
                matches!(
                    validate_icon_redirect_url(&url),
                    Err(DataError::DisallowedHost { .. })
                ),
                "expected redirect rejection for {bad:?}"
            );
        }
    }

    #[test]
    fn extracts_brawler_metadata_with_trimming_and_color_validation() {
        let payload = br##"{
            "list": [
                {
                    "id": 16000110,
                    "name": "Vince",
                    "class": {"id": 1, "name": "Damage Dealer"},
                    "rarity": {"id": 5, "name": "Mythic", "color": "#fe5e72"},
                    "imageUrl": "https://cdn.brawlify.com/brawlers/borders/16000110.png",
                    "imageUrl2": "https://cdn.brawlify.com/brawlers/borderless/16000110.png",
                    "imageUrl3": "https://cdn.brawlify.com/brawlers/emoji/16000110.png"
                },
                {
                    "id": 16000111,
                    "name": "  Trimmed  ",
                    "class": {"id": 2, "name": "  Support  "},
                    "rarity": {"id": 2, "name": "  Rare  ", "color": " #AABBCC "}
                },
                {
                    "id": 16000112,
                    "name": "BadColor",
                    "class": {"id": 3, "name": "   "},
                    "rarity": {"id": 3, "name": "Epic", "color": "#12345"}
                },
                {
                    "id": 16000113,
                    "name": "Nulls",
                    "class": null,
                    "rarity": null
                },
                {
                    "id": 16000114,
                    "name": "InvalidHex",
                    "rarity": {"id": 4, "name": "Legendary", "color": "#GGGGGG"}
                },
                {
                    "id": 16000115,
                    "name": "EmptyFields",
                    "class": {"id": 4, "name": null},
                    "rarity": {"id": 4, "name": "  ", "color": null}
                }
            ]
        }"##;

        let brawlers = parse_brawlapi_brawlers_json(payload).expect("parse brawlers");
        assert_eq!(
            select_brawler_icon_url(&brawlers[0]),
            Some("https://cdn.brawlify.com/brawlers/borderless/16000110.png")
        );

        let metadata = extract_brawler_metadata_map(&brawlers);
        assert_eq!(metadata.len(), 6);

        let vince = metadata.get(&16000110).expect("Vince metadata");
        assert_eq!(vince.name, "Vince");
        assert_eq!(vince.brawler_class.as_deref(), Some("Damage Dealer"));
        assert_eq!(vince.rarity.as_deref(), Some("Mythic"));
        assert_eq!(vince.rarity_color.as_deref(), Some("#fe5e72"));
        let serialized = serde_json::to_value(vince).expect("serialize metadata");
        assert_eq!(serialized["class"], "Damage Dealer");
        assert_eq!(serialized["rarity"], "Mythic");
        assert_eq!(serialized["rarity_color"], "#fe5e72");

        let trimmed = metadata.get(&16000111).expect("Trimmed metadata");
        assert_eq!(trimmed.name, "Trimmed");
        assert_eq!(trimmed.brawler_class.as_deref(), Some("Support"));
        assert_eq!(trimmed.rarity.as_deref(), Some("Rare"));
        assert_eq!(trimmed.rarity_color.as_deref(), Some("#AABBCC"));

        let bad_color = metadata.get(&16000112).expect("BadColor metadata");
        assert_eq!(bad_color.brawler_class, None);
        assert_eq!(bad_color.rarity.as_deref(), Some("Epic"));
        assert_eq!(bad_color.rarity_color, None);

        let nulls = metadata.get(&16000113).expect("Nulls metadata");
        assert_eq!(nulls.brawler_class, None);
        assert_eq!(nulls.rarity, None);
        assert_eq!(nulls.rarity_color, None);

        let invalid_hex = metadata.get(&16000114).expect("InvalidHex metadata");
        assert_eq!(invalid_hex.rarity.as_deref(), Some("Legendary"));
        assert_eq!(invalid_hex.rarity_color, None);

        let empty = metadata.get(&16000115).expect("EmptyFields metadata");
        assert_eq!(empty.brawler_class, None);
        assert_eq!(empty.rarity, None);
        assert_eq!(empty.rarity_color, None);
    }

    #[test]
    fn detects_image_content_type_from_magic_bytes() {
        let png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";
        let webp = b"RIFF\x24\x00\x00\x00WEBPVP8 ";
        let jpeg = b"\xFF\xD8\xFF\xE0\x00\x10JFIF";

        assert_eq!(detect_image_content_type(png), Some("image/png"));
        assert_eq!(detect_image_content_type(webp), Some("image/webp"));
        assert_eq!(detect_image_content_type(jpeg), Some("image/jpeg"));

        for bad in [
            b"<!doctype html><html></html>".as_slice(),
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>".as_slice(),
            b"{\"error\":\"not an image\"}".as_slice(),
            b"RIFF\x24\x00\x00\x00AVI ".as_slice(),
            b"".as_slice(),
        ] {
            assert_eq!(detect_image_content_type(bad), None);
        }
    }
}
