//! Pure Worker logic: routing, query parsing, error mapping, and response
//! shapes shared with `bs-api`. No worker/JS bindings live here so it can be
//! unit-tested on native targets.

use std::collections::{BTreeMap, HashMap, HashSet};

use bs_core::{
    CoreError, MapPool, MapRecommendation, MetaCatalog, ModeRankedSummary, PlayerProfile,
    RankedReadinessSummary, UpgradeConfig, UpgradeRecommendation, UpgradeStrategy,
    normalize_player_tag,
};
use bs_data::{
    BrawlApiBrawlerDto, BrawlerMetadataDto, DataError, EventRotationItemDto, GroupedEventDto,
};
use serde::Serialize;

pub const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; style-src 'self'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'";
pub const DISCLAIMER: &str = "This content is not affiliated with, endorsed, sponsored, or specifically approved by Supercell and Supercell is not responsible for it. See Supercell's Fan Content Policy.";

pub const SECURITY_HEADERS: [(&str, &str); 4] = [
    ("Content-Security-Policy", CONTENT_SECURITY_POLICY),
    ("X-Content-Type-Options", "nosniff"),
    ("X-Frame-Options", "DENY"),
    ("Referrer-Policy", "no-referrer"),
];

pub const DEFAULT_API_BASE_URL: &str = "https://bsproxy.royaleapi.dev/v1";
pub const BRAWLAPI_BASE_URL: &str = "https://api.brawlapi.com/v1";

pub const PLAYER_CACHE_TTL_SECS: u64 = 180;
pub const EVENTS_CACHE_TTL_SECS: u64 = 300;
pub const ICON_URL_MAP_TTL_SECS: u64 = 86_400;
pub const MAX_REDIRECT_HOPS: usize = 5;

pub const HEALTH_CACHE_CONTROL: &str = "no-store";
pub const METADATA_CACHE_CONTROL: &str = "public, max-age=86400";
pub const ICON_HIT_CACHE_CONTROL: &str = "public, max-age=86400";
pub const ICON_MISS_CACHE_CONTROL: &str = "public, max-age=3600";
pub const EVENTS_CACHE_CONTROL: &str = "public, max-age=300";
pub const PLAYER_CACHE_CONTROL: &str = "public, max-age=180";

/// Worker API error mirroring `bs-api`'s `ApiError` status/code/message table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    InvalidTag,
    BadRequest(String),
    PlayerNotFound,
    NotFound,
    MethodNotAllowed,
    RateLimited { retry_after_secs: Option<u64> },
    UpstreamAuth,
    UpstreamUnavailable,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorParts {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
    pub retry_after_secs: Option<u64>,
}

impl ApiError {
    pub fn from_core(error: CoreError) -> Self {
        match error {
            CoreError::InvalidTag(_) => Self::InvalidTag,
            CoreError::InvalidMetaConfig(_)
            | CoreError::NonFiniteScore(_)
            | CoreError::UnknownBrawler(_) => Self::Internal,
        }
    }

    pub fn from_data(error: DataError) -> Self {
        match error {
            DataError::Core(core) => Self::from_core(core),
            DataError::PlayerNotFound { .. } => Self::PlayerNotFound,
            DataError::IconNotFound => Self::NotFound,
            DataError::IconTooLarge | DataError::UnsupportedIconContentType => {
                Self::UpstreamUnavailable
            }
            DataError::RateLimited { retry_after_secs } => Self::RateLimited { retry_after_secs },
            DataError::UnauthorizedIp { .. } | DataError::InvalidCredentials { .. } => {
                Self::UpstreamAuth
            }
            DataError::UpstreamStatus { status, .. } => {
                if status == 403 {
                    Self::UpstreamAuth
                } else {
                    Self::UpstreamUnavailable
                }
            }
            DataError::Http(_) | DataError::DisallowedHost { .. } => Self::UpstreamUnavailable,
            DataError::InvalidConfig(_)
            | DataError::Io { .. }
            | DataError::Json { .. }
            | DataError::Toml { .. }
            | DataError::CacheCorruption(_) => Self::Internal,
        }
    }

    /// Map errors from the BrawlAPI/CDN icon source the way `bs-api`'s
    /// `BrawlIconDataSource` does: local/parse failures are internal, while
    /// upstream transport/status failures are sanitized 502s.
    pub fn from_icon_source(error: DataError) -> Self {
        match error {
            DataError::Io { .. }
            | DataError::Json { .. }
            | DataError::CacheCorruption(_)
            | DataError::InvalidConfig(_) => Self::Internal,
            DataError::IconNotFound => Self::NotFound,
            _ => Self::UpstreamUnavailable,
        }
    }

    pub fn parts(&self) -> ErrorParts {
        let (status, code, message, retry_after_secs) = match self {
            Self::InvalidTag => (400, "invalid_tag", "invalid player tag".to_string(), None),
            Self::BadRequest(message) => (400, "bad_request", message.clone(), None),
            Self::PlayerNotFound => (
                404,
                "player_not_found",
                "player not found".to_string(),
                None,
            ),
            Self::NotFound => (404, "not_found", "not found".to_string(), None),
            Self::MethodNotAllowed => (
                405,
                "method_not_allowed",
                "method not allowed".to_string(),
                None,
            ),
            Self::RateLimited { retry_after_secs } => (
                429,
                "rate_limited",
                "rate limited".to_string(),
                *retry_after_secs,
            ),
            Self::UpstreamAuth => (
                502,
                "upstream_auth_failed",
                "upstream game API authorization failed".to_string(),
                None,
            ),
            Self::UpstreamUnavailable => (
                502,
                "upstream_unavailable",
                "upstream game API unavailable".to_string(),
                None,
            ),
            Self::Internal => (
                500,
                "internal_error",
                "internal server error".to_string(),
                None,
            ),
        };
        ErrorParts {
            status,
            code,
            message,
            retry_after_secs,
        }
    }
}

/// Normalize and validate a raw player tag, mapping failures to `invalid_tag`.
pub fn normalize_tag(raw: &str) -> Result<String, ApiError> {
    normalize_player_tag(raw).map_err(|_| ApiError::InvalidTag)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    FaviconIco,
    Health,
    BrawlerMetadata,
    BrawlerIcon(String),
    EventsActive,
    PlayerPlan(String),
    PlayerMaps(String),
    NotFound,
}

/// Classify a raw request path (without query string) into a Worker route.
pub fn classify_route(path: &str) -> Route {
    match path {
        "/favicon.ico" => return Route::FaviconIco,
        "/api/v1/health" => return Route::Health,
        "/api/v1/brawlers/metadata" => return Route::BrawlerMetadata,
        "/api/v1/events/active" => return Route::EventsActive,
        _ => {}
    }

    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match segments.as_slice() {
        ["api", "v1", "brawlers", id, "icon"] if !id.is_empty() => {
            Route::BrawlerIcon((*id).to_string())
        }
        ["api", "v1", "players", tag, "plan"] if !tag.is_empty() => {
            Route::PlayerPlan((*tag).to_string())
        }
        ["api", "v1", "players", tag, "maps"] if !tag.is_empty() => {
            Route::PlayerMaps((*tag).to_string())
        }
        _ => Route::NotFound,
    }
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Percent-decode a URL component. Invalid `%XX` escapes or non-UTF-8 output
/// return `None`.
pub fn percent_decode(raw: &str, plus_as_space: bool) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if plus_as_space && byte == b'+' {
            output.push(b' ');
            index += 1;
        } else if byte == b'%' {
            let high = hex_value(*bytes.get(index + 1)?)?;
            let low = hex_value(*bytes.get(index + 2)?)?;
            output.push((high << 4) | low);
            index += 3;
        } else {
            output.push(byte);
            index += 1;
        }
    }
    String::from_utf8(output).ok()
}

/// Percent-decode a raw path segment (for example `%232PP0` -> `#2PP0`).
pub fn decode_path_segment(raw: &str) -> Option<String> {
    percent_decode(raw, false)
}

fn invalid_query_parameters() -> ApiError {
    ApiError::BadRequest("invalid query parameters".to_string())
}

fn parse_query_pairs(raw_query: &str) -> Result<Vec<(String, String)>, ApiError> {
    let mut pairs = Vec::new();
    if raw_query.is_empty() {
        return Ok(pairs);
    }
    for part in raw_query.split('&') {
        if part.is_empty() {
            continue;
        }
        let (raw_key, raw_value) = match part.split_once('=') {
            Some((key, value)) => (key, value),
            None => (part, ""),
        };
        let key = percent_decode(raw_key, true).ok_or_else(invalid_query_parameters)?;
        let value = percent_decode(raw_value, true).ok_or_else(invalid_query_parameters)?;
        pairs.push((key, value));
    }
    Ok(pairs)
}

fn set_query_field<T>(slot: &mut Option<T>, value: T) -> Result<(), ApiError> {
    if slot.is_some() {
        return Err(invalid_query_parameters());
    }
    *slot = Some(value);
    Ok(())
}

fn parse_u32_value(value: &str) -> Result<u32, ApiError> {
    value.parse::<u32>().map_err(|_| invalid_query_parameters())
}

fn parse_usize_value(value: &str) -> Result<usize, ApiError> {
    value
        .parse::<usize>()
        .map_err(|_| invalid_query_parameters())
}

fn parse_f64_value(value: &str) -> Result<f64, ApiError> {
    value.parse::<f64>().map_err(|_| invalid_query_parameters())
}

fn parse_bool_value(value: &str) -> Result<bool, ApiError> {
    value
        .parse::<bool>()
        .map_err(|_| invalid_query_parameters())
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct PlanQuery {
    pub coins: Option<u32>,
    pub pp: Option<u32>,
    pub coin_weight: Option<f64>,
    pub pp_weight: Option<f64>,
    pub include_buffies: Option<bool>,
    pub include_unrated: Option<bool>,
    pub top: Option<usize>,
    pub strategy: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedPlanQuery {
    pub coins: Option<u32>,
    pub pp: Option<u32>,
    pub coin_weight: f64,
    pub pp_weight: f64,
    pub include_buffies: bool,
    pub include_unrated: bool,
    pub top: usize,
    pub strategy: UpgradeStrategy,
}

fn parse_strategy(raw: Option<&str>) -> Result<UpgradeStrategy, ApiError> {
    match raw {
        None | Some("resource_efficiency") => Ok(UpgradeStrategy::ResourceEfficiency),
        Some("ranked_efficiency") => Ok(UpgradeStrategy::RankedEfficiency),
        Some(_) => Err(ApiError::BadRequest(
            "strategy must be 'resource_efficiency' or 'ranked_efficiency'".to_string(),
        )),
    }
}

pub fn parse_plan_query(raw_query: &str) -> Result<PlanQuery, ApiError> {
    let mut query = PlanQuery::default();
    for (key, value) in parse_query_pairs(raw_query)? {
        match key.as_str() {
            "coins" => set_query_field(&mut query.coins, parse_u32_value(&value)?)?,
            "pp" => set_query_field(&mut query.pp, parse_u32_value(&value)?)?,
            "coin_weight" => set_query_field(&mut query.coin_weight, parse_f64_value(&value)?)?,
            "pp_weight" => set_query_field(&mut query.pp_weight, parse_f64_value(&value)?)?,
            "include_buffies" => {
                set_query_field(&mut query.include_buffies, parse_bool_value(&value)?)?
            }
            "include_unrated" => {
                set_query_field(&mut query.include_unrated, parse_bool_value(&value)?)?
            }
            "top" => set_query_field(&mut query.top, parse_usize_value(&value)?)?,
            "strategy" => set_query_field(&mut query.strategy, value)?,
            _ => {}
        }
    }
    Ok(query)
}

pub fn validate_weights(coin_weight: f64, pp_weight: f64) -> Result<(), ApiError> {
    if !coin_weight.is_finite() || !pp_weight.is_finite() {
        return Err(ApiError::BadRequest(
            "coin_weight and pp_weight must be finite numbers".to_string(),
        ));
    }
    if coin_weight < 0.0 || pp_weight < 0.0 {
        return Err(ApiError::BadRequest(
            "coin_weight and pp_weight must be non-negative".to_string(),
        ));
    }
    Ok(())
}

impl PlanQuery {
    pub fn resolve(self) -> Result<ResolvedPlanQuery, ApiError> {
        let coin_weight = self.coin_weight.unwrap_or(1.0);
        let pp_weight = self.pp_weight.unwrap_or(2.0);
        validate_weights(coin_weight, pp_weight)?;

        let top = self.top.unwrap_or(0);
        if top > 250 {
            return Err(ApiError::BadRequest(
                "top must be between 0 and 250".to_string(),
            ));
        }
        let strategy = parse_strategy(self.strategy.as_deref())?;

        Ok(ResolvedPlanQuery {
            coins: self.coins,
            pp: self.pp,
            coin_weight,
            pp_weight,
            include_buffies: self.include_buffies.unwrap_or(true),
            include_unrated: self.include_unrated.unwrap_or(true),
            top,
            strategy,
        })
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MapsQuery {
    pub mode: Option<String>,
    pub top: Option<usize>,
    pub active_only: Option<bool>,
    pub pool: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedMapsQuery {
    pub mode_filter: Option<String>,
    pub top: usize,
    pub active_only: bool,
    pub pool: MapPool,
}

fn parse_pool(raw: Option<&str>) -> Result<MapPool, ApiError> {
    match raw {
        None | Some("all") => Ok(MapPool::All),
        Some("ranked") => Ok(MapPool::Ranked),
        Some(_) => Err(ApiError::BadRequest(
            "pool must be 'all' or 'ranked'".to_string(),
        )),
    }
}

pub fn parse_maps_query(raw_query: &str) -> Result<MapsQuery, ApiError> {
    let mut query = MapsQuery::default();
    for (key, value) in parse_query_pairs(raw_query)? {
        match key.as_str() {
            "mode" => set_query_field(&mut query.mode, value)?,
            "top" => set_query_field(&mut query.top, parse_usize_value(&value)?)?,
            "active_only" => set_query_field(&mut query.active_only, parse_bool_value(&value)?)?,
            "pool" => set_query_field(&mut query.pool, value)?,
            _ => {}
        }
    }
    Ok(query)
}

impl MapsQuery {
    pub fn resolve(self) -> Result<ResolvedMapsQuery, ApiError> {
        let top = self.top.unwrap_or(3);
        if !(1..=10).contains(&top) {
            return Err(ApiError::BadRequest(
                "top must be between 1 and 10".to_string(),
            ));
        }
        let pool = parse_pool(self.pool.as_deref())?;

        let mode_filter = self
            .mode
            .as_deref()
            .map(str::trim)
            .filter(|mode| !mode.is_empty())
            .map(str::to_string);

        Ok(ResolvedMapsQuery {
            mode_filter,
            top,
            active_only: self.active_only.unwrap_or(false),
            pool,
        })
    }
}

#[derive(Debug, Serialize)]
pub struct ErrorBody {
    pub error: String,
    pub code: &'static str,
}

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub service: &'static str,
    pub meta_brawler_count: usize,
    pub meta_map_count: usize,
    pub ranked_season: Option<u32>,
    pub ranked_map_count: usize,
    pub player_cache_ttl_secs: u64,
    pub events_cache_ttl_secs: u64,
    pub disclaimer: &'static str,
}

impl HealthResponse {
    pub fn from_meta(meta: &MetaCatalog) -> Self {
        Self {
            status: "ok",
            service: "brawl-planner-rs",
            meta_brawler_count: meta.brawlers.len(),
            meta_map_count: meta.maps.len(),
            ranked_season: meta.ranked_season,
            ranked_map_count: meta.maps.iter().filter(|map| map.in_ranked).count(),
            player_cache_ttl_secs: PLAYER_CACHE_TTL_SECS,
            events_cache_ttl_secs: EVENTS_CACHE_TTL_SECS,
            disclaimer: DISCLAIMER,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct BrawlerMetadataResponse {
    pub brawlers: BTreeMap<u64, BrawlerMetadataDto>,
    pub count: usize,
    pub source: &'static str,
}

impl BrawlerMetadataResponse {
    pub fn from_brawlers(list: &[BrawlApiBrawlerDto]) -> Self {
        let brawlers = bs_data::extract_brawler_metadata_map(list);
        let count = brawlers.len();
        Self {
            brawlers,
            count,
            source: "brawlapi",
        }
    }
}

/// Build the validated `brawler_id -> icon_url` map from BrawlAPI brawlers.
pub fn build_icon_url_map(list: &[BrawlApiBrawlerDto]) -> HashMap<u64, String> {
    let mut urls = HashMap::new();
    for brawler in list {
        if brawler.id == 0 {
            continue;
        }
        let Some(raw_icon_url) = bs_data::select_brawler_icon_url(brawler) else {
            continue;
        };
        if let Ok(validated) = bs_data::validate_icon_url(raw_icon_url) {
            urls.insert(brawler.id, validated.to_string());
        }
    }
    urls
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiveEventView {
    pub mode: String,
    pub map_name: String,
    pub windows: Vec<bs_data::EventWindowDto>,
    pub in_meta: bool,
}

#[derive(Debug, Serialize)]
pub struct ActiveEventsResponse {
    pub events: Vec<ActiveEventView>,
    pub cached_at_epoch_secs: u64,
    pub disclaimer: &'static str,
}

pub fn normalize_grouped_events(events: &[GroupedEventDto]) -> Vec<GroupedEventDto> {
    let mut normalized: Vec<GroupedEventDto> = Vec::new();
    for event in events {
        if let Some(existing) = normalized.iter_mut().find(|existing| {
            existing.mode.eq_ignore_ascii_case(&event.mode)
                && existing.map_name.eq_ignore_ascii_case(&event.map_name)
        }) {
            existing.windows.extend(event.windows.iter().cloned());
        } else {
            normalized.push(event.clone());
        }
    }
    normalized
}

pub fn group_event_rotation(items: &[EventRotationItemDto]) -> Vec<GroupedEventDto> {
    let deduplicated = bs_data::deduplicate_events(items);
    normalize_grouped_events(&deduplicated)
}

pub fn meta_has_picks(meta: &MetaCatalog, mode: &str, map_name: &str) -> bool {
    meta.maps.iter().any(|map| {
        map.mode.eq_ignore_ascii_case(mode.trim())
            && map.map_name.eq_ignore_ascii_case(map_name.trim())
            && !map.picks.is_empty()
    })
}

pub fn build_active_event_views(
    meta: &MetaCatalog,
    events: Vec<GroupedEventDto>,
) -> Vec<ActiveEventView> {
    events
        .into_iter()
        .map(|event| {
            let in_meta = meta_has_picks(meta, &event.mode, &event.map_name);
            ActiveEventView {
                mode: event.mode,
                map_name: event.map_name,
                windows: event.windows,
                in_meta,
            }
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub struct BudgetView {
    pub coins: Option<u32>,
    pub pp: Option<u32>,
    pub coin_weight: f64,
    pub pp_weight: f64,
    pub include_buffies: bool,
    pub include_unrated: bool,
}

#[derive(Debug, Serialize)]
pub struct PlanResponse {
    pub player: PlayerProfile,
    pub meta_brawler_count: usize,
    pub budget: BudgetView,
    pub rated_count: usize,
    pub unrated_count: usize,
    pub total_steps: usize,
    pub strategy: UpgradeStrategy,
    pub ranked_summary: RankedReadinessSummary,
    pub recommendations: Vec<UpgradeRecommendation>,
    pub disclaimer: &'static str,
}

pub fn compute_plan(
    meta: &MetaCatalog,
    player: PlayerProfile,
    query: ResolvedPlanQuery,
) -> Result<PlanResponse, ApiError> {
    let config = UpgradeConfig {
        coin_weight: query.coin_weight,
        pp_weight: query.pp_weight,
        owned_coins: query.coins,
        owned_pp: query.pp,
        include_buffies: query.include_buffies,
        include_unrated: query.include_unrated,
        unrated_score: 0.5,
        strategy: query.strategy,
    };
    let ranked_summary = bs_core::ranked_readiness_summary(&player, meta);
    let mut recommendations =
        bs_core::rank_upgrades(&player, meta, &config).map_err(ApiError::from_core)?;
    let total_steps = recommendations.len();
    let rated_count = recommendations
        .iter()
        .filter(|recommendation| recommendation.is_rated)
        .count();
    let unrated_count = total_steps.saturating_sub(rated_count);
    if query.top != 0 {
        recommendations.truncate(query.top);
    }

    Ok(PlanResponse {
        player,
        meta_brawler_count: meta.brawlers.len(),
        budget: BudgetView {
            coins: query.coins,
            pp: query.pp,
            coin_weight: query.coin_weight,
            pp_weight: query.pp_weight,
            include_buffies: query.include_buffies,
            include_unrated: query.include_unrated,
        },
        rated_count,
        unrated_count,
        total_steps,
        strategy: query.strategy,
        ranked_summary,
        recommendations,
        disclaimer: DISCLAIMER,
    })
}

#[derive(Debug, Serialize)]
pub struct MapsResponse {
    pub player: PlayerProfile,
    pub active_only: bool,
    pub mode_filter: Option<String>,
    pub pool: MapPool,
    pub ranked_season: Option<u32>,
    pub mode_summaries: Vec<ModeRankedSummary>,
    pub maps: Vec<MapRecommendation>,
    pub disclaimer: &'static str,
}

pub fn compute_maps(
    meta: &MetaCatalog,
    player: PlayerProfile,
    query: ResolvedMapsQuery,
    live_events: Option<&[GroupedEventDto]>,
) -> Result<MapsResponse, ApiError> {
    let ResolvedMapsQuery {
        mode_filter,
        top,
        active_only,
        pool,
    } = query;
    let mut selected_maps = meta.maps.clone();

    if active_only {
        let events = live_events.unwrap_or(&[]);
        let live: HashSet<(String, String)> = events
            .iter()
            .map(|event| {
                (
                    event.mode.to_ascii_lowercase(),
                    event.map_name.to_ascii_lowercase(),
                )
            })
            .collect();
        selected_maps.retain(|map| {
            live.contains(&(
                map.mode.to_ascii_lowercase(),
                map.map_name.to_ascii_lowercase(),
            ))
        });
    }

    let filtered_meta = MetaCatalog {
        ranked_season: meta.ranked_season,
        brawlers: meta.brawlers.clone(),
        maps: selected_maps,
    };
    let maps = bs_core::recommend_by_map_mode_with_pool(
        &player,
        &filtered_meta,
        mode_filter.as_deref(),
        top,
        pool,
    )
    .map_err(ApiError::from_core)?;
    let mut mode_summaries =
        bs_core::summarize_modes(&player, &filtered_meta, pool, 5).map_err(ApiError::from_core)?;
    if let Some(mode) = &mode_filter {
        mode_summaries.retain(|summary| summary.mode.eq_ignore_ascii_case(mode));
    }

    Ok(MapsResponse {
        player,
        active_only,
        mode_filter,
        pool,
        ranked_season: meta.ranked_season,
        mode_summaries,
        maps,
        disclaimer: DISCLAIMER,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bs_core::{AccountBrawler, BrawlerMeta, MapModeMeta, MapPickScore, MetaTier};

    fn sample_meta() -> MetaCatalog {
        MetaCatalog {
            ranked_season: None,
            brawlers: vec![BrawlerMeta {
                name: "Shelly".to_string(),
                tier: MetaTier::A,
                score: 0.8,
                rated: true,
            }],
            maps: vec![MapModeMeta {
                in_ranked: false,
                map_name: "Hard Rock Mine".to_string(),
                mode: "gemGrab".to_string(),
                picks: vec![MapPickScore {
                    brawler_name: "Shelly".to_string(),
                    score: 0.9,
                }],
            }],
        }
    }

    fn sample_player() -> PlayerProfile {
        PlayerProfile {
            player_tag: "2PP0".to_string(),
            name: "Canary".to_string(),
            brawlers: vec![AccountBrawler {
                name: "Shelly".to_string(),
                id: 0,
                power_level: 1,
                owned_gadget: false,
                owned_star_power: false,
                owned_gears: 0,
                owned_hypercharge: false,
                buffies: Default::default(),
            }],
        }
    }

    #[test]
    fn csp_and_disclaimer_match_bs_api() {
        assert_eq!(
            CONTENT_SECURITY_POLICY,
            "default-src 'self'; style-src 'self'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'"
        );
        assert_eq!(
            DISCLAIMER,
            "This content is not affiliated with, endorsed, sponsored, or specifically approved by Supercell and Supercell is not responsible for it. See Supercell's Fan Content Policy."
        );
        assert_eq!(SECURITY_HEADERS[0].0, "Content-Security-Policy");
    }

    #[test]
    fn percent_decoding_handles_paths_and_queries() {
        assert_eq!(decode_path_segment("%232PP0").as_deref(), Some("#2PP0"));
        assert_eq!(decode_path_segment("2PP0").as_deref(), Some("2PP0"));
        assert_eq!(decode_path_segment("%2").as_deref(), None);
        assert_eq!(decode_path_segment("%ZZ").as_deref(), None);
        assert_eq!(percent_decode("a+b%20c", true).as_deref(), Some("a b c"));
        assert_eq!(percent_decode("a+b", false).as_deref(), Some("a+b"));
    }

    #[test]
    fn classifies_routes() {
        assert_eq!(classify_route("/favicon.ico"), Route::FaviconIco);
        assert_eq!(classify_route("/api/v1/health"), Route::Health);
        assert_eq!(
            classify_route("/api/v1/brawlers/metadata"),
            Route::BrawlerMetadata
        );
        assert_eq!(
            classify_route("/api/v1/brawlers/16000110/icon"),
            Route::BrawlerIcon("16000110".to_string())
        );
        assert_eq!(classify_route("/api/v1/events/active"), Route::EventsActive);
        assert_eq!(
            classify_route("/api/v1/players/%232PP0/plan"),
            Route::PlayerPlan("%232PP0".to_string())
        );
        assert_eq!(
            classify_route("/api/v1/players/2PP0/maps"),
            Route::PlayerMaps("2PP0".to_string())
        );
        assert_eq!(classify_route("/"), Route::NotFound);
        assert_eq!(classify_route("/api/v1/players//plan"), Route::NotFound);
    }

    #[test]
    fn parses_plan_query_defaults_and_overrides() {
        let resolved = parse_plan_query("")
            .expect("empty query")
            .resolve()
            .expect("resolve");
        assert_eq!(resolved.coin_weight, 1.0);
        assert_eq!(resolved.pp_weight, 2.0);
        assert!(resolved.include_buffies);
        assert!(resolved.include_unrated);
        assert_eq!(resolved.top, 0);
        assert_eq!(resolved.coins, None);
        assert_eq!(resolved.strategy, UpgradeStrategy::ResourceEfficiency);

        let resolved = parse_plan_query(
            "coins=100&pp=200&coin_weight=1.5&pp_weight=3&include_buffies=false&include_unrated=false&top=5&strategy=ranked_efficiency&unknown=x",
        )
        .expect("valid query")
        .resolve()
        .expect("resolve");
        assert_eq!(resolved.coins, Some(100));
        assert_eq!(resolved.pp, Some(200));
        assert_eq!(resolved.coin_weight, 1.5);
        assert_eq!(resolved.pp_weight, 3.0);
        assert!(!resolved.include_buffies);
        assert!(!resolved.include_unrated);
        assert_eq!(resolved.top, 5);
        assert_eq!(resolved.strategy, UpgradeStrategy::RankedEfficiency);

        let resolved = parse_plan_query("strategy=resource_efficiency")
            .expect("valid query")
            .resolve()
            .expect("resolve");
        assert_eq!(resolved.strategy, UpgradeStrategy::ResourceEfficiency);
    }

    #[test]
    fn rejects_invalid_plan_query_values() {
        let cases = [
            ("coins=-1", "invalid query parameters"),
            ("coins=abc", "invalid query parameters"),
            ("include_buffies=yes", "invalid query parameters"),
            ("coins=1&coins=2", "invalid query parameters"),
            ("coin_weight=abc", "invalid query parameters"),
            (
                "coin_weight=NaN",
                "coin_weight and pp_weight must be finite numbers",
            ),
            (
                "pp_weight=inf",
                "coin_weight and pp_weight must be finite numbers",
            ),
            (
                "coin_weight=-1",
                "coin_weight and pp_weight must be non-negative",
            ),
            ("top=251", "top must be between 0 and 250"),
            (
                "strategy=invalid",
                "strategy must be 'resource_efficiency' or 'ranked_efficiency'",
            ),
            (
                "strategy=Resource_Efficiency",
                "strategy must be 'resource_efficiency' or 'ranked_efficiency'",
            ),
            (
                "strategy=resource_efficiency&strategy=ranked_efficiency",
                "invalid query parameters",
            ),
        ];
        for (query, expected) in cases {
            let error = parse_plan_query(query)
                .and_then(PlanQuery::resolve)
                .expect_err("expected error");
            assert_eq!(error, ApiError::BadRequest(expected.to_string()), "{query}");
        }
    }

    #[test]
    fn parses_and_validates_maps_query() {
        let resolved = parse_maps_query("")
            .expect("empty query")
            .resolve()
            .expect("resolve");
        assert_eq!(resolved.top, 3);
        assert!(!resolved.active_only);
        assert_eq!(resolved.mode_filter, None);
        assert_eq!(resolved.pool, MapPool::All);

        let resolved = parse_maps_query("mode=%20gemGrab%20&top=10&active_only=true&pool=ranked")
            .expect("valid query")
            .resolve()
            .expect("resolve");
        assert_eq!(resolved.mode_filter.as_deref(), Some("gemGrab"));
        assert_eq!(resolved.top, 10);
        assert!(resolved.active_only);
        assert_eq!(resolved.pool, MapPool::Ranked);

        let resolved = parse_maps_query("pool=all")
            .expect("valid query")
            .resolve()
            .expect("resolve");
        assert_eq!(resolved.pool, MapPool::All);

        for (query, expected) in [
            ("top=0", "top must be between 1 and 10"),
            ("top=11", "top must be between 1 and 10"),
            ("top=x", "invalid query parameters"),
            ("active_only=1", "invalid query parameters"),
            ("pool=invalid", "pool must be 'all' or 'ranked'"),
            ("pool=Ranked", "pool must be 'all' or 'ranked'"),
            ("pool=all&pool=ranked", "invalid query parameters"),
        ] {
            let error = parse_maps_query(query)
                .and_then(MapsQuery::resolve)
                .expect_err("expected error");
            assert_eq!(error, ApiError::BadRequest(expected.to_string()), "{query}");
        }
        assert_eq!(
            parse_maps_query("mode=%20%20")
                .expect("query")
                .resolve()
                .expect("resolve")
                .mode_filter,
            None
        );
    }

    #[test]
    fn maps_data_errors_like_bs_api() {
        assert_eq!(
            ApiError::from_data(DataError::Http("request failed".to_string())),
            ApiError::UpstreamUnavailable
        );
        assert_eq!(
            ApiError::from_data(DataError::DisallowedHost {
                url: "https://evil.example".to_string(),
                reason: "blocked".to_string(),
            }),
            ApiError::UpstreamUnavailable
        );
        assert_eq!(
            ApiError::from_data(DataError::UnauthorizedIp {
                status: 403,
                hint: "hint".to_string(),
            }),
            ApiError::UpstreamAuth
        );
        assert_eq!(
            ApiError::from_data(DataError::InvalidCredentials {
                status: 403,
                hint: "hint".to_string(),
            }),
            ApiError::UpstreamAuth
        );
        assert_eq!(
            ApiError::from_data(DataError::PlayerNotFound {
                tag: "2PP0".to_string(),
            }),
            ApiError::PlayerNotFound
        );
        assert_eq!(
            ApiError::from_data(DataError::RateLimited {
                retry_after_secs: Some(42),
            }),
            ApiError::RateLimited {
                retry_after_secs: Some(42)
            }
        );
        assert_eq!(
            ApiError::from_data(DataError::UpstreamStatus {
                status: 403,
                url: "https://api.brawlapi.com/v1/brawlers".to_string(),
            }),
            ApiError::UpstreamAuth
        );
        assert_eq!(
            ApiError::from_data(DataError::UpstreamStatus {
                status: 500,
                url: "https://api.brawlapi.com/v1/brawlers".to_string(),
            }),
            ApiError::UpstreamUnavailable
        );
        assert_eq!(
            ApiError::from_data(DataError::IconNotFound),
            ApiError::NotFound
        );
        assert_eq!(
            ApiError::from_data(DataError::IconTooLarge),
            ApiError::UpstreamUnavailable
        );
        assert_eq!(
            ApiError::from_data(DataError::Json {
                context: "parse".to_string(),
                source: serde_json::from_str::<serde_json::Value>("{").expect_err("bad json"),
            }),
            ApiError::Internal
        );
        assert_eq!(
            ApiError::from_core(CoreError::InvalidTag("#bad".to_string())),
            ApiError::InvalidTag
        );
        assert_eq!(
            ApiError::from_core(CoreError::UnknownBrawler("X".to_string())),
            ApiError::Internal
        );
        assert_eq!(
            ApiError::from_icon_source(DataError::UpstreamStatus {
                status: 403,
                url: "https://api.brawlapi.com/v1/brawlers".to_string(),
            }),
            ApiError::UpstreamUnavailable
        );
        assert_eq!(
            ApiError::from_icon_source(DataError::Http("request failed".to_string())),
            ApiError::UpstreamUnavailable
        );
        assert_eq!(
            ApiError::from_icon_source(DataError::IconNotFound),
            ApiError::NotFound
        );
        assert_eq!(
            ApiError::from_icon_source(DataError::Json {
                context: "parse".to_string(),
                source: serde_json::from_str::<serde_json::Value>("{").expect_err("bad json"),
            }),
            ApiError::Internal
        );
    }

    #[test]
    fn error_parts_match_bs_api_codes() {
        let cases = [
            (ApiError::InvalidTag, 400, "invalid_tag"),
            (ApiError::BadRequest("bad".to_string()), 400, "bad_request"),
            (ApiError::PlayerNotFound, 404, "player_not_found"),
            (ApiError::NotFound, 404, "not_found"),
            (ApiError::MethodNotAllowed, 405, "method_not_allowed"),
            (
                ApiError::RateLimited {
                    retry_after_secs: Some(7),
                },
                429,
                "rate_limited",
            ),
            (ApiError::UpstreamAuth, 502, "upstream_auth_failed"),
            (ApiError::UpstreamUnavailable, 502, "upstream_unavailable"),
            (ApiError::Internal, 500, "internal_error"),
        ];
        for (error, status, code) in cases {
            let parts = error.parts();
            assert_eq!(parts.status, status);
            assert_eq!(parts.code, code);
        }
        assert_eq!(
            ApiError::RateLimited {
                retry_after_secs: Some(7)
            }
            .parts()
            .retry_after_secs,
            Some(7)
        );
    }

    #[test]
    fn computes_health_metadata_and_icon_maps() {
        let meta = sample_meta();
        let health = HealthResponse::from_meta(&meta);
        assert_eq!(health.status, "ok");
        assert_eq!(health.service, "brawl-planner-rs");
        assert_eq!(health.meta_brawler_count, 1);
        assert_eq!(health.meta_map_count, 1);
        assert_eq!(health.ranked_season, None);
        assert_eq!(health.ranked_map_count, 0);
        assert_eq!(health.player_cache_ttl_secs, 180);
        assert_eq!(health.events_cache_ttl_secs, 300);

        let brawlers = vec![
            BrawlApiBrawlerDto {
                id: 0,
                name: "Zero".to_string(),
                image_url: Some("https://cdn.brawlify.com/0.png".to_string()),
                ..Default::default()
            },
            BrawlApiBrawlerDto {
                id: 16000110,
                name: "Vince".to_string(),
                image_url: Some("https://cdn.brawlify.com/borders.png".to_string()),
                image_url2: Some("https://cdn.brawlify.com/borderless.png".to_string()),
                ..Default::default()
            },
        ];
        let metadata = BrawlerMetadataResponse::from_brawlers(&brawlers);
        assert_eq!(metadata.count, 2);
        assert_eq!(metadata.source, "brawlapi");
        let urls = build_icon_url_map(&brawlers);
        assert_eq!(urls.len(), 1);
        assert_eq!(
            urls.get(&16000110).map(String::as_str),
            Some("https://cdn.brawlify.com/borderless.png")
        );
    }

    #[test]
    fn groups_events_and_marks_meta_presence() {
        let items: Vec<EventRotationItemDto> = serde_json::from_str(
            r#"[{
                "event": {"id": 1, "mode": "gemGrab", "map": "Hard Rock Mine"},
                "startTime": "2026-12-27T00:00:00Z",
                "endTime": "2026-12-28T00:00:00Z"
            }, {
                "event": {"id": 2, "mode": "GEMGRAB", "map": "hard rock mine"},
                "startTime": "2026-12-28T00:00:00Z",
                "endTime": "2026-12-29T00:00:00Z"
            }, {
                "event": {"id": 3, "mode": "showdown", "map": "Skull Creek"},
                "startTime": "2026-12-28T00:00:00Z",
                "endTime": "2026-12-29T00:00:00Z"
            }]"#,
        )
        .expect("rotation fixtures");
        let grouped = group_event_rotation(&items);
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped[0].windows.len(), 2);

        let views = build_active_event_views(&sample_meta(), grouped);
        assert_eq!(views.len(), 2);
        assert!(views[0].in_meta);
        assert!(!views[1].in_meta);
    }

    #[test]
    fn computes_plan_and_maps_responses() {
        let meta = sample_meta();
        let query = parse_plan_query("top=1")
            .expect("query")
            .resolve()
            .expect("resolve");
        let plan = compute_plan(&meta, sample_player(), query).expect("plan");
        assert_eq!(plan.meta_brawler_count, 1);
        assert_eq!(plan.budget.pp_weight, 2.0);
        assert!(plan.recommendations.len() <= 1);
        assert_eq!(plan.total_steps, plan.rated_count + plan.unrated_count);

        let query = parse_maps_query("mode=gemGrab")
            .expect("query")
            .resolve()
            .expect("resolve");
        let maps = compute_maps(&meta, sample_player(), query, None).expect("maps");
        assert_eq!(maps.maps.len(), 1);
        assert_eq!(maps.mode_filter.as_deref(), Some("gemGrab"));

        let query = parse_maps_query("active_only=true")
            .expect("query")
            .resolve()
            .expect("resolve");
        let live = vec![GroupedEventDto {
            mode: "gemGrab".to_string(),
            map_name: "Hard Rock Mine".to_string(),
            windows: Vec::new(),
        }];
        let maps = compute_maps(&meta, sample_player(), query, Some(&live)).expect("maps");
        assert!(maps.active_only);
        assert_eq!(maps.maps.len(), 1);

        let query = parse_maps_query("active_only=true")
            .expect("query")
            .resolve()
            .expect("resolve");
        let maps = compute_maps(&meta, sample_player(), query, Some(&[])).expect("maps");
        assert!(maps.maps.is_empty());
    }

    fn ranked_meta() -> MetaCatalog {
        use bs_core::MapModeMeta;

        MetaCatalog {
            ranked_season: Some(52),
            brawlers: vec![
                BrawlerMeta {
                    name: "Spike".to_string(),
                    tier: MetaTier::S,
                    score: 0.95,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Shelly".to_string(),
                    tier: MetaTier::A,
                    score: 0.80,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Unowned".to_string(),
                    tier: MetaTier::B,
                    score: 0.60,
                    rated: true,
                },
            ],
            maps: vec![
                MapModeMeta {
                    in_ranked: true,
                    map_name: "Hard Rock Mine".to_string(),
                    mode: "gemGrab".to_string(),
                    picks: vec![
                        MapPickScore {
                            brawler_name: "Spike".to_string(),
                            score: 0.80,
                        },
                        MapPickScore {
                            brawler_name: "Shelly".to_string(),
                            score: 0.96,
                        },
                        MapPickScore {
                            brawler_name: "Unowned".to_string(),
                            score: 0.99,
                        },
                    ],
                },
                MapModeMeta {
                    in_ranked: false,
                    map_name: "Goldarm Gulch".to_string(),
                    mode: "bounty".to_string(),
                    picks: vec![MapPickScore {
                        brawler_name: "Spike".to_string(),
                        score: 0.90,
                    }],
                },
            ],
        }
    }

    fn ranked_player() -> PlayerProfile {
        use bs_core::BuffieState;

        PlayerProfile {
            player_tag: "2PP0".to_string(),
            name: "RankedTester".to_string(),
            brawlers: vec![
                AccountBrawler {
                    name: "Spike".to_string(),
                    id: 11,
                    power_level: 11,
                    owned_gadget: true,
                    owned_star_power: true,
                    owned_gears: 2,
                    owned_hypercharge: true,
                    buffies: BuffieState::new(3),
                },
                AccountBrawler {
                    name: "Shelly".to_string(),
                    id: 10,
                    power_level: 6,
                    owned_gadget: false,
                    owned_star_power: false,
                    owned_gears: 0,
                    owned_hypercharge: false,
                    buffies: BuffieState::default(),
                },
            ],
        }
    }

    #[test]
    fn health_exposes_ranked_season_and_ranked_map_count() {
        let meta = ranked_meta();
        let health = HealthResponse::from_meta(&meta);
        assert_eq!(health.ranked_season, Some(52));
        assert_eq!(health.ranked_map_count, 1);
        let json = serde_json::to_value(&health).expect("serialize health");
        assert_eq!(json["ranked_season"], 52);
        assert_eq!(json["ranked_map_count"], 1);
        assert_eq!(json["meta_map_count"], 2);
    }

    #[test]
    fn maps_pool_all_and_ranked_include_summaries_and_warnings() {
        let meta = ranked_meta();
        let player = ranked_player();

        let all_query = parse_maps_query("")
            .expect("query")
            .resolve()
            .expect("resolve");
        assert_eq!(all_query.pool, MapPool::All);
        let all_maps = compute_maps(&meta, player.clone(), all_query, None).expect("all maps");
        assert_eq!(all_maps.pool, MapPool::All);
        assert_eq!(all_maps.ranked_season, Some(52));
        assert_eq!(all_maps.maps.len(), 2);
        assert!(
            all_maps
                .maps
                .iter()
                .any(|map| map.map_name == "Goldarm Gulch")
        );
        assert_eq!(all_maps.mode_summaries.len(), 2);

        let ranked_query = parse_maps_query("pool=ranked")
            .expect("query")
            .resolve()
            .expect("resolve");
        let ranked = compute_maps(&meta, player, ranked_query, None).expect("ranked maps");
        assert_eq!(ranked.pool, MapPool::Ranked);
        assert_eq!(ranked.ranked_season, Some(52));
        assert_eq!(ranked.maps.len(), 1);
        assert_eq!(ranked.mode_summaries.len(), 1);
        assert_eq!(ranked.mode_summaries[0].mode, "gemGrab");
        assert_eq!(ranked.mode_summaries[0].map_count, 1);

        let map = &ranked.maps[0];
        assert_eq!(map.map_name, "Hard Rock Mine");
        assert!(map.in_ranked);
        assert_eq!(map.picks.len(), 1);
        assert_eq!(map.picks[0].brawler_name, "Spike");
        assert_eq!(map.picks[0].my_tier, MetaTier::S);
        assert_eq!(map.underleveled_warnings.len(), 1);
        assert_eq!(map.underleveled_warnings[0].brawler_name, "Shelly");
        assert!(map.underleveled_warnings[0].ranked_ineligible);
        assert_eq!(map.unowned_top_picks.len(), 1);
        assert_eq!(map.unowned_top_picks[0].brawler_name, "Unowned");

        let json = serde_json::to_value(&ranked).expect("serialize ranked maps");
        assert_eq!(json["pool"], "ranked");
        assert_eq!(json["ranked_season"], 52);
        assert_eq!(json["mode_summaries"][0]["mode"], "gemGrab");
        assert_eq!(
            json["mode_summaries"][0]["top_picks"][0]["brawler_name"],
            "Unowned"
        );
        assert_eq!(json["maps"][0]["in_ranked"], true);
        assert_eq!(json["maps"][0]["picks"][0]["my_tier"], "S");
        assert_eq!(
            json["maps"][0]["underleveled_warnings"][0]["brawler_name"],
            "Shelly"
        );
        assert_eq!(
            json["maps"][0]["underleveled_warnings"][0]["ranked_ineligible"],
            true
        );
        assert_eq!(
            json["maps"][0]["unowned_top_picks"][0]["brawler_name"],
            "Unowned"
        );
    }

    #[test]
    fn invalid_pool_maps_query_returns_sanitized_400_error() {
        let error = parse_maps_query("pool=invalid")
            .and_then(MapsQuery::resolve)
            .expect_err("invalid pool must be rejected");
        let parts = error.parts();
        assert_eq!(parts.status, 400);
        assert_eq!(parts.code, "bad_request");
        assert_eq!(parts.message, "pool must be 'all' or 'ranked'");
        let body = ErrorBody {
            error: parts.message,
            code: parts.code,
        };
        let json = serde_json::to_value(&body).expect("serialize error body");
        assert_eq!(json["error"], "pool must be 'all' or 'ranked'");
        assert_eq!(json["code"], "bad_request");
        assert!(!json.to_string().contains("invalid"));
    }

    #[test]
    fn mode_summaries_respect_mode_filter_and_case() {
        let meta = ranked_meta();
        let query = parse_maps_query("pool=all&mode=BOUNTY")
            .expect("query")
            .resolve()
            .expect("resolve");
        let response = compute_maps(&meta, ranked_player(), query, None).expect("maps");
        assert_eq!(response.maps.len(), 1);
        assert_eq!(response.maps[0].map_name, "Goldarm Gulch");
        assert_eq!(response.mode_summaries.len(), 1);
        assert_eq!(response.mode_summaries[0].mode, "bounty");
    }

    #[test]
    fn plan_strategy_default_and_ranked_match_bs_api_payload_shape() {
        let meta = sample_meta();
        let player = sample_player();

        let default_query = parse_plan_query("")
            .expect("query")
            .resolve()
            .expect("resolve");
        assert_eq!(default_query.strategy, UpgradeStrategy::ResourceEfficiency);
        let default_plan =
            compute_plan(&meta, player.clone(), default_query).expect("default plan");
        assert_eq!(default_plan.strategy, UpgradeStrategy::ResourceEfficiency);
        assert_eq!(default_plan.ranked_summary.p11_count, 0);
        assert_eq!(default_plan.ranked_summary.diamond_target, 12);
        assert_eq!(default_plan.ranked_summary.modes_covered, 0);
        assert_eq!(default_plan.ranked_summary.total_ranked_modes, 1);
        let default_json = serde_json::to_value(&default_plan).expect("serialize default plan");
        assert_eq!(default_json["strategy"], "resource_efficiency");
        assert_eq!(default_json["ranked_summary"]["p11_count"], 0);
        assert_eq!(default_json["ranked_summary"]["diamond_target"], 12);
        assert_eq!(default_json["ranked_summary"]["modes_covered"], 0);
        assert_eq!(default_json["ranked_summary"]["total_ranked_modes"], 1);
        assert_eq!(
            default_json["ranked_summary"]["mode_coverage"][0]["mode"],
            "gemGrab"
        );
        assert_eq!(
            default_json["ranked_summary"]["mode_coverage"][0]["ready_p11_count"],
            0
        );
        assert_eq!(
            default_json["ranked_summary"]["mode_coverage"][0]["total_ranked_maps"],
            1
        );
        assert_eq!(default_json["recommendations"][0]["step"], "PowerTo7Gadget");
        assert_eq!(default_json["recommendations"][0]["ranked_maps_strong"], 0);

        let ranked_query = parse_plan_query("strategy=ranked_efficiency")
            .expect("query")
            .resolve()
            .expect("resolve");
        assert_eq!(ranked_query.strategy, UpgradeStrategy::RankedEfficiency);
        let ranked_plan = compute_plan(&meta, player, ranked_query).expect("ranked plan");
        assert_eq!(ranked_plan.strategy, UpgradeStrategy::RankedEfficiency);
        assert_eq!(ranked_plan.ranked_summary.p11_count, 0);
        assert_eq!(ranked_plan.ranked_summary.total_ranked_modes, 1);
        let ranked_json = serde_json::to_value(&ranked_plan).expect("serialize ranked plan");
        assert_eq!(ranked_json["strategy"], "ranked_efficiency");
        assert_eq!(ranked_json["ranked_summary"]["diamond_target"], 12);
        assert_eq!(ranked_json["recommendations"][0]["step"], "RankedReady");
        assert_eq!(ranked_json["recommendations"][0]["target_power"], 11);
        assert_eq!(ranked_json["recommendations"][0]["ranked_maps_strong"], 1);
        let reasons = ranked_json["recommendations"][0]["reasons"]
            .as_array()
            .expect("reasons");
        assert!(!reasons.is_empty());
        assert!(reasons.iter().any(|reason| reason == "A-Tier meta"));
        assert!(
            reasons
                .iter()
                .any(|reason| reason == "Strong on 1/1 Ranked maps")
        );
        assert!(reasons.iter().any(|reason| reason == "Fills Gem Grab gap"));
        assert!(
            reasons
                .iter()
                .any(|reason| reason == "Includes Hypercharge")
        );
    }

    #[test]
    fn invalid_strategy_plan_query_returns_sanitized_400_error() {
        for query in [
            "strategy=invalid",
            "strategy=Ranked_Efficiency",
            "strategy=",
        ] {
            let error = parse_plan_query(query)
                .and_then(PlanQuery::resolve)
                .expect_err("invalid strategy must be rejected");
            let parts = error.parts();
            assert_eq!(parts.status, 400, "query: {query}");
            assert_eq!(parts.code, "bad_request", "query: {query}");
            assert_eq!(
                parts.message,
                "strategy must be 'resource_efficiency' or 'ranked_efficiency'"
            );
            let body = ErrorBody {
                error: parts.message,
                code: parts.code,
            };
            let json = serde_json::to_value(&body).expect("serialize error body");
            assert_eq!(
                json["error"],
                "strategy must be 'resource_efficiency' or 'ranked_efficiency'"
            );
            assert_eq!(json["code"], "bad_request");
            assert!(!json.to_string().contains("invalid"));
        }
    }
}
