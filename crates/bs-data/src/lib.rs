//! Data access layer for the brawl-planner workspace.
//!
//! This crate owns I/O, HTTP access, and caching. All external HTTP hosts are
//! restricted by allowlists, and API keys are never included in debug output or
//! error messages.

pub use bs_core;

pub mod brawl_client;
pub mod brawlapi_client;
pub mod cache;
pub mod dto;
pub mod error;
pub mod meta_loader;

pub use brawl_client::{
    BRAWL_HOST_ALLOWLIST, BrawlClient, BrawlClientConfig, build_player_url, map_status_error,
    map_status_error_with_body, parse_brawlers_json, parse_events_rotation_json, parse_player_json,
    validate_base_url, validate_redirect_url,
};
pub use brawlapi_client::{
    BRAWL_CDN_HOST_ALLOWLIST, BRAWLAPI_HOST_ALLOWLIST, BrawlApiBrawlerDto, BrawlApiClassDto,
    BrawlApiClient, BrawlApiClientConfig, BrawlApiRarityDto, BrawlerMetadataDto, MAX_ICON_BYTES,
    MapModeDescriptor, detect_image_content_type, extract_brawler_metadata_map,
    parse_brawlapi_brawlers_json, parse_brawlapi_maps_json, select_brawler_icon_url,
    validate_icon_redirect_url, validate_icon_url,
};
pub use cache::{DiskCache, current_epoch_secs, validate_cache_key};
pub use dto::{
    BrawlerInfoDto, BrawlersListDto, BuffiesDto, EventInfoDto, EventRotationItemDto,
    EventWindowDto, GroupedEventDto, NamedItemDto, PlayerBrawlerDto, PlayerDto, deduplicate_events,
    normalize_brawler_name,
};
pub use error::DataError;
pub use meta_loader::load_meta_catalog;
