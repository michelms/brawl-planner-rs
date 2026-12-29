//! Pure Brawl Stars planning engine.
//!
//! This crate must remain free of I/O, network, clock, and environment access.
//! Its only dependencies are `serde` and `thiserror`.

pub mod costs;
pub mod error;
pub mod map_picker;
pub mod model;
pub mod tag;
pub mod upgrade;

pub use costs::*;
pub use error::CoreError;
pub use map_picker::{
    ranked_readiness_multiplier, readiness_multiplier, recommend_by_map_mode,
    recommend_by_map_mode_with_pool, summarize_modes, tier_from_account_fit,
};
pub use model::*;
pub use tag::{encode_tag_for_url, normalize_player_tag};
pub use upgrade::{rank_upgrades, ranked_readiness_summary, validate_meta_catalog};
