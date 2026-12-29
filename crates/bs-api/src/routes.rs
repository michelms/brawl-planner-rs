use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use axum::Json;
use axum::body::Body;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use bs_core::{
    MapPool, MapRecommendation, MetaCatalog, ModeRankedSummary, PlayerProfile,
    RankedReadinessSummary, UpgradeConfig, UpgradeRecommendation, UpgradeStrategy,
    normalize_player_tag, rank_upgrades, ranked_readiness_summary, recommend_by_map_mode_with_pool,
    summarize_modes,
};
use bs_data::{BrawlerMetadataDto, EventWindowDto};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::DISCLAIMER;
use crate::cache::{CachedIcon, GroupedEvent, now_epoch_secs};
use crate::error::ApiError;

const HTML_MIME: &str = "text/html; charset=utf-8";
const CSS_MIME: &str = "text/css; charset=utf-8";
const JS_MIME: &str = "application/javascript; charset=utf-8";
const SVG_MIME: &str = "image/svg+xml; charset=utf-8";
const JPEG_MIME: &str = "image/jpeg";
const FAVICON_CACHE_CONTROL: &str = "public, max-age=86400";
const HERO_CACHE_CONTROL: &str = "public, max-age=86400";
const ICON_CACHE_CONTROL: &str = "public, max-age=86400";

pub async fn index() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, HTML_MIME)],
        include_str!("web/index.html"),
    )
}

pub async fn styles() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, CSS_MIME)],
        include_str!("web/styles.css"),
    )
}

pub async fn app_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, JS_MIME)],
        include_str!("web/app.js"),
    )
}

pub async fn favicon_svg() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, SVG_MIME),
            (header::CACHE_CONTROL, FAVICON_CACHE_CONTROL),
        ],
        include_str!("web/favicon.svg"),
    )
}

pub async fn hero_banner() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, JPEG_MIME),
            (header::CACHE_CONTROL, HERO_CACHE_CONTROL),
        ],
        include_bytes!("web/hero-banner.jpg").as_slice(),
    )
}

pub async fn favicon_ico() -> StatusCode {
    StatusCode::NO_CONTENT
}

#[derive(Debug, Serialize)]
pub struct BrawlerMetadataResponse {
    pub brawlers: BTreeMap<u64, BrawlerMetadataDto>,
    pub count: usize,
    pub source: &'static str,
}

pub async fn brawler_metadata(State(state): State<Arc<AppState>>) -> Result<Response, ApiError> {
    let now = now_epoch_secs();
    let metadata = match state.icon_cache.get_metadata(now) {
        Some(map) => map,
        None => {
            let map = state.icon_source.get_brawler_metadata().await?;
            state
                .icon_cache
                .insert_metadata(map.clone(), now_epoch_secs());
            map
        }
    };
    let count = metadata.len();
    let mut response = Json(BrawlerMetadataResponse {
        brawlers: metadata,
        count,
        source: "brawlapi",
    })
    .into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(ICON_CACHE_CONTROL),
    );
    Ok(response)
}

pub async fn brawler_icon(
    State(state): State<Arc<AppState>>,
    Path(raw_id): Path<String>,
) -> Result<Response, ApiError> {
    let Ok(id) = raw_id.parse::<u64>() else {
        return Err(ApiError::BadRequest("invalid brawler id".to_string()));
    };
    if id == 0 {
        return Err(ApiError::NotFound);
    }

    let now = now_epoch_secs();
    if let Some(cached) = state.icon_cache.get(id, now) {
        return icon_response(cached);
    }

    let url_map = match state.icon_cache.get_url_map(now) {
        Some(map) => map,
        None => {
            let map = state.icon_source.get_icon_url_map().await?;
            state
                .icon_cache
                .insert_url_map(map.clone(), now_epoch_secs());
            map
        }
    };

    let Some(url) = url_map.get(&id) else {
        state.icon_cache.insert_missing(id, now_epoch_secs());
        return Err(ApiError::NotFound);
    };

    let Some((bytes, content_type)) = state.icon_source.get_icon_bytes(url).await? else {
        state.icon_cache.insert_missing(id, now_epoch_secs());
        return Err(ApiError::NotFound);
    };

    let bytes: Arc<[u8]> = Arc::from(bytes);
    state
        .icon_cache
        .insert_found(id, Arc::clone(&bytes), content_type, now_epoch_secs());
    Ok(icon_found_response(&bytes, content_type))
}

fn icon_response(cached: CachedIcon) -> Result<Response, ApiError> {
    match cached {
        CachedIcon::Found {
            bytes,
            content_type,
        } => Ok(icon_found_response(&bytes, content_type)),
        CachedIcon::Missing => Err(ApiError::NotFound),
    }
}

fn icon_found_response(bytes: &[u8], content_type: &'static str) -> Response {
    let mut response = Response::new(Body::from(bytes.to_vec()));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(ICON_CACHE_CONTROL),
    );
    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    response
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

pub async fn health(State(state): State<Arc<AppState>>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "brawl-planner-rs",
        meta_brawler_count: state.meta.brawlers.len(),
        meta_map_count: state.meta.maps.len(),
        ranked_season: state.meta.ranked_season,
        ranked_map_count: state.meta.maps.iter().filter(|map| map.in_ranked).count(),
        player_cache_ttl_secs: state.cache.player_ttl_secs(),
        events_cache_ttl_secs: state.cache.events_ttl_secs(),
        disclaimer: DISCLAIMER,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiveEventView {
    pub mode: String,
    pub map_name: String,
    pub windows: Vec<EventWindowDto>,
    pub in_meta: bool,
}

#[derive(Debug, Serialize)]
pub struct ActiveEventsResponse {
    pub events: Vec<ActiveEventView>,
    pub cached_at_epoch_secs: u64,
    pub disclaimer: &'static str,
}

pub async fn active_events(
    State(state): State<Arc<AppState>>,
) -> Result<Json<ActiveEventsResponse>, ApiError> {
    let (events, cached_at_epoch_secs) = load_events(&state).await?;
    let events = events
        .into_iter()
        .map(|event| {
            let in_meta = meta_has_picks(&state.meta, &event.mode, &event.map_name);
            ActiveEventView {
                mode: event.mode,
                map_name: event.map_name,
                windows: event.windows,
                in_meta,
            }
        })
        .collect();

    Ok(Json(ActiveEventsResponse {
        events,
        cached_at_epoch_secs,
        disclaimer: DISCLAIMER,
    }))
}

#[derive(Debug, Deserialize)]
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

fn parse_strategy(raw: Option<&str>) -> Result<UpgradeStrategy, ApiError> {
    match raw {
        None | Some("resource_efficiency") => Ok(UpgradeStrategy::ResourceEfficiency),
        Some("ranked_efficiency") => Ok(UpgradeStrategy::RankedEfficiency),
        Some(_) => Err(ApiError::BadRequest(
            "strategy must be 'resource_efficiency' or 'ranked_efficiency'".to_string(),
        )),
    }
}

pub async fn player_plan(
    State(state): State<Arc<AppState>>,
    Path(tag): Path<String>,
    query: Result<Query<PlanQuery>, QueryRejection>,
) -> Result<Json<PlanResponse>, ApiError> {
    let normalized_tag = normalize_player_tag(&tag).map_err(|_| ApiError::InvalidTag)?;
    let Query(query) =
        query.map_err(|_| ApiError::BadRequest("invalid query parameters".to_string()))?;

    let coin_weight = query.coin_weight.unwrap_or(1.0);
    let pp_weight = query.pp_weight.unwrap_or(2.0);
    validate_weights(coin_weight, pp_weight)?;

    let top = query.top.unwrap_or(0);
    if top > 250 {
        return Err(ApiError::BadRequest(
            "top must be between 0 and 250".to_string(),
        ));
    }
    let strategy = parse_strategy(query.strategy.as_deref())?;
    let include_buffies = query.include_buffies.unwrap_or(true);
    let include_unrated = query.include_unrated.unwrap_or(true);

    let player = load_player(&state, &normalized_tag).await?;
    let config = UpgradeConfig {
        coin_weight,
        pp_weight,
        owned_coins: query.coins,
        owned_pp: query.pp,
        include_buffies,
        include_unrated,
        unrated_score: 0.5,
        strategy,
    };
    let ranked_summary = ranked_readiness_summary(&player, &state.meta);
    let mut recommendations = rank_upgrades(&player, &state.meta, &config)?;
    let total_steps = recommendations.len();
    let rated_count = recommendations
        .iter()
        .filter(|recommendation| recommendation.is_rated)
        .count();
    let unrated_count = total_steps.saturating_sub(rated_count);
    if top != 0 {
        recommendations.truncate(top);
    }

    Ok(Json(PlanResponse {
        player,
        meta_brawler_count: state.meta.brawlers.len(),
        budget: BudgetView {
            coins: query.coins,
            pp: query.pp,
            coin_weight,
            pp_weight,
            include_buffies,
            include_unrated,
        },
        rated_count,
        unrated_count,
        total_steps,
        strategy,
        ranked_summary,
        recommendations,
        disclaimer: DISCLAIMER,
    }))
}

#[derive(Debug, Deserialize)]
pub struct MapsQuery {
    pub mode: Option<String>,
    pub top: Option<usize>,
    pub active_only: Option<bool>,
    pub pool: Option<String>,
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

fn parse_pool(raw: Option<&str>) -> Result<MapPool, ApiError> {
    match raw {
        None | Some("all") => Ok(MapPool::All),
        Some("ranked") => Ok(MapPool::Ranked),
        Some(_) => Err(ApiError::BadRequest(
            "pool must be 'all' or 'ranked'".to_string(),
        )),
    }
}

pub async fn player_maps(
    State(state): State<Arc<AppState>>,
    Path(tag): Path<String>,
    query: Result<Query<MapsQuery>, QueryRejection>,
) -> Result<Json<MapsResponse>, ApiError> {
    let normalized_tag = normalize_player_tag(&tag).map_err(|_| ApiError::InvalidTag)?;
    let Query(query) =
        query.map_err(|_| ApiError::BadRequest("invalid query parameters".to_string()))?;

    let top = query.top.unwrap_or(3);
    if !(1..=10).contains(&top) {
        return Err(ApiError::BadRequest(
            "top must be between 1 and 10".to_string(),
        ));
    }
    let pool = parse_pool(query.pool.as_deref())?;

    let active_only = query.active_only.unwrap_or(false);
    let mode_filter = query
        .mode
        .as_deref()
        .map(str::trim)
        .filter(|mode| !mode.is_empty())
        .map(str::to_string);

    let player = load_player(&state, &normalized_tag).await?;
    let mut selected_maps = state.meta.maps.clone();

    if active_only {
        let (events, _) = load_events(&state).await?;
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
        ranked_season: state.meta.ranked_season,
        brawlers: state.meta.brawlers.clone(),
        maps: selected_maps,
    };
    let maps = recommend_by_map_mode_with_pool(
        &player,
        &filtered_meta,
        mode_filter.as_deref(),
        top,
        pool,
    )?;
    let mut mode_summaries = summarize_modes(&player, &filtered_meta, pool, 5)?;
    if let Some(mode) = &mode_filter {
        mode_summaries.retain(|summary| summary.mode.eq_ignore_ascii_case(mode));
    }

    Ok(Json(MapsResponse {
        player,
        active_only,
        mode_filter,
        pool,
        ranked_season: state.meta.ranked_season,
        mode_summaries,
        maps,
        disclaimer: DISCLAIMER,
    }))
}

fn validate_weights(coin_weight: f64, pp_weight: f64) -> Result<(), ApiError> {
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

async fn load_player(state: &AppState, normalized_tag: &str) -> Result<PlayerProfile, ApiError> {
    let now = now_epoch_secs();
    if let Some(profile) = state.cache.get_player(normalized_tag, now) {
        return Ok(profile);
    }

    let profile = state.data_source.get_player(normalized_tag).await?;
    state
        .cache
        .insert_player(normalized_tag, profile.clone(), now_epoch_secs());
    Ok(profile)
}

async fn load_events(state: &AppState) -> Result<(Vec<GroupedEvent>, u64), ApiError> {
    let now = now_epoch_secs();
    if let Some(cached) = state.cache.get_events(now) {
        return Ok((cached.events, cached.cached_at_epoch_secs));
    }

    let fetched = state.data_source.get_active_events().await?;
    let events = normalize_grouped_events(&fetched);
    let cached_at_epoch_secs = now_epoch_secs();
    state
        .cache
        .insert_events(events.clone(), cached_at_epoch_secs);
    Ok((events, cached_at_epoch_secs))
}

fn normalize_grouped_events(events: &[GroupedEvent]) -> Vec<GroupedEvent> {
    let mut normalized: Vec<GroupedEvent> = Vec::new();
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

fn meta_has_picks(meta: &MetaCatalog, mode: &str, map_name: &str) -> bool {
    meta.maps.iter().any(|map| {
        map.mode.eq_ignore_ascii_case(mode.trim())
            && map.map_name.eq_ignore_ascii_case(map_name.trim())
            && !map.picks.is_empty()
    })
}
