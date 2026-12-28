#[cfg(feature = "native")]
use std::fmt;
#[cfg(feature = "native")]
use std::path::PathBuf;
#[cfg(feature = "native")]
use std::time::Duration;

#[cfg(feature = "native")]
use reqwest::redirect::Policy;
use url::Url;

use bs_core::PlayerProfile;

#[cfg(feature = "native")]
use crate::cache::{DiskCache, current_epoch_secs};
use crate::dto::{BrawlerInfoDto, BrawlersListDto, EventRotationItemDto, PlayerDto};
use crate::error::DataError;

/// Hosts allowed for the official Brawl Stars API and its proxy.
pub const BRAWL_HOST_ALLOWLIST: [&str; 2] = ["api.brawlstars.com", "bsproxy.royaleapi.dev"];

#[cfg(feature = "native")]
const CONNECT_TIMEOUT_SECS: u64 = 10;
#[cfg(feature = "native")]
const REQUEST_TIMEOUT_SECS: u64 = 15;
#[cfg(feature = "native")]
const OUTER_TIMEOUT_SECS: u64 = 20;
#[cfg(feature = "native")]
const MAX_REDIRECT_HOPS: usize = 5;

#[cfg(feature = "native")]
const PLAYER_CACHE_PREFIX: &str = "brawl_player_";
#[cfg(feature = "native")]
const BRAWLERS_CACHE_KEY: &str = "brawl_brawlers";
#[cfg(feature = "native")]
const EVENT_ROTATION_CACHE_KEY: &str = "brawl_event_rotation";

fn validate_allowed_url(
    url: &Url,
    raw_url: &str,
    allowlist: &[&str],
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
    if !allowlist
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
    {
        return Err(DataError::DisallowedHost {
            url: raw_url.to_string(),
            reason: format!("host '{host}' is not in the allowlist"),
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

/// Validate an HTTPS base URL against the Brawl Stars host allowlist.
pub fn validate_base_url(base_url: &str) -> Result<Url, DataError> {
    let url = Url::parse(base_url).map_err(|_| DataError::DisallowedHost {
        url: base_url.to_string(),
        reason: "invalid URL".to_string(),
    })?;
    validate_allowed_url(&url, base_url, &BRAWL_HOST_ALLOWLIST, true)?;
    Ok(url)
}

/// Validate one redirect hop against the Brawl Stars host allowlist.
pub fn validate_redirect_url(url: &Url) -> Result<(), DataError> {
    validate_allowed_url(url, url.as_str(), &BRAWL_HOST_ALLOWLIST, false)
}

/// Build `<base_url>/players/%23<TAG>` using `bs-core` tag normalization.
pub fn build_player_url(base_url: &str, raw_tag: &str) -> Result<String, DataError> {
    let base = validate_base_url(base_url)?;
    let normalized = bs_core::normalize_player_tag(raw_tag)?;
    let encoded = bs_core::encode_tag_for_url(&normalized);
    let trimmed_base = base.as_str().trim_end_matches('/');
    Ok(format!("{trimmed_base}/players/{encoded}"))
}

/// Build `<base_url>/<endpoint>` after validating the base URL allowlist.
pub fn build_endpoint_url(base_url: &str, endpoint: &str) -> Result<String, DataError> {
    let base = validate_base_url(base_url)?;
    let trimmed_base = base.as_str().trim_end_matches('/');
    let trimmed_endpoint = endpoint.trim_start_matches('/');
    Ok(format!("{trimmed_base}/{trimmed_endpoint}"))
}

fn parse_error_reason(body_bytes: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(body_bytes).ok()?;
    value
        .get("reason")
        .and_then(|reason| reason.as_str())
        .map(|reason| reason.trim().to_string())
}

/// Map an upstream HTTP status into a sanitized domain error, using the
/// Supercell error `reason` field on HTTP 403 to distinguish an invalid IP from
/// invalid API credentials. The raw body is never included in the error.
pub fn map_status_error_with_body(
    status_code: u16,
    url: &str,
    player_tag: Option<&str>,
    retry_after_secs: Option<u64>,
    body_bytes: &[u8],
) -> DataError {
    match status_code {
        403 => match parse_error_reason(body_bytes).as_deref() {
            Some("accessDenied") => DataError::InvalidCredentials {
                status: status_code,
                hint: "Check that BS_API_KEY is a valid Brawl Stars developer API key \
                       and is sent as a Bearer token."
                    .to_string(),
            },
            Some("accessDenied.invalidIp") | None => DataError::UnauthorizedIp {
                status: status_code,
                hint: "Check your IP whitelist in the Brawl Stars developer portal. \
                       When using https://bsproxy.royaleapi.dev/v1, whitelist the proxy IP \
                       45.79.218.79; when calling https://api.brawlstars.com directly, \
                       whitelist your own public IP."
                    .to_string(),
            },
            Some(_) => DataError::InvalidCredentials {
                status: status_code,
                hint: "The game API rejected the request credentials or authorization. \
                       Check BS_API_KEY and the developer portal configuration."
                    .to_string(),
            },
        },
        404 => DataError::PlayerNotFound {
            tag: player_tag.unwrap_or("unknown").to_string(),
        },
        429 => DataError::RateLimited { retry_after_secs },
        _ => DataError::UpstreamStatus {
            status: status_code,
            url: url.to_string(),
        },
    }
}

/// Map an upstream HTTP status into a sanitized domain error without a body.
pub fn map_status_error(
    status_code: u16,
    url: &str,
    player_tag: Option<&str>,
    retry_after_secs: Option<u64>,
) -> DataError {
    map_status_error_with_body(status_code, url, player_tag, retry_after_secs, &[])
}

/// Parse an official player response and map it into a `PlayerProfile`.
pub fn parse_player_json(bytes: &[u8]) -> Result<PlayerProfile, DataError> {
    let dto: PlayerDto = serde_json::from_slice(bytes).map_err(|source| DataError::Json {
        context: "parse player response".to_string(),
        source,
    })?;
    Ok(dto.to_profile())
}

/// Parse an official `/brawlers` response.
pub fn parse_brawlers_json(bytes: &[u8]) -> Result<Vec<BrawlerInfoDto>, DataError> {
    let list: BrawlersListDto =
        serde_json::from_slice(bytes).map_err(|source| DataError::Json {
            context: "parse brawlers response".to_string(),
            source,
        })?;
    Ok(list.items)
}

/// Parse an official `/events/rotation` response.
pub fn parse_events_rotation_json(bytes: &[u8]) -> Result<Vec<EventRotationItemDto>, DataError> {
    serde_json::from_slice(bytes).map_err(|source| DataError::Json {
        context: "parse events rotation response".to_string(),
        source,
    })
}

/// Parse a `Retry-After` header value as whole seconds.
pub fn parse_retry_after_secs(raw: &str) -> Option<u64> {
    raw.trim().parse::<u64>().ok()
}

#[cfg(feature = "native")]
fn parse_retry_after(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    headers
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(parse_retry_after_secs)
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

/// Configuration for [`BrawlClient`].
#[cfg(feature = "native")]
#[derive(Clone)]
pub struct BrawlClientConfig {
    pub base_url: String,
    pub api_key: String,
    pub cache_dir: PathBuf,
    pub player_ttl_secs: u64,
    pub static_ttl_secs: u64,
}

#[cfg(feature = "native")]
impl fmt::Debug for BrawlClientConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BrawlClientConfig")
            .field("base_url", &self.base_url)
            .field("api_key", &"[REDACTED]")
            .field("cache_dir", &self.cache_dir)
            .field("player_ttl_secs", &self.player_ttl_secs)
            .field("static_ttl_secs", &self.static_ttl_secs)
            .finish()
    }
}

#[cfg(feature = "native")]
impl Default for BrawlClientConfig {
    fn default() -> Self {
        Self {
            base_url: "https://api.brawlstars.com/v1".to_string(),
            api_key: String::new(),
            cache_dir: PathBuf::from(".cache"),
            player_ttl_secs: 300,
            static_ttl_secs: 86_400,
        }
    }
}

/// Async Brawl Stars API client with host allowlisting and disk caching.
#[cfg(feature = "native")]
#[derive(Clone)]
pub struct BrawlClient {
    config: BrawlClientConfig,
    http: reqwest::Client,
    cache: DiskCache,
}

#[cfg(feature = "native")]
impl fmt::Debug for BrawlClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BrawlClient")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "native")]
impl BrawlClient {
    pub fn new(config: BrawlClientConfig) -> Result<Self, DataError> {
        validate_base_url(&config.base_url)?;

        let redirect_policy = Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_REDIRECT_HOPS {
                return attempt.error("too many redirects");
            }
            match validate_redirect_url(attempt.url()) {
                Ok(()) => attempt.follow(),
                Err(_) => attempt.error("redirect blocked by host allowlist"),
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

    pub fn config(&self) -> &BrawlClientConfig {
        &self.config
    }

    pub async fn fetch_player(
        &self,
        raw_tag: &str,
        force_refresh: bool,
    ) -> Result<PlayerProfile, DataError> {
        let normalized_tag = bs_core::normalize_player_tag(raw_tag)?;
        let cache_key = format!("{PLAYER_CACHE_PREFIX}{normalized_tag}");

        if !force_refresh {
            let now = current_epoch_secs();
            if let Some(cached) = self.cache.read_if_fresh::<PlayerProfile>(
                &cache_key,
                self.config.player_ttl_secs,
                now,
            )? {
                return Ok(cached);
            }
        }

        let url = build_player_url(&self.config.base_url, &normalized_tag)?;
        let bytes = self.fetch_bytes(&url, Some(&normalized_tag)).await?;
        let profile = parse_player_json(&bytes)?;
        self.cache.write_now(&cache_key, &profile)?;
        Ok(profile)
    }

    pub async fn fetch_brawlers(
        &self,
        force_refresh: bool,
    ) -> Result<Vec<BrawlerInfoDto>, DataError> {
        if !force_refresh {
            let now = current_epoch_secs();
            if let Some(cached) = self.cache.read_if_fresh::<Vec<BrawlerInfoDto>>(
                BRAWLERS_CACHE_KEY,
                self.config.static_ttl_secs,
                now,
            )? {
                return Ok(cached);
            }
        }

        let url = build_endpoint_url(&self.config.base_url, "brawlers")?;
        let bytes = self.fetch_bytes(&url, None).await?;
        let items = parse_brawlers_json(&bytes)?;
        self.cache.write_now(BRAWLERS_CACHE_KEY, &items)?;
        Ok(items)
    }

    pub async fn fetch_event_rotation(
        &self,
        force_refresh: bool,
    ) -> Result<Vec<EventRotationItemDto>, DataError> {
        if !force_refresh {
            let now = current_epoch_secs();
            if let Some(cached) = self.cache.read_if_fresh::<Vec<EventRotationItemDto>>(
                EVENT_ROTATION_CACHE_KEY,
                self.config.static_ttl_secs,
                now,
            )? {
                return Ok(cached);
            }
        }

        let url = build_endpoint_url(&self.config.base_url, "events/rotation")?;
        let bytes = self.fetch_bytes(&url, None).await?;
        let items = parse_events_rotation_json(&bytes)?;
        self.cache.write_now(EVENT_ROTATION_CACHE_KEY, &items)?;
        Ok(items)
    }

    async fn fetch_bytes(&self, url: &str, player_tag: Option<&str>) -> Result<Vec<u8>, DataError> {
        let request = self.http.get(url).bearer_auth(&self.config.api_key);
        let response =
            tokio::time::timeout(Duration::from_secs(OUTER_TIMEOUT_SECS), request.send())
                .await
                .map_err(|_| DataError::Http("request timed out".to_string()))?
                .map_err(|err| DataError::Http(sanitize_reqwest_error(&err)))?;

        let status = response.status();
        if status != reqwest::StatusCode::OK {
            let retry_after_secs = parse_retry_after(response.headers());
            let body = match response.bytes().await {
                Ok(bytes) => bytes.to_vec(),
                Err(_) => Vec::new(),
            };
            return Err(map_status_error_with_body(
                status.as_u16(),
                url,
                player_tag,
                retry_after_secs,
                &body,
            ));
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
    use bs_core::CoreError;

    #[test]
    fn validate_base_url_accepts_allowlisted_https_hosts() {
        let official = validate_base_url("https://api.brawlstars.com/v1").expect("official");
        assert_eq!(official.as_str(), "https://api.brawlstars.com/v1");

        let proxy = validate_base_url("https://bsproxy.royaleapi.dev/v1").expect("proxy");
        assert_eq!(proxy.as_str(), "https://bsproxy.royaleapi.dev/v1");
    }

    #[test]
    fn validate_base_url_rejects_unsafe_urls() {
        for bad in [
            "http://api.brawlstars.com/v1",
            "https://api.brawlstars.com.evil.example/v1",
            "https://example.com/v1",
            "https://user:pass@api.brawlstars.com/v1",
            "https://user@api.brawlstars.com/v1",
            "https://api.brawlstars.com/v1?x=1",
            "https://api.brawlstars.com/v1#fragment",
            "not a url",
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
    fn validate_redirect_url_enforces_allowlist() {
        let allowed = Url::parse("https://api.brawlstars.com/players/%232PP0").expect("url");
        assert!(validate_redirect_url(&allowed).is_ok());

        for bad in [
            "http://api.brawlstars.com/players/2PP0",
            "https://example.com/players/2PP0",
            "https://user@bsproxy.royaleapi.dev/v1",
        ] {
            let url = Url::parse(bad).expect("parse bad url");
            assert!(matches!(
                validate_redirect_url(&url),
                Err(DataError::DisallowedHost { .. })
            ));
        }
    }

    #[test]
    fn build_player_url_normalizes_and_encodes_once() {
        let from_hash =
            build_player_url("https://api.brawlstars.com/v1", "#2pp0").expect("hash tag");
        assert_eq!(from_hash, "https://api.brawlstars.com/v1/players/%232PP0");
        assert!(!from_hash.contains("%2523"));

        let from_plain =
            build_player_url("https://bsproxy.royaleapi.dev/v1/", "2PP0").expect("plain tag");
        assert_eq!(
            from_plain,
            "https://bsproxy.royaleapi.dev/v1/players/%232PP0"
        );

        assert!(matches!(
            build_player_url("https://api.brawlstars.com/v1", "bad tag!"),
            Err(DataError::Core(CoreError::InvalidTag(_)))
        ));
        assert!(matches!(
            build_player_url("http://api.brawlstars.com/v1", "2PP0"),
            Err(DataError::DisallowedHost { .. })
        ));
    }

    #[test]
    fn parse_player_json_parses_2026_payload() {
        let payload = br##"{
            "tag": "#2PP0",
            "name": "CanaryPlayer",
            "trophies": 42000,
            "highestTrophies": 45000,
            "fame": 1234,
            "fameTierName": "Solar Fame",
            "rankedElo": 1560,
            "rankedRank": 7,
            "rankedRankName": "Mythic",
            "brawlers": [
                {
                    "id": 0,
                    "name": "SHELLY",
                    "power": 11,
                    "trophies": 900,
                    "highestTrophies": 1000,
                    "gadgets": [{"id": 23000000, "name": "Fast Forward"}],
                    "starPowers": [{"id": 23000001, "name": "Shell Shock"}],
                    "gears": [
                        {"id": 62000000, "name": "Speed Gear"},
                        {"id": 62000001, "name": "Health Gear"},
                        {"id": 62000002, "name": "Extra Gear"}
                    ],
                    "hyperCharges": [{"id": 1234, "name": "Hypercharge"}],
                    "buffies": {
                        "gadget": true,
                        "starPower": true,
                        "hyperCharge": false
                    },
                    "prestigeLevel": 3,
                    "skin": {"id": 7, "name": "Star Shelly"}
                },
                {
                    "name": "EL PRIMO",
                    "power": 7,
                    "gadgets": [],
                    "starPowers": [],
                    "gears": []
                }
            ],
            "someFutureField": {"nested": true}
        }"##;

        let profile = parse_player_json(payload).expect("parse 2026 payload");
        assert_eq!(profile.player_tag, "2PP0");
        assert_eq!(profile.name, "CanaryPlayer");
        assert_eq!(profile.brawlers.len(), 2);

        let shelly = &profile.brawlers[0];
        assert_eq!(shelly.name, "Shelly");
        assert_eq!(shelly.power_level, 11);
        assert!(shelly.owned_gadget);
        assert!(shelly.owned_star_power);
        assert_eq!(shelly.owned_gears, 2);
        assert!(shelly.owned_hypercharge);
        assert_eq!(shelly.buffies.owned_count(), 2);

        let primo = &profile.brawlers[1];
        assert_eq!(primo.name, "El Primo");
        assert_eq!(primo.power_level, 7);
        assert!(!primo.owned_gadget);
        assert!(!primo.owned_star_power);
        assert_eq!(primo.owned_gears, 0);
        assert!(!primo.owned_hypercharge);
        assert_eq!(primo.buffies.owned_count(), 0);

        let dto: PlayerDto = serde_json::from_slice(payload).expect("parse DTO");
        assert_eq!(dto.trophies, 42_000);
        assert_eq!(dto.highest_trophies, 45_000);
        assert_eq!(dto.fame, 1_234);
        assert_eq!(dto.fame_tier_name.as_deref(), Some("Solar Fame"));
        assert_eq!(dto.ranked_elo, Some(1_560));
        assert_eq!(dto.ranked_rank, Some(7));
        assert_eq!(dto.ranked_rank_name.as_deref(), Some("Mythic"));
        assert_eq!(dto.brawlers[0].prestige_level, Some(3));
        assert_eq!(
            dto.brawlers[0].skin.as_ref().map(|skin| skin.name.as_str()),
            Some("Star Shelly")
        );
    }

    #[test]
    fn parse_player_json_parses_legacy_payload() {
        let payload = br##"{
            "tag": "#8P2LQ0Y9R",
            "name": "LegacyPlayer",
            "trophies": 1000,
            "highestTrophies": 1200,
            "brawlers": [
                {
                    "id": 1,
                    "name": "COLT",
                    "power": 5,
                    "trophies": 200,
                    "highestTrophies": 250,
                    "gadgets": [],
                    "starPowers": [],
                    "gears": []
                }
            ]
        }"##;

        let profile = parse_player_json(payload).expect("parse legacy payload");
        assert_eq!(profile.player_tag, "8P2LQ0Y9R");
        assert_eq!(profile.name, "LegacyPlayer");
        assert_eq!(profile.brawlers.len(), 1);
        let colt = &profile.brawlers[0];
        assert_eq!(colt.name, "Colt");
        assert_eq!(colt.power_level, 5);
        assert!(!colt.owned_gadget);
        assert!(!colt.owned_star_power);
        assert_eq!(colt.owned_gears, 0);
        assert!(!colt.owned_hypercharge);
        assert_eq!(colt.buffies.owned_count(), 0);
    }

    #[test]
    fn parse_brawlers_and_event_rotation_json() {
        let brawlers_payload = br#"{
            "items": [
                {"id": 0, "name": "SHELLY", "extra": true},
                {"name": "COLT"}
            ],
            "extraTopLevel": 1
        }"#;
        let brawlers = parse_brawlers_json(brawlers_payload).expect("parse brawlers");
        assert_eq!(brawlers.len(), 2);
        assert_eq!(brawlers[0].name, "SHELLY");
        assert_eq!(brawlers[1].name, "COLT");

        let rotation_payload = br#"[{
            "event": {"id": 1, "mode": "gemGrab", "map": "Hard Rock Mine", "slot": 2},
            "startTime": "2026-12-27T00:00:00Z",
            "endTime": "2026-12-28T00:00:00Z",
            "extra": true
        }]"#;
        let rotation = parse_events_rotation_json(rotation_payload).expect("parse events rotation");
        assert_eq!(rotation.len(), 1);
        assert_eq!(rotation[0].event.mode, "gemGrab");
        assert_eq!(rotation[0].event.map, "Hard Rock Mine");
        assert_eq!(rotation[0].start_time, "2026-12-27T00:00:00Z");
        assert_eq!(rotation[0].end_time, "2026-12-28T00:00:00Z");
    }

    #[test]
    fn map_status_error_maps_known_statuses() {
        let url = "https://api.brawlstars.com/v1/players/%232PP0";

        match map_status_error(403, url, Some("2PP0"), None) {
            DataError::UnauthorizedIp { status, hint } => {
                assert_eq!(status, 403);
                assert!(hint.contains("IP whitelist"));
                assert!(hint.contains("45.79.218.79"));
                assert!(hint.contains("https://bsproxy.royaleapi.dev/v1"));
            }
            other => panic!("expected UnauthorizedIp, got {other:?}"),
        }

        match map_status_error(404, url, Some("#2PP0"), None) {
            DataError::PlayerNotFound { tag } => assert_eq!(tag, "#2PP0"),
            other => panic!("expected PlayerNotFound, got {other:?}"),
        }

        match map_status_error(429, url, Some("2PP0"), Some(42)) {
            DataError::RateLimited { retry_after_secs } => {
                assert_eq!(retry_after_secs, Some(42));
            }
            other => panic!("expected RateLimited, got {other:?}"),
        }

        match map_status_error(500, url, Some("2PP0"), None) {
            DataError::UpstreamStatus {
                status,
                url: error_url,
            } => {
                assert_eq!(status, 500);
                assert_eq!(error_url, url);
            }
            other => panic!("expected UpstreamStatus, got {other:?}"),
        }
    }

    #[test]
    fn map_status_error_with_body_distinguishes_access_denied_reasons() {
        let url = "https://api.brawlstars.com/v1/players/%232PP0";

        let invalid_ip = map_status_error_with_body(
            403,
            url,
            Some("2PP0"),
            None,
            br#"{"reason":"accessDenied.invalidIp","message":"SECRET_CANARY_INVALID_IP"}"#,
        );
        match invalid_ip {
            DataError::UnauthorizedIp { status, hint } => {
                assert_eq!(status, 403);
                assert!(hint.contains("45.79.218.79"));
                assert!(!hint.contains("SECRET_CANARY_INVALID_IP"));
            }
            other => panic!("expected UnauthorizedIp, got {other:?}"),
        }

        let invalid_credentials = map_status_error_with_body(
            403,
            url,
            Some("2PP0"),
            None,
            br#"{"reason":"accessDenied","message":"SECRET_CANARY_ACCESS_DENIED"}"#,
        );
        match invalid_credentials {
            DataError::InvalidCredentials { status, hint } => {
                assert_eq!(status, 403);
                assert!(hint.contains("BS_API_KEY"));
                assert!(!hint.contains("SECRET_CANARY_ACCESS_DENIED"));
            }
            other => panic!("expected InvalidCredentials, got {other:?}"),
        }
    }

    #[test]
    fn parse_retry_after_secs_trims_and_parses_whole_seconds() {
        assert_eq!(parse_retry_after_secs("42"), Some(42));
        assert_eq!(parse_retry_after_secs(" 120 \t"), Some(120));
        assert_eq!(parse_retry_after_secs(""), None);
        assert_eq!(
            parse_retry_after_secs("Wed, 21 Oct 2015 07:28:00 GMT"),
            None
        );
        assert_eq!(parse_retry_after_secs("-1"), None);
    }

    #[test]
    fn build_endpoint_url_joins_and_validates_base() {
        assert_eq!(
            build_endpoint_url("https://api.brawlstars.com/v1/", "/brawlers").expect("endpoint"),
            "https://api.brawlstars.com/v1/brawlers"
        );
        assert!(matches!(
            build_endpoint_url("https://example.com/v1", "brawlers"),
            Err(DataError::DisallowedHost { .. })
        ));
    }
}

#[cfg(all(test, feature = "native"))]
mod native_tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn debug_redacts_api_key_canary() {
        let config = BrawlClientConfig {
            base_url: "https://api.brawlstars.com/v1".to_string(),
            api_key: "SECRET_CANARY_JWT_123".to_string(),
            cache_dir: PathBuf::from(".cache"),
            player_ttl_secs: 60,
            static_ttl_secs: 3600,
        };

        let config_debug = format!("{config:?}");
        assert!(!config_debug.contains("SECRET_CANARY_JWT_123"));
        assert!(config_debug.contains("api_key: \"[REDACTED]\""));

        let client = BrawlClient::new(config).expect("build client");
        let client_debug = format!("{client:?}");
        assert!(!client_debug.contains("SECRET_CANARY_JWT_123"));
        assert!(client_debug.contains("[REDACTED]"));
    }

    #[test]
    fn new_client_rejects_disallowed_base_url() {
        let config = BrawlClientConfig {
            base_url: "http://api.brawlstars.com/v1".to_string(),
            ..BrawlClientConfig::default()
        };
        assert!(matches!(
            BrawlClient::new(config),
            Err(DataError::DisallowedHost { .. })
        ));
    }
}
