//! Cloudflare Workers Free entry point preserving the `bs-api` route surface.
//!
//! Reuses `bs-core` and the portable (`default-features = false`) `bs-data`
//! surface. Outbound HTTP uses `worker::Fetch` with manual redirects and the
//! same HTTPS host allowlists enforced by the native clients.

mod http;
mod logic;

use std::sync::{Mutex, OnceLock};

use bs_core::MetaCatalog;
use bs_data::{BrawlApiBrawlerDto, DataError};
use worker::{Context, Env, Method, Request, Response, Url};

use crate::http::{
    error_response, fetch_with_redirects, icon_found_response, icon_missing_response,
    json_response, no_content_response,
};
use crate::logic::{
    ActiveEventsResponse, ApiError, BRAWLAPI_BASE_URL, BrawlerMetadataResponse,
    DEFAULT_API_BASE_URL, DISCLAIMER, EVENTS_CACHE_CONTROL, HEALTH_CACHE_CONTROL, HealthResponse,
    ICON_URL_MAP_TTL_SECS, METADATA_CACHE_CONTROL, PLAYER_CACHE_CONTROL, Route,
    build_active_event_views, build_icon_url_map, classify_route, compute_maps, compute_plan,
    decode_path_segment, group_event_rotation, normalize_tag, parse_maps_query, parse_plan_query,
};

const EMBEDDED_META_TOML: &str = include_str!("../../../content/meta.toml");

static META_CATALOG: OnceLock<Result<MetaCatalog, String>> = OnceLock::new();

struct CachedBrawlers {
    list: Vec<BrawlApiBrawlerDto>,
    expires_at_epoch_secs: u64,
}

static BRAWLERS_CACHE: Mutex<Option<CachedBrawlers>> = Mutex::new(None);

fn meta_catalog() -> Result<&'static MetaCatalog, ApiError> {
    META_CATALOG
        .get_or_init(|| {
            bs_data::parse_meta_catalog(EMBEDDED_META_TOML).map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(|_| ApiError::Internal)
}

fn now_epoch_secs() -> u64 {
    worker::Date::now().as_millis() / 1000
}

fn lock_brawlers_cache() -> std::sync::MutexGuard<'static, Option<CachedBrawlers>> {
    match BRAWLERS_CACHE.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

async fn fetch_brawlapi_brawlers() -> Result<Vec<BrawlApiBrawlerDto>, ApiError> {
    let now = now_epoch_secs();
    {
        let mut cache = lock_brawlers_cache();
        if let Some(entry) = cache.as_ref() {
            if now < entry.expires_at_epoch_secs {
                return Ok(entry.list.clone());
            }
            *cache = None;
        }
    }

    let url_string = bs_data::brawlapi_client::build_endpoint_url(BRAWLAPI_BASE_URL, "brawlers")
        .map_err(ApiError::from_icon_source)?;
    let url = Url::parse(&url_string).map_err(|_| ApiError::Internal)?;
    let upstream = fetch_with_redirects(url, &[], bs_data::brawlapi_client::validate_redirect_url)
        .await
        .map_err(ApiError::from_icon_source)?;

    let status = upstream.status();
    if status != 200 {
        return Err(ApiError::from_icon_source(DataError::UpstreamStatus {
            status,
            url: url_string,
        }));
    }

    let bytes = upstream
        .into_bytes()
        .await
        .map_err(ApiError::from_icon_source)?;
    let list = bs_data::parse_brawlapi_brawlers_json(&bytes).map_err(ApiError::from_icon_source)?;

    if let Ok(mut cache) = BRAWLERS_CACHE.lock() {
        *cache = Some(CachedBrawlers {
            list: list.clone(),
            expires_at_epoch_secs: now_epoch_secs().saturating_add(ICON_URL_MAP_TTL_SECS),
        });
    }
    Ok(list)
}

fn api_base_url(env: &Env) -> Result<String, ApiError> {
    let configured = match env.var("BS_API_BASE_URL") {
        Ok(value) => value.to_string(),
        Err(_) => String::new(),
    };
    let base = if configured.trim().is_empty() {
        DEFAULT_API_BASE_URL.to_string()
    } else {
        configured
    };
    bs_data::validate_base_url(&base).map_err(|_| ApiError::Internal)?;
    Ok(base)
}

fn api_key(env: &Env) -> Result<String, ApiError> {
    let secret = env.secret("BS_API_KEY").map_err(|_| ApiError::Internal)?;
    let key = secret.to_string();
    if key.trim().is_empty() {
        return Err(ApiError::Internal);
    }
    Ok(key)
}

async fn fetch_game_api(
    env: &Env,
    url_string: &str,
    player_tag: Option<&str>,
) -> Result<Vec<u8>, ApiError> {
    let key = api_key(env)?;
    let url = Url::parse(url_string).map_err(|_| ApiError::Internal)?;
    bs_data::validate_redirect_url(&url).map_err(ApiError::from_data)?;

    let authorization = format!("Bearer {key}");
    let headers = [
        ("Authorization", authorization.as_str()),
        ("Accept", "application/json"),
    ];
    let upstream = fetch_with_redirects(url, &headers, bs_data::validate_redirect_url)
        .await
        .map_err(ApiError::from_data)?;

    let status = upstream.status();
    let retry_after = upstream
        .header("Retry-After")
        .and_then(|value| bs_data::parse_retry_after_secs(&value));

    if status == 200 {
        return upstream.into_bytes().await.map_err(ApiError::from_data);
    }

    let body = upstream.into_bytes().await.unwrap_or_default();
    Err(ApiError::from_data(bs_data::map_status_error_with_body(
        status,
        url_string,
        player_tag,
        retry_after,
        &body,
    )))
}

async fn load_player(env: &Env, normalized_tag: &str) -> Result<bs_core::PlayerProfile, ApiError> {
    let base = api_base_url(env)?;
    let url = bs_data::build_player_url(&base, normalized_tag).map_err(ApiError::from_data)?;
    let bytes = fetch_game_api(env, &url, Some(normalized_tag)).await?;
    bs_data::parse_player_json(&bytes).map_err(ApiError::from_data)
}

async fn load_events(env: &Env) -> Result<Vec<bs_data::GroupedEventDto>, ApiError> {
    let base = api_base_url(env)?;
    let url = bs_data::build_endpoint_url(&base, "events/rotation").map_err(ApiError::from_data)?;
    let bytes = fetch_game_api(env, &url, None).await?;
    let items = bs_data::parse_events_rotation_json(&bytes).map_err(ApiError::from_data)?;
    Ok(group_event_rotation(&items))
}

async fn health() -> Result<Response, ApiError> {
    let meta = meta_catalog()?;
    Ok(json_response(
        &HealthResponse::from_meta(meta),
        200,
        Some(HEALTH_CACHE_CONTROL),
    ))
}

async fn brawler_metadata() -> Result<Response, ApiError> {
    let list = fetch_brawlapi_brawlers().await?;
    Ok(json_response(
        &BrawlerMetadataResponse::from_brawlers(&list),
        200,
        Some(METADATA_CACHE_CONTROL),
    ))
}

async fn fetch_icon(url: &str) -> Result<(Vec<u8>, &'static str), ApiError> {
    let validated = bs_data::validate_icon_url(url).map_err(ApiError::from_icon_source)?;
    let upstream = fetch_with_redirects(validated, &[], bs_data::validate_icon_redirect_url)
        .await
        .map_err(ApiError::from_icon_source)?;

    let status = upstream.status();
    if status == 404 {
        return Err(ApiError::NotFound);
    }
    if status != 200 {
        return Err(ApiError::UpstreamUnavailable);
    }
    if let Some(length) = upstream
        .header("Content-Length")
        .and_then(|value| value.trim().parse::<u64>().ok())
        && length > bs_data::MAX_ICON_BYTES as u64
    {
        return Err(ApiError::from_icon_source(DataError::IconTooLarge));
    }

    let bytes = upstream
        .into_bytes()
        .await
        .map_err(ApiError::from_icon_source)?;
    if bytes.len() > bs_data::MAX_ICON_BYTES {
        return Err(ApiError::from_icon_source(DataError::IconTooLarge));
    }
    let content_type = bs_data::detect_image_content_type(&bytes)
        .ok_or_else(|| ApiError::from_icon_source(DataError::UnsupportedIconContentType))?;
    Ok((bytes, content_type))
}

async fn brawler_icon(raw_id: &str) -> Result<Response, ApiError> {
    let id = decode_path_segment(raw_id)
        .and_then(|value| value.parse::<u64>().ok())
        .ok_or_else(|| ApiError::BadRequest("invalid brawler id".to_string()))?;
    if id == 0 {
        return Ok(icon_missing_response());
    }

    let list = fetch_brawlapi_brawlers().await?;
    let url_map = build_icon_url_map(&list);
    let Some(icon_url) = url_map.get(&id) else {
        return Ok(icon_missing_response());
    };

    match fetch_icon(icon_url).await {
        Ok((bytes, content_type)) => Ok(icon_found_response(bytes, content_type)),
        Err(ApiError::NotFound) => Ok(icon_missing_response()),
        Err(error) => Err(error),
    }
}

async fn active_events(env: &Env) -> Result<Response, ApiError> {
    let meta = meta_catalog()?;
    let events = load_events(env).await?;
    let cached_at_epoch_secs = now_epoch_secs();
    let views = build_active_event_views(meta, events);
    Ok(json_response(
        &ActiveEventsResponse {
            events: views,
            cached_at_epoch_secs,
            disclaimer: DISCLAIMER,
        },
        200,
        Some(EVENTS_CACHE_CONTROL),
    ))
}

async fn player_plan(env: &Env, raw_tag: &str, raw_query: &str) -> Result<Response, ApiError> {
    let tag = decode_path_segment(raw_tag).ok_or(ApiError::InvalidTag)?;
    let normalized_tag = normalize_tag(&tag)?;
    let query = parse_plan_query(raw_query)?.resolve()?;
    let player = load_player(env, &normalized_tag).await?;
    let meta = meta_catalog()?;
    Ok(json_response(
        &compute_plan(meta, player, query)?,
        200,
        Some(PLAYER_CACHE_CONTROL),
    ))
}

async fn player_maps(env: &Env, raw_tag: &str, raw_query: &str) -> Result<Response, ApiError> {
    let tag = decode_path_segment(raw_tag).ok_or(ApiError::InvalidTag)?;
    let normalized_tag = normalize_tag(&tag)?;
    let query = parse_maps_query(raw_query)?.resolve()?;
    let player = load_player(env, &normalized_tag).await?;
    let meta = meta_catalog()?;
    let live_events = if query.active_only {
        Some(load_events(env).await?)
    } else {
        None
    };
    Ok(json_response(
        &compute_maps(meta, player, query, live_events.as_deref())?,
        200,
        Some(PLAYER_CACHE_CONTROL),
    ))
}

async fn handle_request(req: Request, env: Env) -> Response {
    let method = req.method();
    let path = req.path();
    let query = match req.url() {
        Ok(url) => match url.query() {
            Some(query) => query.to_string(),
            None => String::new(),
        },
        Err(_) => String::new(),
    };
    let route = classify_route(&path);

    if method != Method::Get {
        return match route {
            Route::NotFound => error_response(&ApiError::NotFound),
            _ => error_response(&ApiError::MethodNotAllowed),
        };
    }

    let result = match route {
        Route::FaviconIco => Ok(no_content_response()),
        Route::Health => health().await,
        Route::BrawlerMetadata => brawler_metadata().await,
        Route::BrawlerIcon(raw_id) => brawler_icon(&raw_id).await,
        Route::EventsActive => active_events(&env).await,
        Route::PlayerPlan(raw_tag) => player_plan(&env, &raw_tag, &query).await,
        Route::PlayerMaps(raw_tag) => player_maps(&env, &raw_tag, &query).await,
        Route::NotFound => Err(ApiError::NotFound),
    };

    match result {
        Ok(response) => response,
        Err(error) => error_response(&error),
    }
}

#[worker::event(fetch)]
pub async fn main(req: Request, env: Env, _ctx: Context) -> worker::Result<Response> {
    Ok(handle_request(req, env).await)
}

#[cfg(test)]
mod tests {
    use bs_core::validate_meta_catalog;

    use super::*;

    #[test]
    fn embedded_meta_catalog_parses_once_and_validates() {
        let first = meta_catalog().expect("embedded meta parses");
        let second = meta_catalog().expect("cached meta parses");
        assert!(std::ptr::eq(first, second));
        assert!(!first.brawlers.is_empty());
        assert!(!first.maps.is_empty());
        validate_meta_catalog(first).expect("embedded meta validates");
    }
}
