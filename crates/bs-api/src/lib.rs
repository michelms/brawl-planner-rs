//! Multi-user Axum 0.8 API and web UI for brawl-planner.

pub mod cache;
pub mod error;
pub mod routes;

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::sync::Arc;

use async_trait::async_trait;
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderName, HeaderValue, Method, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use bs_core::{MetaCatalog, PlayerProfile};
use bs_data::{BrawlApiClient, BrawlClient, BrawlerMetadataDto, DataError};
use tokio::sync::Semaphore;
use tower_governor::GovernorError;
use tower_governor::GovernorLayer;
use tower_governor::governor::GovernorConfigBuilder;
use tower_governor::key_extractor::PeerIpKeyExtractor;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::set_header::SetResponseHeaderLayer;

pub use crate::cache::{
    CachedEvents, CachedIcon, DEFAULT_EVENTS_TTL_SECS, DEFAULT_MAX_ENTRIES,
    DEFAULT_PLAYER_TTL_SECS, GroupedEvent, ICON_CACHE_MAX_ENTRIES, ICON_HIT_TTL_SECS,
    ICON_MISS_TTL_SECS, ICON_URL_MAP_TTL_SECS, IconCache, IconDataSource, METADATA_TTL_SECS,
    MemoryCache, PlayerDataSource, now_epoch_secs,
};
pub use crate::error::{ApiError, ErrorBody};

pub const DISCLAIMER: &str = "This content is not affiliated with, endorsed, sponsored, or specifically approved by Supercell and Supercell is not responsible for it. See Supercell's Fan Content Policy.";

pub const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; style-src 'self'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'";

const RATE_LIMIT_BURST: u32 = 30;
const RATE_LIMIT_PERIOD_MS: u64 = 300;
const MAX_REQUEST_BODY_BYTES: usize = 64 * 1024;

/// Shared application state for routes and middleware.
pub struct AppState {
    pub meta: Arc<MetaCatalog>,
    pub meta_as_of: Option<String>,
    pub data_source: Arc<dyn PlayerDataSource>,
    pub cache: MemoryCache,
    pub icon_cache: IconCache,
    pub icon_source: Arc<dyn IconDataSource>,
}

struct OfflineIconDataSource;

#[async_trait]
impl IconDataSource for OfflineIconDataSource {
    async fn get_icon_url_map(&self) -> Result<HashMap<u64, String>, ApiError> {
        Ok(HashMap::new())
    }

    async fn get_icon_bytes(
        &self,
        _url: &str,
    ) -> Result<Option<(Vec<u8>, &'static str)>, ApiError> {
        Ok(None)
    }

    async fn get_brawler_metadata(&self) -> Result<BTreeMap<u64, BrawlerMetadataDto>, ApiError> {
        Ok(BTreeMap::new())
    }
}

impl AppState {
    pub fn new(
        meta: Arc<MetaCatalog>,
        meta_as_of: Option<String>,
        data_source: Arc<dyn PlayerDataSource>,
    ) -> Self {
        Self {
            meta,
            meta_as_of,
            data_source,
            cache: MemoryCache::default(),
            icon_cache: IconCache::default(),
            icon_source: Arc::new(OfflineIconDataSource),
        }
    }

    pub fn with_cache(mut self, cache: MemoryCache) -> Self {
        self.cache = cache;
        self
    }

    pub fn with_icon_cache(mut self, icon_cache: IconCache) -> Self {
        self.icon_cache = icon_cache;
        self
    }

    pub fn with_icon_source(mut self, icon_source: Arc<dyn IconDataSource>) -> Self {
        self.icon_source = icon_source;
        self
    }
}

/// Production data source backed by [`BrawlClient`].
pub struct BrawlDataSource {
    client: BrawlClient,
}

impl BrawlDataSource {
    pub fn new(client: BrawlClient) -> Self {
        Self { client }
    }
}

#[async_trait]
impl PlayerDataSource for BrawlDataSource {
    async fn get_player(&self, normalized_tag: &str) -> Result<PlayerProfile, ApiError> {
        self.client
            .fetch_player(normalized_tag, false)
            .await
            .map_err(ApiError::from)
    }

    async fn get_active_events(&self) -> Result<Vec<GroupedEvent>, ApiError> {
        let raw = self
            .client
            .fetch_event_rotation(false)
            .await
            .map_err(ApiError::from)?;
        Ok(bs_data::deduplicate_events(&raw))
    }
}

/// Production icon source backed by [`BrawlApiClient`] with bounded CDN concurrency.
pub struct BrawlIconDataSource {
    client: BrawlApiClient,
    fetch_semaphore: Arc<Semaphore>,
}

impl BrawlIconDataSource {
    pub fn new(client: BrawlApiClient) -> Self {
        Self {
            client,
            fetch_semaphore: Arc::new(Semaphore::new(8)),
        }
    }
}

#[async_trait]
impl IconDataSource for BrawlIconDataSource {
    async fn get_icon_url_map(&self) -> Result<HashMap<u64, String>, ApiError> {
        self.client
            .fetch_brawler_icon_urls(false)
            .await
            .map_err(|error| match error {
                DataError::Io { .. }
                | DataError::Json { .. }
                | DataError::CacheCorruption(_)
                | DataError::InvalidConfig(_) => ApiError::Internal,
                _ => ApiError::UpstreamUnavailable,
            })
    }

    async fn get_icon_bytes(&self, url: &str) -> Result<Option<(Vec<u8>, &'static str)>, ApiError> {
        let _permit = self
            .fetch_semaphore
            .acquire()
            .await
            .map_err(|_| ApiError::Internal)?;
        match self.client.fetch_icon_bytes(url).await {
            Ok(pair) => Ok(Some(pair)),
            Err(DataError::IconNotFound) => Ok(None),
            Err(_) => Err(ApiError::UpstreamUnavailable),
        }
    }

    async fn get_brawler_metadata(&self) -> Result<BTreeMap<u64, BrawlerMetadataDto>, ApiError> {
        self.client
            .fetch_brawler_metadata(false)
            .await
            .map_err(|error| match error {
                DataError::Io { .. }
                | DataError::Json { .. }
                | DataError::CacheCorruption(_)
                | DataError::InvalidConfig(_) => ApiError::Internal,
                _ => ApiError::UpstreamUnavailable,
            })
    }
}

fn governor_error_response(error: GovernorError) -> Response {
    match error {
        GovernorError::TooManyRequests { wait_time, headers } => {
            let mut response = ApiError::RateLimited {
                retry_after_secs: Some(wait_time),
            }
            .into_response();
            if let Some(headers) = headers {
                for (name, value) in headers.iter() {
                    response.headers_mut().insert(name.clone(), value.clone());
                }
            }
            response
        }
        GovernorError::UnableToExtractKey => ApiError::Internal.into_response(),
        GovernorError::Other { .. } => ApiError::Internal.into_response(),
    }
}

fn apply_security_headers(router: Router) -> Router {
    router
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("x-content-type-options"),
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("x-frame-options"),
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("referrer-policy"),
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("content-security-policy"),
            HeaderValue::from_static(CONTENT_SECURITY_POLICY),
        ))
}

fn build_cors_layer(allowed_origins: &[String]) -> Option<CorsLayer> {
    let origins: Vec<HeaderValue> = allowed_origins
        .iter()
        .filter_map(|origin| {
            let trimmed = origin.trim();
            if trimmed.is_empty() || trimmed == "*" {
                return None;
            }
            HeaderValue::from_str(trimmed).ok()
        })
        .collect();

    if origins.is_empty() {
        return None;
    }

    Some(
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(origins))
            .allow_methods([Method::GET, Method::HEAD])
            .allow_headers([header::CONTENT_TYPE]),
    )
}

fn fail_closed_router() -> Router {
    Router::new().fallback(|| async { ApiError::Internal.into_response() })
}

/// Build the Axum 0.8 application router.
pub fn build_router(
    state: Arc<AppState>,
    allowed_origins: &[String],
    enable_rate_limit: bool,
) -> Router {
    let mut governed = Router::new()
        .route("/api/v1/events/active", get(routes::active_events))
        .route("/api/v1/players/{tag}/plan", get(routes::player_plan))
        .route("/api/v1/players/{tag}/maps", get(routes::player_maps))
        .with_state(Arc::clone(&state));

    if enable_rate_limit {
        let config = GovernorConfigBuilder::<PeerIpKeyExtractor, _>::default()
            .per_millisecond(RATE_LIMIT_PERIOD_MS)
            .burst_size(RATE_LIMIT_BURST)
            .finish();
        match config {
            Some(config) => {
                let layer = GovernorLayer::new(config).error_handler(governor_error_response);
                governed = governed.layer(layer);
            }
            None => {
                return fail_closed_router();
            }
        }
    }

    let ungoverned = Router::new()
        .route("/", get(routes::index))
        .route("/styles.css", get(routes::styles))
        .route("/app.js", get(routes::app_js))
        .route("/favicon.svg", get(routes::favicon_svg))
        .route("/favicon.ico", get(routes::favicon_ico))
        .route("/hero-banner.jpg", get(routes::hero_banner))
        .route("/api/v1/health", get(routes::health))
        .route("/api/v1/brawlers/metadata", get(routes::brawler_metadata))
        .route("/api/v1/brawlers/{id}/icon", get(routes::brawler_icon))
        .with_state(state);

    let mut router = Router::new()
        .merge(ungoverned)
        .merge(governed)
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BODY_BYTES));

    if let Some(cors) = build_cors_layer(allowed_origins) {
        router = router.layer(cors);
    }

    apply_security_headers(router)
}

/// Serve the web app on `addr` until Ctrl+C, with connect-info peer IPs attached
/// for the rate limiter.
pub async fn serve(
    addr: SocketAddr,
    state: Arc<AppState>,
    allowed_origins: &[String],
) -> Result<(), std::io::Error> {
    let app = build_router(state, allowed_origins, true);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
}
