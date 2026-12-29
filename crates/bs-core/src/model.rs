use serde::{Deserialize, Serialize};

/// Owned buffie slots for a single brawler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BuffieState {
    /// Number of buffies owned (clamped to `0..=MAX_BUFFIES` in helpers).
    #[serde(default)]
    pub owned: u8,
}

impl BuffieState {
    pub const fn new(owned: u8) -> Self {
        Self { owned }
    }

    /// Owned buffie count clamped to the valid maximum.
    pub fn owned_count(&self) -> u8 {
        self.owned.min(crate::costs::MAX_BUFFIES)
    }

    /// Missing buffie slots given the current owned count.
    pub fn missing(&self) -> u8 {
        crate::costs::MAX_BUFFIES.saturating_sub(self.owned_count())
    }

    /// Whether all buffie slots are owned.
    pub fn is_maxed(&self) -> bool {
        self.owned_count() >= crate::costs::MAX_BUFFIES
    }
}

fn default_true() -> bool {
    true
}

fn default_unrated_score() -> f64 {
    0.50
}

/// One brawler owned by the player's account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountBrawler {
    pub name: String,
    #[serde(default)]
    pub id: u64,
    pub power_level: u8,
    #[serde(default)]
    pub owned_gadget: bool,
    #[serde(default)]
    pub owned_star_power: bool,
    #[serde(default)]
    pub owned_gears: u8,
    #[serde(default)]
    pub owned_hypercharge: bool,
    #[serde(default)]
    pub buffies: BuffieState,
}

/// Player account profile with the owned brawler roster.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PlayerProfile {
    #[serde(default)]
    pub player_tag: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub brawlers: Vec<AccountBrawler>,
}

/// Meta tier from D (weakest) through S (strongest).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum MetaTier {
    #[default]
    D,
    C,
    B,
    A,
    S,
}

impl MetaTier {
    /// Normalized tier base score in `[0.2, 1.0]`.
    pub const fn base_score(self) -> f64 {
        match self {
            Self::D => 0.2,
            Self::C => 0.4,
            Self::B => 0.6,
            Self::A => 0.8,
            Self::S => 1.0,
        }
    }
}

/// Which maps are eligible for recommendation output.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapPool {
    /// All maps in the catalog.
    #[default]
    All,
    /// Only maps marked as part of the Ranked pool.
    Ranked,
}

/// Meta rating for a brawler.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrawlerMeta {
    pub name: String,
    pub tier: MetaTier,
    /// Normalized meta score in `[0.0, 1.0]`.
    pub score: f64,
    #[serde(default = "default_true")]
    pub rated: bool,
}

/// A brawler's fit score on one map/mode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapPickScore {
    pub brawler_name: String,
    /// Fit score in `[0.0, 1.0]`.
    pub score: f64,
}

/// An owned but underleveled brawler that could beat the current best pick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnderleveledWarning {
    pub brawler_name: String,
    pub meta_tier: MetaTier,
    /// Raw map fit score in `[0.0, 1.0]`.
    pub map_fit_score: f64,
    pub current_power: u8,
    /// Current account fit (`0.0` in Ranked pools below Power 11).
    pub current_account_fit: f64,
    /// Projected account fit at Power 11 with a full kit.
    pub potential_account_fit: f64,
    /// `potential_account_fit - current_best_account_fit`.
    pub beats_current_best_by: f64,
    pub ranked_ineligible: bool,
    pub message: String,
}

/// Per-map/mode brawler fit scores.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapModeMeta {
    pub map_name: String,
    pub mode: String,
    #[serde(default)]
    pub in_ranked: bool,
    #[serde(default)]
    pub picks: Vec<MapPickScore>,
}

/// Full meta catalog: brawler ratings plus map/mode pick scores.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MetaCatalog {
    #[serde(default)]
    pub ranked_season: Option<u32>,
    #[serde(default)]
    pub brawlers: Vec<BrawlerMeta>,
    #[serde(default)]
    pub maps: Vec<MapModeMeta>,
}

/// The next actionable upgrade milestone for an owned brawler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UpgradeStepKind {
    PowerTo7Gadget,
    PowerTo9StarPower,
    PowerTo11HyperCharge,
    MissingGadget,
    MissingStarPower,
    MissingGears,
    MissingHyperCharge,
    Buffies,
    RankedReady,
}

/// Ranking strategy for upgrade recommendations.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpgradeStrategy {
    /// Legacy resource-efficiency ranking.
    #[default]
    ResourceEfficiency,
    /// Ranked-focused readiness ranking.
    RankedEfficiency,
}

/// Ranked readiness coverage for one mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeCoverage {
    pub mode: String,
    /// Distinct owned P11 brawlers appearing on this mode's Ranked maps.
    pub ready_p11_count: usize,
    pub total_ranked_maps: usize,
}

/// Summary of an account's readiness across the Ranked map pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedReadinessSummary {
    /// Total owned brawlers at Power 11 or above.
    pub p11_count: usize,
    /// Target number of Power 11 brawlers for Diamond-ranked play.
    pub diamond_target: usize,
    /// Number of Ranked modes with at least one ready P11 brawler.
    pub modes_covered: usize,
    pub total_ranked_modes: usize,
    pub mode_coverage: Vec<ModeCoverage>,
}

/// Weights, optional budgets, and toggles for upgrade ranking.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpgradeConfig {
    pub coin_weight: f64,
    pub pp_weight: f64,
    /// Available coins, when a budget is provided.
    #[serde(default)]
    pub owned_coins: Option<u32>,
    /// Available Power Points, when a budget is provided.
    #[serde(default)]
    pub owned_pp: Option<u32>,
    pub include_buffies: bool,
    #[serde(default = "default_true")]
    pub include_unrated: bool,
    #[serde(default = "default_unrated_score")]
    pub unrated_score: f64,
    #[serde(default)]
    pub strategy: UpgradeStrategy,
}

impl Default for UpgradeConfig {
    fn default() -> Self {
        Self {
            coin_weight: 1.0,
            pp_weight: 1.0,
            owned_coins: None,
            owned_pp: None,
            include_buffies: true,
            include_unrated: true,
            unrated_score: default_unrated_score(),
            strategy: UpgradeStrategy::ResourceEfficiency,
        }
    }
}

impl UpgradeConfig {
    /// Whether a cost fits within the provided budgets.
    ///
    /// Returns `false` when no budgets are provided. When only one budget is
    /// provided, only that resource is checked.
    pub fn is_affordable(&self, coin_cost: u32, pp_cost: u32) -> bool {
        let coins_ok = self.owned_coins.is_none_or(|owned| coin_cost <= owned);
        let pp_ok = self.owned_pp.is_none_or(|owned| pp_cost <= owned);
        match (self.owned_coins, self.owned_pp) {
            (None, None) => false,
            _ => coins_ok && pp_ok,
        }
    }
}

/// Ranked upgrade recommendation for one owned brawler.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpgradeRecommendation {
    pub brawler_name: String,
    #[serde(default)]
    pub brawler_id: u64,
    pub tier: MetaTier,
    #[serde(default = "default_true")]
    pub is_rated: bool,
    pub step: UpgradeStepKind,
    pub current_power: u8,
    pub target_power: u8,
    pub coin_cost: u32,
    pub pp_cost: u32,
    pub weighted_cost: f64,
    pub meta_score: f64,
    pub mode_coverage: usize,
    pub milestone_gain: f64,
    pub roi_score: f64,
    pub affordable_now: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<String>,
    #[serde(default)]
    pub ranked_maps_strong: usize,
}

/// A brawler pick for a map/mode.
///
/// When used as a `MapRecommendation::upgrade_target`, `readiness` is the
/// projected fully-upgraded readiness (`1.0`) and `account_fit` is the projected
/// fit score after upgrading.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccountPick {
    pub brawler_name: String,
    #[serde(default)]
    pub brawler_id: u64,
    pub power_level: u8,
    pub fit_score: f64,
    pub readiness: f64,
    pub account_fit: f64,
    #[serde(default)]
    pub my_tier: MetaTier,
}

/// Per-map/mode picks for the account plus an optional upgrade target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapRecommendation {
    pub map_name: String,
    pub mode: String,
    #[serde(default)]
    pub in_ranked: bool,
    pub picks: Vec<AccountPick>,
    pub upgrade_target: Option<AccountPick>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub underleveled_warnings: Vec<UnderleveledWarning>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unowned_top_picks: Vec<MapPickScore>,
}

/// Aggregated pick strength for one brawler within a mode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModePickSummary {
    pub brawler_name: String,
    pub meta_tier: Option<MetaTier>,
    /// Mean fit score across the mode's maps where this brawler appears.
    pub average_fit: f64,
    /// Sum of fit scores divided by the mode's total map count.
    pub mode_score: f64,
    pub map_count: usize,
    pub owned_power: Option<u8>,
    pub ranked_ready: bool,
}

/// Top picks and map count for one mode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModeRankedSummary {
    pub mode: String,
    pub map_count: usize,
    pub top_picks: Vec<ModePickSummary>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::value::{
        BoolDeserializer, Error, F64Deserializer, MapDeserializer, SeqDeserializer, StrDeserializer,
    };
    use serde::de::{Deserialize, Deserializer, IntoDeserializer, Visitor};
    use serde::forward_to_deserialize_any;

    /// Minimal legacy-format value used to exercise `Deserialize` defaults
    /// without adding format crates to this pure core crate.
    #[derive(Debug)]
    enum LegacyValue {
        Str(&'static str),
        F64(f64),
        Bool(bool),
        Seq(Vec<LegacyValue>),
        Map(Vec<(&'static str, LegacyValue)>),
    }

    enum LegacyDeserializer {
        Str(StrDeserializer<'static, Error>),
        F64(F64Deserializer<Error>),
        Bool(BoolDeserializer<Error>),
        Seq(SeqDeserializer<std::vec::IntoIter<LegacyValue>, Error>),
        Map(MapDeserializer<'static, std::vec::IntoIter<(&'static str, LegacyValue)>, Error>),
    }

    impl<'de> IntoDeserializer<'de, Error> for LegacyValue {
        type Deserializer = LegacyDeserializer;

        fn into_deserializer(self) -> LegacyDeserializer {
            match self {
                Self::Str(value) => LegacyDeserializer::Str(value.into_deserializer()),
                Self::F64(value) => LegacyDeserializer::F64(value.into_deserializer()),
                Self::Bool(value) => LegacyDeserializer::Bool(BoolDeserializer::new(value)),
                Self::Seq(values) => {
                    LegacyDeserializer::Seq(SeqDeserializer::new(values.into_iter()))
                }
                Self::Map(entries) => {
                    LegacyDeserializer::Map(MapDeserializer::new(entries.into_iter()))
                }
            }
        }
    }

    impl<'de> Deserializer<'de> for LegacyDeserializer {
        type Error = Error;

        fn deserialize_any<V>(self, visitor: V) -> Result<V::Value, Self::Error>
        where
            V: Visitor<'de>,
        {
            match self {
                Self::Str(deserializer) => deserializer.deserialize_any(visitor),
                Self::F64(deserializer) => deserializer.deserialize_any(visitor),
                Self::Bool(deserializer) => deserializer.deserialize_any(visitor),
                Self::Seq(deserializer) => deserializer.deserialize_any(visitor),
                Self::Map(deserializer) => deserializer.deserialize_any(visitor),
            }
        }

        fn deserialize_enum<V>(
            self,
            name: &'static str,
            variants: &'static [&'static str],
            visitor: V,
        ) -> Result<V::Value, Self::Error>
        where
            V: Visitor<'de>,
        {
            match self {
                Self::Str(deserializer) => deserializer.deserialize_enum(name, variants, visitor),
                Self::F64(deserializer) => deserializer.deserialize_enum(name, variants, visitor),
                Self::Bool(deserializer) => deserializer.deserialize_enum(name, variants, visitor),
                Self::Seq(deserializer) => deserializer.deserialize_enum(name, variants, visitor),
                Self::Map(deserializer) => deserializer.deserialize_enum(name, variants, visitor),
            }
        }

        forward_to_deserialize_any! {
            bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
            bytes byte_buf option unit unit_struct newtype_struct seq tuple
            tuple_struct map struct identifier ignored_any
        }
    }

    fn legacy_catalog_value() -> LegacyValue {
        LegacyValue::Map(vec![
            (
                "brawlers",
                LegacyValue::Seq(vec![LegacyValue::Map(vec![
                    ("name", LegacyValue::Str("Shelly")),
                    ("tier", LegacyValue::Str("A")),
                    ("score", LegacyValue::F64(0.8)),
                ])]),
            ),
            (
                "maps",
                LegacyValue::Seq(vec![LegacyValue::Map(vec![
                    ("map_name", LegacyValue::Str("Legacy Map")),
                    ("mode", LegacyValue::Str("gemGrab")),
                    (
                        "picks",
                        LegacyValue::Seq(vec![LegacyValue::Map(vec![
                            ("brawler_name", LegacyValue::Str("Shelly")),
                            ("score", LegacyValue::F64(0.9)),
                        ])]),
                    ),
                ])]),
            ),
        ])
    }

    #[test]
    fn legacy_catalog_without_ranked_fields_defaults() {
        let deserializer: LegacyDeserializer = legacy_catalog_value().into_deserializer();
        let catalog = MetaCatalog::deserialize(deserializer)
            .expect("deserialize legacy catalog without ranked metadata");

        assert_eq!(catalog.ranked_season, None);
        assert_eq!(catalog.brawlers.len(), 1);
        assert_eq!(catalog.maps.len(), 1);
        assert!(!catalog.maps[0].in_ranked);
        assert_eq!(catalog.maps[0].map_name, "Legacy Map");
    }

    #[test]
    fn legacy_upgrade_config_without_strategy_defaults_to_resource_efficiency() {
        let value = LegacyValue::Map(vec![
            ("coin_weight", LegacyValue::F64(1.0)),
            ("pp_weight", LegacyValue::F64(2.0)),
            ("include_buffies", LegacyValue::Bool(true)),
        ]);
        let deserializer: LegacyDeserializer = value.into_deserializer();
        let config = UpgradeConfig::deserialize(deserializer)
            .expect("deserialize legacy upgrade config without strategy");

        assert_eq!(config.strategy, UpgradeStrategy::ResourceEfficiency);
        assert_eq!(config.coin_weight, 1.0);
        assert_eq!(config.pp_weight, 2.0);
        assert_eq!(config.owned_coins, None);
        assert_eq!(config.owned_pp, None);
        assert!(config.include_buffies);
        assert!(config.include_unrated);
        assert_eq!(config.unrated_score, 0.50);
        assert_eq!(
            UpgradeConfig::default().strategy,
            UpgradeStrategy::ResourceEfficiency
        );
    }
}
