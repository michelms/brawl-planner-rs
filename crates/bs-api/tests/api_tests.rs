use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderValue, Method, Request, StatusCode, header};
use axum::response::Response;
use bs_api::{
    ApiError, AppState, CONTENT_SECURITY_POLICY, DISCLAIMER, GroupedEvent, IconDataSource,
    PlayerDataSource, build_router,
};
use bs_core::{AccountBrawler, BrawlerMeta, BuffieState, MetaCatalog, MetaTier, PlayerProfile};
use bs_data::{BrawlerMetadataDto, EventWindowDto, load_meta_catalog, map_status_error_with_body};
use tower::ServiceExt;

struct FakeSource {
    player_calls: AtomicUsize,
    events_calls: AtomicUsize,
    profile: PlayerProfile,
    events: Vec<GroupedEvent>,
    fail_player: bool,
}

impl FakeSource {
    fn new(profile: PlayerProfile, events: Vec<GroupedEvent>, fail_player: bool) -> Self {
        Self {
            player_calls: AtomicUsize::new(0),
            events_calls: AtomicUsize::new(0),
            profile,
            events,
            fail_player,
        }
    }
}

#[async_trait]
impl PlayerDataSource for FakeSource {
    async fn get_player(&self, _normalized_tag: &str) -> Result<PlayerProfile, ApiError> {
        self.player_calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_player {
            let error = map_status_error_with_body(
                403,
                "https://api.brawlstars.com/v1/players/GG2UYR2?token=SECRET_CANARY_JWT_123",
                Some("GG2UYR2"),
                None,
                br#"{"reason":"accessDenied","message":"SECRET_CANARY_JWT_123"}"#,
            );
            return Err(ApiError::from(error));
        }
        Ok(self.profile.clone())
    }

    async fn get_active_events(&self) -> Result<Vec<GroupedEvent>, ApiError> {
        self.events_calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.events.clone())
    }
}

struct FakeIconSource {
    url_map_calls: AtomicUsize,
    icon_calls: AtomicUsize,
    metadata_calls: AtomicUsize,
    urls: HashMap<u64, String>,
    metadata: BTreeMap<u64, BrawlerMetadataDto>,
    bytes: Vec<u8>,
    content_type: &'static str,
}

impl FakeIconSource {
    fn new(urls: HashMap<u64, String>) -> Self {
        Self {
            url_map_calls: AtomicUsize::new(0),
            icon_calls: AtomicUsize::new(0),
            metadata_calls: AtomicUsize::new(0),
            urls,
            metadata: BTreeMap::new(),
            bytes: b"\x89PNG\r\n\x1a\nfake-icon-payload".to_vec(),
            content_type: "image/png",
        }
    }

    fn with_metadata(mut self, metadata: BTreeMap<u64, BrawlerMetadataDto>) -> Self {
        self.metadata = metadata;
        self
    }
}

#[async_trait]
impl IconDataSource for FakeIconSource {
    async fn get_icon_url_map(&self) -> Result<HashMap<u64, String>, ApiError> {
        self.url_map_calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.urls.clone())
    }

    async fn get_icon_bytes(&self, url: &str) -> Result<Option<(Vec<u8>, &'static str)>, ApiError> {
        self.icon_calls.fetch_add(1, Ordering::SeqCst);
        if self.urls.values().any(|candidate| candidate == url) {
            Ok(Some((self.bytes.clone(), self.content_type)))
        } else {
            Ok(None)
        }
    }

    async fn get_brawler_metadata(&self) -> Result<BTreeMap<u64, BrawlerMetadataDto>, ApiError> {
        self.metadata_calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.metadata.clone())
    }
}

fn sample_profile() -> PlayerProfile {
    PlayerProfile {
        player_tag: "GG2UYR2".to_string(),
        name: "FakePlayer".to_string(),
        brawlers: vec![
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
                name: "Kenji".to_string(),
                id: 12,
                power_level: 8,
                owned_gadget: true,
                owned_star_power: false,
                owned_gears: 0,
                owned_hypercharge: false,
                buffies: BuffieState::default(),
            },
            AccountBrawler {
                name: "Brock".to_string(),
                id: 42,
                power_level: 5,
                owned_gadget: false,
                owned_star_power: false,
                owned_gears: 0,
                owned_hypercharge: false,
                buffies: BuffieState::default(),
            },
        ],
    }
}

fn window(start: &str, end: &str) -> EventWindowDto {
    EventWindowDto {
        start_time: start.to_string(),
        end_time: end.to_string(),
    }
}

fn duplicate_live_events() -> Vec<GroupedEvent> {
    vec![
        GroupedEvent {
            mode: "gemGrab".to_string(),
            map_name: "Hard Rock Mine".to_string(),
            windows: vec![window("2026-12-27T10:00:00Z", "2026-12-27T12:00:00Z")],
        },
        GroupedEvent {
            mode: "GEMGRAB".to_string(),
            map_name: "hard rock mine".to_string(),
            windows: vec![window("2026-12-27T12:00:00Z", "2026-12-27T14:00:00Z")],
        },
    ]
}

fn test_state(source: Arc<FakeSource>) -> Arc<AppState> {
    let meta_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/meta.toml");
    let meta = load_meta_catalog(&meta_path).expect("load workspace meta.toml");
    let data_source: Arc<dyn PlayerDataSource> = source;
    Arc::new(AppState::new(Arc::new(meta), None, data_source))
}

fn test_state_with_icons(
    source: Arc<FakeSource>,
    icon_source: Arc<FakeIconSource>,
) -> Arc<AppState> {
    let meta_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/meta.toml");
    let meta = load_meta_catalog(&meta_path).expect("load workspace meta.toml");
    let data_source: Arc<dyn PlayerDataSource> = source;
    let icon_data_source: Arc<dyn IconDataSource> = icon_source;
    Arc::new(AppState::new(Arc::new(meta), None, data_source).with_icon_source(icon_data_source))
}

fn test_state_with_catalog(source: Arc<FakeSource>, meta: MetaCatalog) -> Arc<AppState> {
    let data_source: Arc<dyn PlayerDataSource> = source;
    Arc::new(AppState::new(Arc::new(meta), None, data_source))
}

fn plan_fixture_catalog() -> MetaCatalog {
    MetaCatalog {
        ranked_season: None,
        brawlers: vec![
            BrawlerMeta {
                name: "Shelly".to_string(),
                tier: MetaTier::B,
                score: 0.66,
                rated: true,
            },
            BrawlerMeta {
                name: "Spike".to_string(),
                tier: MetaTier::S,
                score: 0.95,
                rated: true,
            },
            BrawlerMeta {
                name: "Kenji".to_string(),
                tier: MetaTier::S,
                score: 0.92,
                rated: true,
            },
            BrawlerMeta {
                name: "Brock".to_string(),
                tier: MetaTier::C,
                score: 0.50,
                rated: false,
            },
        ],
        maps: Vec::new(),
    }
}

fn request(method: Method, uri: &str) -> Request<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .expect("build request");
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 40000))));
    request
}

async fn body_bytes(response: Response) -> Vec<u8> {
    axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("read response body")
        .to_vec()
}

#[tokio::test]
async fn static_routes_return_mime_security_headers_and_safe_dom() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(test_state(fake), &[], false);

    for (uri, mime) in [
        ("/", "text/html; charset=utf-8"),
        ("/styles.css", "text/css; charset=utf-8"),
        ("/app.js", "application/javascript; charset=utf-8"),
    ] {
        let response = router
            .clone()
            .oneshot(request(Method::GET, uri))
            .await
            .expect("static response");
        assert_eq!(response.status(), StatusCode::OK, "uri: {uri}");
        assert_eq!(
            response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some(mime),
            "uri: {uri}"
        );
        assert_eq!(
            response
                .headers()
                .get("x-content-type-options")
                .and_then(|value| value.to_str().ok()),
            Some("nosniff")
        );
        assert_eq!(
            response
                .headers()
                .get("x-frame-options")
                .and_then(|value| value.to_str().ok()),
            Some("DENY")
        );
        assert_eq!(
            response
                .headers()
                .get("referrer-policy")
                .and_then(|value| value.to_str().ok()),
            Some("no-referrer")
        );
        assert_eq!(
            response
                .headers()
                .get("content-security-policy")
                .and_then(|value| value.to_str().ok()),
            Some(CONTENT_SECURITY_POLICY)
        );

        let body = body_bytes(response).await;
        let text = String::from_utf8_lossy(&body);
        for forbidden in [
            "innerHTML",
            "outerHTML",
            "insertAdjacentHTML",
            "document.write",
        ] {
            assert!(
                !text.contains(forbidden),
                "forbidden sink in {uri}: {forbidden}"
            );
        }
        if uri == "/" {
            assert!(text.contains("Include Unrated"));
            assert!(text.contains("Resource Efficiency"));
            assert!(text.contains("Ranked Efficiency"));
        }
        if uri == "/app.js" {
            assert!(text.contains("createBrawlerIdentity"));
            assert!(text.contains("brawler-avatar"));
            assert!(text.contains("data-brawler-id"));
            assert!(text.contains("brawler-avatar-img"));
            assert!(text.contains("failedIconIds"));
            assert!(text.contains("/api/v1/brawlers/metadata"));
            assert!(text.contains("brawler-subtitle"));
            let start = text
                .find("function createBrawlerIdentity")
                .expect("createBrawlerIdentity definition");
            let end = text[start..]
                .find("\nfunction ")
                .map(|offset| start + offset)
                .unwrap_or(text.len());
            let identity_fn = &text[start..end];
            assert!(!identity_fn.contains("Unrated"));
            assert!(!identity_fn.contains("innerHTML"));
            assert!(!identity_fn.contains("style="));
            assert!(identity_fn.contains("brawler-subtitle"));
        }
        if uri == "/styles.css" {
            assert!(text.contains(".brawler-avatar"));
            assert!(text.contains(".brawler-avatar-img"));
            assert!(text.contains("object-fit: cover;"));
            assert!(text.contains("overflow: hidden;"));
            assert!(text.contains(".brawler-text"));
            assert!(text.contains("gap: 1px;"));
            assert!(text.contains(".brawler-subtitle"));
            assert!(text.contains("font-size: 0.72rem;"));
        }
    }
}

#[tokio::test]
async fn favicon_svg_and_ico_are_served_with_expected_headers() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(test_state(fake), &[], false);

    let svg_response = router
        .clone()
        .oneshot(request(Method::GET, "/favicon.svg"))
        .await
        .expect("favicon.svg response");
    assert_eq!(svg_response.status(), StatusCode::OK);
    assert_eq!(
        svg_response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("image/svg+xml; charset=utf-8")
    );
    assert_eq!(
        svg_response
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("public, max-age=86400")
    );
    assert_eq!(
        svg_response
            .headers()
            .get("content-security-policy")
            .and_then(|value| value.to_str().ok()),
        Some(CONTENT_SECURITY_POLICY)
    );
    let svg_body = body_bytes(svg_response).await;
    let svg = String::from_utf8_lossy(&svg_body);
    assert!(svg.contains("<svg"));
    assert!(!svg.contains("<script"));
    assert!(!svg.contains("data:image"));

    let ico_response = router
        .oneshot(request(Method::GET, "/favicon.ico"))
        .await
        .expect("favicon.ico response");
    assert_eq!(ico_response.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn index_and_stylesheet_expose_favicon_and_aligned_panel_rules() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(test_state(fake), &[], false);

    let index_response = router
        .clone()
        .oneshot(request(Method::GET, "/"))
        .await
        .expect("index response");
    assert_eq!(index_response.status(), StatusCode::OK);
    let index_body = body_bytes(index_response).await;
    let index = String::from_utf8_lossy(&index_body);
    assert!(index.contains(r#"href="/favicon.svg""#));
    assert!(index.contains(r#"name="theme-color""#));
    assert!(index.contains(r#"src="/hero-banner.jpg""#));
    assert!(index.contains(r#"alt="Brawl Planner moonlit arena hero artwork""#));
    assert!(index.contains(r#"class="hero-art""#));
    assert!(index.contains(r#"id="catalog-summary""#));
    assert!(index.contains("BRAWL STARS"));
    assert!(!index.contains("data:image/"));
    assert!(index.contains("Supercell"));

    let app_js_response = router
        .clone()
        .oneshot(request(Method::GET, "/app.js"))
        .await
        .expect("app.js response");
    assert_eq!(app_js_response.status(), StatusCode::OK);
    let app_js_body = body_bytes(app_js_response).await;
    let app_js = String::from_utf8_lossy(&app_js_body);
    for forbidden in [
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "document.write",
    ] {
        assert!(!app_js.contains(forbidden), "forbidden sink: {forbidden}");
    }

    let css_response = router
        .oneshot(request(Method::GET, "/styles.css"))
        .await
        .expect("styles response");
    assert_eq!(css_response.status(), StatusCode::OK);
    let css_body = body_bytes(css_response).await;
    let css = String::from_utf8_lossy(&css_body);
    assert!(css.contains("align-items: start;"));
    assert!(css.contains("height: 44px;"));
    assert!(css.contains("box-sizing: border-box;"));
    assert!(css.contains("min-height: 18px;"));
    assert!(css.contains("min-height: 20px;"));
    assert!(css.contains("align-items: baseline;"));
    assert!(css.contains("margin-bottom: 6px;"));
    assert!(css.contains("outline: 2px solid #5B9BF8;"));
    assert!(css.contains("outline-offset: 2px;"));
    assert!(css.contains("@media (min-width: 720px)"));
    assert!(css.contains("justify-content: space-between;"));
    assert!(css.contains("gap: 16px;"));
    assert!(css.contains(".brawler-avatar"));
    assert!(css.contains(".hero-art"));
    assert!(css.contains("object-position: center 22%;"));
    assert!(css.contains("#080D1A"));
}

#[tokio::test]
async fn hero_banner_serves_jpeg_with_cache_headers_and_magic_bytes() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(test_state(fake), &[], false);

    let response = router
        .oneshot(request(Method::GET, "/hero-banner.jpg"))
        .await
        .expect("hero banner response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("image/jpeg")
    );
    assert_eq!(
        response
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("public, max-age=86400")
    );
    assert_eq!(
        response
            .headers()
            .get("x-content-type-options")
            .and_then(|value| value.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        response
            .headers()
            .get("content-security-policy")
            .and_then(|value| value.to_str().ok()),
        Some(CONTENT_SECURITY_POLICY)
    );
    let body = body_bytes(response).await;
    assert!(body.len() > 2);
    assert_eq!(&body[..2], &[0xFF, 0xD8]);
}

#[tokio::test]
async fn brawler_icon_serves_cached_png_with_security_headers() {
    let urls = HashMap::from([(
        16_000_000_u64,
        "https://cdn.brawlify.com/brawlers/borderless/16000000.png".to_string(),
    )]);
    let icon_source = Arc::new(FakeIconSource::new(urls));
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(
        test_state_with_icons(fake, Arc::clone(&icon_source)),
        &[],
        false,
    );

    let first = router
        .clone()
        .oneshot(request(Method::GET, "/api/v1/brawlers/16000000/icon"))
        .await
        .expect("first icon response");
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(
        first
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("image/png")
    );
    assert_eq!(
        first
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("public, max-age=86400")
    );
    assert_eq!(
        first
            .headers()
            .get("x-content-type-options")
            .and_then(|value| value.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        first
            .headers()
            .get("content-security-policy")
            .and_then(|value| value.to_str().ok()),
        Some(CONTENT_SECURITY_POLICY)
    );
    let first_body = body_bytes(first).await;
    assert!(first_body.starts_with(b"\x89PNG\r\n\x1a\n"));

    let second = router
        .oneshot(request(Method::GET, "/api/v1/brawlers/16000000/icon"))
        .await
        .expect("second icon response");
    assert_eq!(second.status(), StatusCode::OK);
    assert_eq!(body_bytes(second).await, first_body);
    assert_eq!(icon_source.url_map_calls.load(Ordering::SeqCst), 1);
    assert_eq!(icon_source.icon_calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn unknown_brawler_icon_returns_404_and_negative_caches() {
    let urls = HashMap::from([(
        16_000_000_u64,
        "https://cdn.brawlify.com/brawlers/borderless/16000000.png".to_string(),
    )]);
    let icon_source = Arc::new(FakeIconSource::new(urls));
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(
        test_state_with_icons(fake, Arc::clone(&icon_source)),
        &[],
        false,
    );

    for _ in 0..2 {
        let response = router
            .clone()
            .oneshot(request(Method::GET, "/api/v1/brawlers/16999999/icon"))
            .await
            .expect("unknown icon response");
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
    assert_eq!(icon_source.url_map_calls.load(Ordering::SeqCst), 1);
    assert_eq!(icon_source.icon_calls.load(Ordering::SeqCst), 0);

    let invalid = router
        .clone()
        .oneshot(request(Method::GET, "/api/v1/brawlers/not-a-number/icon"))
        .await
        .expect("invalid id icon response");
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    let zero = router
        .oneshot(request(Method::GET, "/api/v1/brawlers/0/icon"))
        .await
        .expect("zero id icon response");
    assert_eq!(zero.status(), StatusCode::NOT_FOUND);
    assert_eq!(icon_source.url_map_calls.load(Ordering::SeqCst), 1);
    assert_eq!(icon_source.icon_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn forty_brawler_icons_bypass_supercell_rate_limit() {
    let urls: HashMap<u64, String> = (16_000_001_u64..=16_000_040_u64)
        .map(|id| {
            (
                id,
                format!("https://cdn.brawlify.com/brawlers/borderless/{id}.png"),
            )
        })
        .collect();
    let icon_source = Arc::new(FakeIconSource::new(urls));
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(
        test_state_with_icons(fake, Arc::clone(&icon_source)),
        &[],
        true,
    );

    for id in 16_000_001_u64..=16_000_040_u64 {
        let response = router
            .clone()
            .oneshot(request(Method::GET, &format!("/api/v1/brawlers/{id}/icon")))
            .await
            .expect("icon response");
        assert_eq!(response.status(), StatusCode::OK, "id: {id}");
    }
    assert_eq!(icon_source.url_map_calls.load(Ordering::SeqCst), 1);
    assert_eq!(icon_source.icon_calls.load(Ordering::SeqCst), 40);
}

#[tokio::test]
async fn brawler_metadata_serves_cached_map_with_headers_and_no_rate_limit() {
    let mut metadata = BTreeMap::new();
    metadata.insert(
        16_000_000_u64,
        BrawlerMetadataDto {
            id: 16_000_000,
            name: "Shelly".to_string(),
            brawler_class: Some("Damage Dealer".to_string()),
            rarity: Some("Starting Brawler".to_string()),
            rarity_color: Some("#b9eaff".to_string()),
        },
    );
    let icon_source = Arc::new(FakeIconSource::new(HashMap::new()).with_metadata(metadata));
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(
        test_state_with_icons(fake, Arc::clone(&icon_source)),
        &[],
        true,
    );

    let first = router
        .clone()
        .oneshot(request(Method::GET, "/api/v1/brawlers/metadata"))
        .await
        .expect("first metadata response");
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(
        first
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("public, max-age=86400")
    );
    assert_eq!(
        first
            .headers()
            .get("content-security-policy")
            .and_then(|value| value.to_str().ok()),
        Some(CONTENT_SECURITY_POLICY)
    );
    let first_body = body_bytes(first).await;
    let json: serde_json::Value = serde_json::from_slice(&first_body).expect("metadata JSON");
    assert_eq!(json["count"], 1);
    assert_eq!(json["source"], "brawlapi");
    let shelly = &json["brawlers"]["16000000"];
    assert_eq!(shelly["id"], 16_000_000);
    assert_eq!(shelly["name"], "Shelly");
    assert_eq!(shelly["class"], "Damage Dealer");
    assert_eq!(shelly["rarity"], "Starting Brawler");
    assert_eq!(shelly["rarity_color"], "#b9eaff");

    for _ in 0..39 {
        let response = router
            .clone()
            .oneshot(request(Method::GET, "/api/v1/brawlers/metadata"))
            .await
            .expect("cached metadata response");
        assert_eq!(response.status(), StatusCode::OK);
    }
    assert_eq!(icon_source.metadata_calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn health_returns_disclaimer_and_catalog_counts() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let state = test_state(fake);
    let expected_brawler_count = state.meta.brawlers.len();
    let expected_map_count = state.meta.maps.len();
    assert!(expected_brawler_count > 0);
    assert!(expected_map_count > 0);
    let router = build_router(state, &[], false);
    let response = router
        .oneshot(request(Method::GET, "/api/v1/health"))
        .await
        .expect("health response");
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_bytes(response).await;
    let json: serde_json::Value = serde_json::from_slice(&body).expect("health JSON");

    assert_eq!(json["status"], "ok");
    assert_eq!(json["service"], "brawl-planner-rs");
    assert_eq!(json["meta_brawler_count"], expected_brawler_count);
    assert_eq!(json["meta_map_count"], expected_map_count);
    assert_eq!(json["ranked_season"], 52);
    assert_eq!(json["ranked_map_count"], 24);
    assert_eq!(json["player_cache_ttl_secs"], 180);
    assert_eq!(json["events_cache_ttl_secs"], 300);
    assert_eq!(json["disclaimer"], DISCLAIMER);
}

#[tokio::test]
async fn plan_normalizes_tag_and_serves_second_call_from_cache() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(
        test_state_with_catalog(fake.clone(), plan_fixture_catalog()),
        &[],
        false,
    );

    let first = router
        .clone()
        .oneshot(request(Method::GET, "/api/v1/players/%23GG2UYR2/plan"))
        .await
        .expect("first plan response");
    assert_eq!(first.status(), StatusCode::OK);
    let first_body = body_bytes(first).await;
    let first_json: serde_json::Value = serde_json::from_slice(&first_body).expect("plan JSON");
    assert_eq!(first_json["player"]["player_tag"], "GG2UYR2");
    assert_eq!(first_json["strategy"], "resource_efficiency");
    assert_eq!(first_json["ranked_summary"]["p11_count"], 1);
    assert_eq!(first_json["ranked_summary"]["diamond_target"], 12);
    assert_eq!(first_json["ranked_summary"]["modes_covered"], 0);
    assert_eq!(first_json["ranked_summary"]["total_ranked_modes"], 0);
    assert_eq!(
        first_json["ranked_summary"]["mode_coverage"]
            .as_array()
            .map(Vec::len),
        Some(0)
    );
    let recommendations = first_json["recommendations"]
        .as_array()
        .expect("recommendations array");
    assert_eq!(recommendations.len(), 3);
    assert_eq!(first_json["rated_count"], 2);
    assert_eq!(first_json["unrated_count"], 1);
    assert_eq!(first_json["total_steps"], 3);
    assert_eq!(first_json["budget"]["include_unrated"], true);
    let brock = recommendations
        .iter()
        .find(|item| item["brawler_name"] == "Brock")
        .expect("Brock unrated recommendation");
    assert_eq!(brock["brawler_id"], 42);
    assert_eq!(brock["is_rated"], false);
    assert!(
        recommendations
            .iter()
            .any(|item| item["brawler_id"] == 10 && item["is_rated"] == true)
    );
    assert_eq!(
        recommendations.last().map(|item| &item["brawler_name"]),
        Some(&serde_json::json!("Brock"))
    );
    assert_eq!(fake.player_calls.load(Ordering::SeqCst), 1);

    let second = router
        .clone()
        .oneshot(request(Method::GET, "/api/v1/players/gg2uyr2/plan"))
        .await
        .expect("second plan response");
    assert_eq!(second.status(), StatusCode::OK);
    let second_body = body_bytes(second).await;
    let second_json: serde_json::Value = serde_json::from_slice(&second_body).expect("plan JSON");
    assert_eq!(
        first_json["recommendations"],
        second_json["recommendations"]
    );
    assert_eq!(fake.player_calls.load(Ordering::SeqCst), 1);

    let rated_only = router
        .oneshot(request(
            Method::GET,
            "/api/v1/players/GG2UYR2/plan?include_unrated=false",
        ))
        .await
        .expect("rated-only plan response");
    assert_eq!(rated_only.status(), StatusCode::OK);
    let rated_body = body_bytes(rated_only).await;
    let rated_json: serde_json::Value =
        serde_json::from_slice(&rated_body).expect("rated-only JSON");
    let rated_recommendations = rated_json["recommendations"]
        .as_array()
        .expect("rated recommendations array");
    assert_eq!(rated_recommendations.len(), 2);
    assert_eq!(rated_json["rated_count"], 2);
    assert_eq!(rated_json["unrated_count"], 0);
    assert_eq!(rated_json["total_steps"], 2);
    assert_eq!(rated_json["budget"]["include_unrated"], false);
    assert!(
        rated_recommendations
            .iter()
            .all(|item| item["is_rated"] == true && item["brawler_name"] != "Brock")
    );
}

#[tokio::test]
async fn plan_ranked_strategy_returns_ranked_steps_summary_and_reasons() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(
        test_state_with_catalog(fake.clone(), ranked_api_catalog()),
        &[],
        false,
    );
    let response = router
        .oneshot(request(
            Method::GET,
            "/api/v1/players/%23GG2UYR2/plan?strategy=ranked_efficiency",
        ))
        .await
        .expect("ranked plan response");
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_bytes(response).await;
    let json: serde_json::Value = serde_json::from_slice(&body).expect("ranked plan JSON");

    assert_eq!(json["strategy"], "ranked_efficiency");
    assert_eq!(json["ranked_summary"]["p11_count"], 1);
    assert_eq!(json["ranked_summary"]["diamond_target"], 12);
    assert_eq!(json["ranked_summary"]["modes_covered"], 1);
    assert_eq!(json["ranked_summary"]["total_ranked_modes"], 1);
    let coverage = json["ranked_summary"]["mode_coverage"]
        .as_array()
        .expect("mode coverage");
    assert_eq!(coverage.len(), 1);
    assert_eq!(coverage[0]["mode"], "gemGrab");
    assert_eq!(coverage[0]["ready_p11_count"], 1);
    assert_eq!(coverage[0]["total_ranked_maps"], 1);

    let recommendations = json["recommendations"].as_array().expect("recommendations");
    assert!(!recommendations.is_empty());
    assert!(
        recommendations
            .iter()
            .all(|item| item["step"] == "RankedReady")
    );
    assert!(
        recommendations
            .iter()
            .all(|item| item["reasons"].as_array().is_some_and(|r| !r.is_empty()))
    );
    assert!(
        recommendations
            .iter()
            .all(|item| item["ranked_maps_strong"].is_number())
    );
    let shelly = recommendations
        .iter()
        .find(|item| item["brawler_name"] == "Shelly")
        .expect("Shelly ranked recommendation");
    assert_eq!(shelly["step"], "RankedReady");
    assert_eq!(shelly["target_power"], 11);
    assert_eq!(shelly["ranked_maps_strong"], 1);
    let reasons = shelly["reasons"].as_array().expect("Shelly reasons");
    assert!(reasons.iter().any(|reason| reason == "A-Tier meta"));
    assert!(
        reasons
            .iter()
            .any(|reason| reason == "Strong on 1/1 Ranked maps")
    );
    assert!(
        reasons
            .iter()
            .any(|reason| reason == "Includes Hypercharge")
    );
}

#[tokio::test]
async fn invalid_strategy_returns_400_without_touching_upstream() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(test_state(fake.clone()), &[], false);
    for query in [
        "strategy=invalid",
        "strategy=Ranked_Efficiency",
        "strategy=",
    ] {
        let response = router
            .clone()
            .oneshot(request(
                Method::GET,
                &format!("/api/v1/players/GG2UYR2/plan?{query}"),
            ))
            .await
            .expect("invalid strategy response");
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "query: {query}");
        let body = body_bytes(response).await;
        let json: serde_json::Value = serde_json::from_slice(&body).expect("error JSON");
        assert_eq!(
            json["error"],
            "strategy must be 'resource_efficiency' or 'ranked_efficiency'"
        );
        assert_eq!(json["code"], "bad_request");
        let text = String::from_utf8_lossy(&body);
        assert!(!text.contains("invalid"));
    }
    assert_eq!(fake.player_calls.load(Ordering::SeqCst), 0);
    assert_eq!(fake.events_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn invalid_tag_returns_400_without_touching_source() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(test_state(fake.clone()), &[], false);
    let response = router
        .oneshot(request(Method::GET, "/api/v1/players/INVALID!TAG/plan"))
        .await
        .expect("invalid tag response");
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = body_bytes(response).await;
    let json: serde_json::Value = serde_json::from_slice(&body).expect("error JSON");
    assert_eq!(json["error"], "invalid player tag");
    assert_eq!(json["code"], "invalid_tag");
    assert_eq!(fake.player_calls.load(Ordering::SeqCst), 0);
    assert_eq!(fake.events_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn maps_active_only_deduplicates_duplicate_event_slots() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(test_state(fake.clone()), &[], false);

    let maps_response = router
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/v1/players/GG2UYR2/maps?active_only=true",
        ))
        .await
        .expect("maps response");
    assert_eq!(maps_response.status(), StatusCode::OK);
    let maps_body = body_bytes(maps_response).await;
    let maps_json: serde_json::Value = serde_json::from_slice(&maps_body).expect("maps JSON");
    let maps = maps_json["maps"].as_array().expect("maps array");
    assert_eq!(maps.len(), 1);
    assert_eq!(maps[0]["map_name"], "Hard Rock Mine");
    assert_eq!(maps[0]["mode"], "gemGrab");
    assert_eq!(maps[0]["picks"][0]["brawler_id"], 11);
    assert_eq!(fake.events_calls.load(Ordering::SeqCst), 1);

    let events_response = router
        .oneshot(request(Method::GET, "/api/v1/events/active"))
        .await
        .expect("events response");
    assert_eq!(events_response.status(), StatusCode::OK);
    let events_body = body_bytes(events_response).await;
    let events_json: serde_json::Value = serde_json::from_slice(&events_body).expect("events JSON");
    let events = events_json["events"].as_array().expect("events array");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["map_name"], "Hard Rock Mine");
    assert_eq!(events[0]["in_meta"], true);
    assert_eq!(
        events[0]["windows"].as_array().map(Vec::len),
        Some(2),
        "both active windows should be preserved"
    );
    assert_eq!(fake.events_calls.load(Ordering::SeqCst), 1);
}

fn ranked_api_catalog() -> MetaCatalog {
    use bs_core::{MapModeMeta, MapPickScore};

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

#[tokio::test]
async fn maps_pool_ranked_filters_non_ranked_and_exposes_summaries_and_warnings() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(
        test_state_with_catalog(fake.clone(), ranked_api_catalog()),
        &[],
        false,
    );

    let ranked_response = router
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/v1/players/%23GG2UYR2/maps?pool=ranked",
        ))
        .await
        .expect("ranked maps response");
    assert_eq!(ranked_response.status(), StatusCode::OK);
    let ranked_body = body_bytes(ranked_response).await;
    let ranked: serde_json::Value = serde_json::from_slice(&ranked_body).expect("ranked maps JSON");

    assert_eq!(ranked["pool"], "ranked");
    assert_eq!(ranked["ranked_season"], 52);
    assert_eq!(ranked["active_only"], false);
    assert!(ranked["mode_filter"].is_null());

    let maps = ranked["maps"].as_array().expect("maps array");
    assert_eq!(maps.len(), 1);
    assert_eq!(maps[0]["map_name"], "Hard Rock Mine");
    assert_eq!(maps[0]["mode"], "gemGrab");
    assert_eq!(maps[0]["in_ranked"], true);
    assert!(
        maps.iter().all(|map| map["in_ranked"] == true),
        "non-Ranked maps must be filtered out"
    );

    let picks = maps[0]["picks"].as_array().expect("picks array");
    assert_eq!(picks.len(), 1);
    assert_eq!(picks[0]["brawler_name"], "Spike");
    assert_eq!(picks[0]["power_level"], 11);
    assert_eq!(picks[0]["my_tier"], "S");

    let warnings = maps[0]["underleveled_warnings"]
        .as_array()
        .expect("underleveled warnings array");
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0]["brawler_name"], "Shelly");
    assert_eq!(warnings[0]["meta_tier"], "A");
    assert_eq!(warnings[0]["current_power"], 6);
    assert_eq!(warnings[0]["ranked_ineligible"], true);
    assert_eq!(warnings[0]["potential_account_fit"], 0.96);

    let unowned = maps[0]["unowned_top_picks"]
        .as_array()
        .expect("unowned top picks array");
    assert_eq!(unowned[0]["brawler_name"], "Unowned");

    let summaries = ranked["mode_summaries"]
        .as_array()
        .expect("mode summaries array");
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0]["mode"], "gemGrab");
    assert_eq!(summaries[0]["map_count"], 1);
    let top_picks = summaries[0]["top_picks"]
        .as_array()
        .expect("mode top picks array");
    assert_eq!(top_picks[0]["brawler_name"], "Unowned");
    assert!(top_picks[0]["owned_power"].is_null());
    assert_eq!(top_picks[0]["ranked_ready"], false);
    let spike_summary = top_picks
        .iter()
        .find(|pick| pick["brawler_name"] == "Spike")
        .expect("Spike mode summary");
    assert_eq!(spike_summary["owned_power"], 11);
    assert_eq!(spike_summary["ranked_ready"], true);
    assert_eq!(spike_summary["meta_tier"], "S");

    let all_response = router
        .clone()
        .oneshot(request(Method::GET, "/api/v1/players/GG2UYR2/maps"))
        .await
        .expect("all maps response");
    assert_eq!(all_response.status(), StatusCode::OK);
    let all_body = body_bytes(all_response).await;
    let all: serde_json::Value = serde_json::from_slice(&all_body).expect("all maps JSON");
    assert_eq!(all["pool"], "all");
    assert_eq!(all["ranked_season"], 52);
    let all_maps = all["maps"].as_array().expect("all maps array");
    assert_eq!(all_maps.len(), 2);
    assert!(
        all_maps
            .iter()
            .any(|map| map["map_name"] == "Goldarm Gulch")
    );
    assert!(all["player"]["player_tag"].is_string());
    assert_eq!(all["disclaimer"], DISCLAIMER);

    let filtered_response = router
        .oneshot(request(
            Method::GET,
            "/api/v1/players/GG2UYR2/maps?pool=all&mode=BOUNTY",
        ))
        .await
        .expect("mode filtered maps response");
    assert_eq!(filtered_response.status(), StatusCode::OK);
    let filtered_body = body_bytes(filtered_response).await;
    let filtered: serde_json::Value =
        serde_json::from_slice(&filtered_body).expect("filtered maps JSON");
    assert_eq!(filtered["mode_filter"], "BOUNTY");
    let filtered_maps = filtered["maps"].as_array().expect("filtered maps");
    assert_eq!(filtered_maps.len(), 1);
    assert_eq!(filtered_maps[0]["map_name"], "Goldarm Gulch");
    let filtered_summaries = filtered["mode_summaries"]
        .as_array()
        .expect("filtered summaries");
    assert_eq!(filtered_summaries.len(), 1);
    assert_eq!(filtered_summaries[0]["mode"], "bounty");
    assert_eq!(fake.player_calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn invalid_pool_returns_400_without_touching_upstream() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(test_state(fake.clone()), &[], false);
    for query in ["pool=invalid", "pool=Ranked", "pool="] {
        let response = router
            .clone()
            .oneshot(request(
                Method::GET,
                &format!("/api/v1/players/GG2UYR2/maps?{query}"),
            ))
            .await
            .expect("invalid pool response");
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "query: {query}");
        let body = body_bytes(response).await;
        let json: serde_json::Value = serde_json::from_slice(&body).expect("error JSON");
        assert_eq!(json["error"], "pool must be 'all' or 'ranked'");
        assert_eq!(json["code"], "bad_request");
        let text = String::from_utf8_lossy(&body);
        assert!(!text.contains("invalid"));
        assert!(!text.contains("Ranked"));
    }
    assert_eq!(fake.player_calls.load(Ordering::SeqCst), 0);
    assert_eq!(fake.events_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn app_js_contains_no_forbidden_dom_sinks_and_exposes_ranked_ui() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(test_state(fake), &[], false);
    let response = router
        .oneshot(request(Method::GET, "/app.js"))
        .await
        .expect("app.js response");
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_bytes(response).await;
    let text = String::from_utf8_lossy(&body);
    for forbidden in [
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "document.write",
    ] {
        assert!(!text.contains(forbidden), "forbidden sink: {forbidden}");
    }
    assert!(text.contains("pool"));
    assert!(text.contains("P11 Ready"));
    assert!(text.contains("Underleveled Top Pick"));
    assert!(text.contains("Ranked Readiness"));
    assert!(text.contains("Ranked Ready (P11)"));
    assert!(text.contains("resource_efficiency"));
    assert!(text.contains("ranked_efficiency"));
    assert!(text.contains("mode-chip"));
    assert!(text.contains("reason-chip"));
}

#[tokio::test]
async fn upstream_403_returns_sanitized_502_without_secret_canary() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        true,
    ));
    let router = build_router(test_state(fake), &[], false);
    let response = router
        .oneshot(request(Method::GET, "/api/v1/players/GG2UYR2/plan"))
        .await
        .expect("upstream error response");
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let body = body_bytes(response).await;
    let text = String::from_utf8_lossy(&body);
    assert!(!text.contains("SECRET_CANARY_JWT_123"));
    assert!(!text.to_lowercase().contains("bearer"));
    assert!(!text.to_lowercase().contains("authorization:"));
    let json: serde_json::Value = serde_json::from_slice(&body).expect("error JSON");
    assert_eq!(json["error"], "upstream game API authorization failed");
    assert_eq!(json["code"], "upstream_auth_failed");
}

#[tokio::test]
async fn disallowed_origin_omits_cors_header() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let allowed = vec!["https://good.example.com".to_string()];
    let router = build_router(test_state(fake), &allowed, false);

    let mut evil_request = request(Method::GET, "/api/v1/health");
    evil_request.headers_mut().insert(
        header::ORIGIN,
        HeaderValue::from_static("https://evil.example.com"),
    );
    let evil_response = router
        .clone()
        .oneshot(evil_request)
        .await
        .expect("evil origin response");
    assert_eq!(evil_response.status(), StatusCode::OK);
    assert!(
        evil_response
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none()
    );

    let mut good_request = request(Method::GET, "/api/v1/health");
    good_request.headers_mut().insert(
        header::ORIGIN,
        HeaderValue::from_static("https://good.example.com"),
    );
    let good_response = router
        .oneshot(good_request)
        .await
        .expect("good origin response");
    assert_eq!(
        good_response
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .and_then(|value| value.to_str().ok()),
        Some("https://good.example.com")
    );
}

#[tokio::test]
async fn rate_limiter_returns_429_after_burst_quota() {
    let fake = Arc::new(FakeSource::new(
        sample_profile(),
        duplicate_live_events(),
        false,
    ));
    let router = build_router(test_state(fake), &[], true);

    let mut limited_response = None;
    for _ in 0..64 {
        let response = router
            .clone()
            .oneshot(request(Method::GET, "/api/v1/events/active"))
            .await
            .expect("rate-limited response");
        if response.status() == StatusCode::TOO_MANY_REQUESTS {
            limited_response = Some(response);
            break;
        }
        assert_eq!(response.status(), StatusCode::OK);
    }

    let limited = limited_response.expect("expected a 429 after exceeding burst quota");
    assert!(limited.headers().get(header::RETRY_AFTER).is_some());
    let body = body_bytes(limited).await;
    let json: serde_json::Value = serde_json::from_slice(&body).expect("429 JSON");
    assert_eq!(json["code"], "rate_limited");
}
