use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::costs::{
    BUFFIE_COINS, BUFFIE_PP, GADGET_COINS, HYPER_CHARGE_COINS, MAX_BUFFIES, MAX_GEARS,
    STAR_POWER_COINS, SUPER_RARE_GEAR_COINS, cost_to_ranked_ready, power_level_cost,
};
use crate::error::CoreError;
use crate::model::{
    AccountBrawler, BrawlerMeta, MapModeMeta, MetaCatalog, MetaTier, ModeCoverage, PlayerProfile,
    RankedReadinessSummary, UpgradeConfig, UpgradeRecommendation, UpgradeStepKind, UpgradeStrategy,
};

pub(crate) struct Milestone {
    pub(crate) kind: UpgradeStepKind,
    pub(crate) target_power: u8,
    pub(crate) coin_cost: u32,
    pub(crate) pp_cost: u32,
    pub(crate) gain: f64,
}

/// Validate a meta catalog's structure and scores.
pub fn validate_meta_catalog(meta: &MetaCatalog) -> Result<(), CoreError> {
    let mut seen_brawlers: HashSet<&str> = HashSet::new();

    for brawler in &meta.brawlers {
        if brawler.name.trim().is_empty() {
            return Err(CoreError::InvalidMetaConfig(
                "brawler name must not be empty".to_string(),
            ));
        }
        if !seen_brawlers.insert(brawler.name.as_str()) {
            return Err(CoreError::InvalidMetaConfig(format!(
                "duplicate brawler entry: {}",
                brawler.name
            )));
        }
        validate_score(brawler.score, &format!("brawler '{}'", brawler.name))?;
    }

    let mut seen_maps: HashSet<&str> = HashSet::new();

    for map in &meta.maps {
        if map.map_name.trim().is_empty() {
            return Err(CoreError::InvalidMetaConfig(
                "map name must not be empty".to_string(),
            ));
        }
        if map.mode.trim().is_empty() {
            return Err(CoreError::InvalidMetaConfig(
                "map mode must not be empty".to_string(),
            ));
        }
        if !seen_maps.insert(map.map_name.as_str()) {
            return Err(CoreError::InvalidMetaConfig(format!(
                "duplicate map entry: {}",
                map.map_name
            )));
        }

        let mut seen_picks: HashSet<&str> = HashSet::new();
        for pick in &map.picks {
            if pick.brawler_name.trim().is_empty() {
                return Err(CoreError::InvalidMetaConfig(format!(
                    "empty brawler name in map '{}'",
                    map.map_name
                )));
            }
            if !seen_brawlers.contains(pick.brawler_name.as_str()) {
                return Err(CoreError::UnknownBrawler(pick.brawler_name.clone()));
            }
            if !seen_picks.insert(pick.brawler_name.as_str()) {
                return Err(CoreError::InvalidMetaConfig(format!(
                    "duplicate pick '{}' in map '{}'",
                    pick.brawler_name, map.map_name
                )));
            }
            validate_score(
                pick.score,
                &format!("map '{}' pick '{}'", map.map_name, pick.brawler_name),
            )?;
        }
    }

    Ok(())
}

pub(crate) fn validate_score(score: f64, context: &str) -> Result<(), CoreError> {
    if !score.is_finite() {
        return Err(CoreError::NonFiniteScore(format!(
            "{context} score is not finite: {score}"
        )));
    }
    if !(0.0..=1.0).contains(&score) {
        return Err(CoreError::InvalidMetaConfig(format!(
            "{context} score is out of range [0, 1]: {score}"
        )));
    }
    Ok(())
}

/// Whether a brawler has every progression item and maximum buffies.
pub(crate) fn is_maxed(brawler: &AccountBrawler) -> bool {
    brawler.power_level.clamp(1, 11) >= 11
        && brawler.owned_gadget
        && brawler.owned_star_power
        && brawler.owned_hypercharge
        && brawler.owned_gears.min(MAX_GEARS) >= MAX_GEARS
        && brawler.buffies.is_maxed()
}

/// Compute the next actionable progression milestone for one owned brawler.
///
/// Already-owned items are respected even when they were acquired below the
/// power level normally associated with them.
pub(crate) fn next_milestone(brawler: &AccountBrawler, include_buffies: bool) -> Option<Milestone> {
    let power = brawler.power_level.clamp(1, 11);

    if power < 7 {
        let (mut coin_cost, pp_cost) = power_level_cost(power, 7);
        if !brawler.owned_gadget {
            coin_cost = coin_cost.saturating_add(GADGET_COINS);
        }
        return Some(Milestone {
            kind: UpgradeStepKind::PowerTo7Gadget,
            target_power: 7,
            coin_cost,
            pp_cost,
            gain: 0.90,
        });
    }

    if !brawler.owned_gadget {
        return Some(Milestone {
            kind: UpgradeStepKind::MissingGadget,
            target_power: power,
            coin_cost: GADGET_COINS,
            pp_cost: 0,
            gain: 0.50,
        });
    }

    if power < 9 {
        let (mut coin_cost, pp_cost) = power_level_cost(power, 9);
        if !brawler.owned_star_power {
            coin_cost = coin_cost.saturating_add(STAR_POWER_COINS);
        }
        return Some(Milestone {
            kind: UpgradeStepKind::PowerTo9StarPower,
            target_power: 9,
            coin_cost,
            pp_cost,
            gain: 0.95,
        });
    }

    if !brawler.owned_star_power {
        return Some(Milestone {
            kind: UpgradeStepKind::MissingStarPower,
            target_power: power,
            coin_cost: STAR_POWER_COINS,
            pp_cost: 0,
            gain: 0.65,
        });
    }

    if power < 11 {
        let (mut coin_cost, pp_cost) = power_level_cost(power, 11);
        if !brawler.owned_hypercharge {
            coin_cost = coin_cost.saturating_add(HYPER_CHARGE_COINS);
        }
        return Some(Milestone {
            kind: UpgradeStepKind::PowerTo11HyperCharge,
            target_power: 11,
            coin_cost,
            pp_cost,
            gain: 1.00,
        });
    }

    let missing_gears = MAX_GEARS.saturating_sub(brawler.owned_gears.min(MAX_GEARS));
    if missing_gears > 0 {
        return Some(Milestone {
            kind: UpgradeStepKind::MissingGears,
            target_power: power,
            coin_cost: u32::from(missing_gears).saturating_mul(SUPER_RARE_GEAR_COINS),
            pp_cost: 0,
            gain: 0.30,
        });
    }

    if !brawler.owned_hypercharge {
        return Some(Milestone {
            kind: UpgradeStepKind::MissingHyperCharge,
            target_power: power,
            coin_cost: HYPER_CHARGE_COINS,
            pp_cost: 0,
            gain: 0.80,
        });
    }

    if include_buffies {
        let missing_buffies = MAX_BUFFIES.saturating_sub(brawler.buffies.owned_count());
        if missing_buffies > 0 {
            return Some(Milestone {
                kind: UpgradeStepKind::Buffies,
                target_power: power,
                coin_cost: u32::from(missing_buffies).saturating_mul(BUFFIE_COINS),
                pp_cost: u32::from(missing_buffies).saturating_mul(BUFFIE_PP),
                gain: 0.25,
            });
        }
    }

    None
}

fn coverage_count(meta: &MetaCatalog, brawler_name: &str) -> usize {
    meta.maps
        .iter()
        .filter(|map| {
            map.picks
                .iter()
                .any(|pick| pick.brawler_name == brawler_name && pick.score > 0.0)
        })
        .count()
}

fn meta_quality(tier: MetaTier, score: f64) -> f64 {
    0.6 * score + 0.4 * tier.base_score()
}

fn selected_ranked_maps(meta: &MetaCatalog) -> Vec<&MapModeMeta> {
    let flagged: Vec<&MapModeMeta> = meta.maps.iter().filter(|map| map.in_ranked).collect();
    if flagged.is_empty() {
        meta.maps.iter().collect()
    } else {
        flagged
    }
}

fn ranked_tier_multiplier(tier: MetaTier) -> f64 {
    match tier {
        MetaTier::S => 1.5,
        MetaTier::A => 1.25,
        MetaTier::B => 0.85,
        MetaTier::C => 0.45,
        MetaTier::D => 0.15,
    }
}

fn mode_display_label(mode: &str) -> String {
    match mode {
        "gemGrab" => "Gem Grab".to_string(),
        "brawlBall" => "Brawl Ball".to_string(),
        "hotZone" => "Hot Zone".to_string(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => {
                    let mut label = first.to_uppercase().collect::<String>();
                    label.push_str(chars.as_str());
                    label
                }
                None => String::new(),
            }
        }
    }
}

/// Summarize owned Power 11 coverage across the Ranked map pool.
pub fn ranked_readiness_summary(
    player: &PlayerProfile,
    meta: &MetaCatalog,
) -> RankedReadinessSummary {
    let p11_count = player
        .brawlers
        .iter()
        .filter(|brawler| brawler.power_level >= 11)
        .count();
    let p11_names: HashSet<&str> = player
        .brawlers
        .iter()
        .filter(|brawler| brawler.power_level >= 11)
        .map(|brawler| brawler.name.as_str())
        .collect();

    let mut by_mode: BTreeMap<&str, (HashSet<&str>, usize)> = BTreeMap::new();
    for map in selected_ranked_maps(meta) {
        let entry = by_mode
            .entry(map.mode.as_str())
            .or_insert_with(|| (HashSet::new(), 0));
        entry.1 += 1;
        for pick in &map.picks {
            if p11_names.contains(pick.brawler_name.as_str()) {
                entry.0.insert(pick.brawler_name.as_str());
            }
        }
    }

    let mode_coverage: Vec<ModeCoverage> = by_mode
        .into_iter()
        .map(|(mode, (ready_names, total_ranked_maps))| ModeCoverage {
            mode: mode.to_string(),
            ready_p11_count: ready_names.len(),
            total_ranked_maps,
        })
        .collect();
    let modes_covered = mode_coverage
        .iter()
        .filter(|coverage| coverage.ready_p11_count >= 1)
        .count();
    let total_ranked_modes = mode_coverage.len();

    RankedReadinessSummary {
        p11_count,
        diamond_target: 12,
        modes_covered,
        total_ranked_modes,
        mode_coverage,
    }
}

/// Rank the next actionable upgrade for each owned brawler by deterministic ROI.
pub fn rank_upgrades(
    player: &PlayerProfile,
    meta: &MetaCatalog,
    config: &UpgradeConfig,
) -> Result<Vec<UpgradeRecommendation>, CoreError> {
    validate_meta_catalog(meta)?;

    if !config.coin_weight.is_finite() || !config.pp_weight.is_finite() {
        return Err(CoreError::NonFiniteScore(
            "upgrade weights must be finite".to_string(),
        ));
    }
    if config.coin_weight < 0.0 || config.pp_weight < 0.0 {
        return Err(CoreError::InvalidMetaConfig(
            "upgrade weights must be non-negative".to_string(),
        ));
    }
    validate_score(config.unrated_score, "config.unrated_score")?;

    let meta_by_name: HashMap<&str, &BrawlerMeta> = meta
        .brawlers
        .iter()
        .map(|brawler| (brawler.name.as_str(), brawler))
        .collect();

    match config.strategy {
        UpgradeStrategy::ResourceEfficiency => {
            let mut recommendations = Vec::new();

            for brawler in &player.brawlers {
                let Some(milestone) = next_milestone(brawler, config.include_buffies) else {
                    continue;
                };
                let meta_entry = meta_by_name.get(brawler.name.as_str()).copied();
                let (is_rated, tier, meta_score) = match meta_entry {
                    Some(entry) if entry.rated => (true, entry.tier, entry.score),
                    _ => {
                        if !config.include_unrated {
                            continue;
                        }
                        (
                            false,
                            meta_entry.map_or(MetaTier::default(), |entry| entry.tier),
                            config.unrated_score,
                        )
                    }
                };

                let weighted_cost = f64::from(milestone.coin_cost) * config.coin_weight
                    + f64::from(milestone.pp_cost) * config.pp_weight;
                let denominator = if weighted_cost > 0.0 {
                    weighted_cost
                } else {
                    1.0
                };
                let coverage = coverage_count(meta, &brawler.name);
                let coverage_bonus = 0.05 * coverage as f64;
                let value = (meta_quality(tier, meta_score) + coverage_bonus) * milestone.gain;
                let roi_score = value / denominator;

                recommendations.push(UpgradeRecommendation {
                    brawler_name: brawler.name.clone(),
                    brawler_id: brawler.id,
                    tier,
                    is_rated,
                    step: milestone.kind,
                    current_power: brawler.power_level.clamp(1, 11),
                    target_power: milestone.target_power,
                    coin_cost: milestone.coin_cost,
                    pp_cost: milestone.pp_cost,
                    weighted_cost,
                    meta_score,
                    mode_coverage: coverage,
                    milestone_gain: milestone.gain,
                    roi_score,
                    affordable_now: config.is_affordable(milestone.coin_cost, milestone.pp_cost),
                    reasons: Vec::new(),
                    ranked_maps_strong: 0,
                });
            }

            recommendations.sort_by(|a, b| {
                b.is_rated
                    .cmp(&a.is_rated)
                    .then_with(|| b.roi_score.total_cmp(&a.roi_score))
                    .then_with(|| b.meta_score.total_cmp(&a.meta_score))
                    .then_with(|| a.brawler_name.cmp(&b.brawler_name))
            });

            Ok(recommendations)
        }
        UpgradeStrategy::RankedEfficiency => {
            let summary = ranked_readiness_summary(player, meta);
            let ranked_maps = selected_ranked_maps(meta);
            let total_ranked_maps = ranked_maps.len();
            let mode_ready_counts: HashMap<&str, usize> = summary
                .mode_coverage
                .iter()
                .map(|coverage| (coverage.mode.as_str(), coverage.ready_p11_count))
                .collect();
            let mut recommendations = Vec::new();

            for brawler in &player.brawlers {
                let meta_entry = meta_by_name.get(brawler.name.as_str()).copied();
                let (is_rated, tier, meta_score) = match meta_entry {
                    Some(entry) if entry.rated => (true, entry.tier, entry.score),
                    _ => {
                        if !config.include_unrated {
                            continue;
                        }
                        (
                            false,
                            meta_entry.map_or(MetaTier::default(), |entry| entry.tier),
                            config.unrated_score,
                        )
                    }
                };

                // The catalog exposes normalized impact via `score`; treat a
                // strong rated score as the Hypercharge-impact threshold.
                let require_hc = meta_entry.is_some_and(|entry| entry.rated && entry.score >= 0.5);
                let (step, target_power, coin_cost, pp_cost, gain, is_buffie_polish) =
                    match cost_to_ranked_ready(brawler, require_hc) {
                        Some((coin_cost, pp_cost)) => (
                            UpgradeStepKind::RankedReady,
                            11,
                            coin_cost,
                            pp_cost,
                            1.0,
                            false,
                        ),
                        None => {
                            let Some(milestone) = next_milestone(brawler, config.include_buffies)
                            else {
                                continue;
                            };
                            if milestone.kind != UpgradeStepKind::Buffies {
                                continue;
                            }
                            (
                                milestone.kind,
                                milestone.target_power,
                                milestone.coin_cost,
                                milestone.pp_cost,
                                milestone.gain,
                                true,
                            )
                        }
                    };

                let mut ranked_maps_strong = 0usize;
                let mut modes_for_brawler: BTreeSet<&str> = BTreeSet::new();
                for map in &ranked_maps {
                    if map
                        .picks
                        .iter()
                        .any(|pick| pick.brawler_name == brawler.name)
                    {
                        ranked_maps_strong += 1;
                        modes_for_brawler.insert(map.mode.as_str());
                    }
                }

                let mut gap_modes: Vec<&str> = Vec::new();
                let mut mode_gap_bonus: f64 = 0.0;
                for &mode in &modes_for_brawler {
                    match mode_ready_counts.get(mode).copied().unwrap_or(0) {
                        0 => {
                            gap_modes.push(mode);
                            mode_gap_bonus += 0.35;
                        }
                        1 => mode_gap_bonus += 0.15,
                        _ => {}
                    }
                }
                mode_gap_bonus = mode_gap_bonus.min(0.80);
                let versatility_bonus = 0.04 * (ranked_maps_strong.min(12) as f64);
                let ranked_coverage_boost = 1.0 + versatility_bonus + mode_gap_bonus;
                let tier_multiplier = ranked_tier_multiplier(tier);

                let mut value =
                    meta_quality(tier, meta_score) * tier_multiplier * ranked_coverage_boost * gain;
                if is_buffie_polish
                    && brawler.power_level >= 11
                    && summary.p11_count < summary.diamond_target
                {
                    value *= 0.35;
                }
                if !value.is_finite() {
                    return Err(CoreError::NonFiniteScore(format!(
                        "ranked upgrade value for '{}' is not finite",
                        brawler.name
                    )));
                }

                let weighted_cost = f64::from(coin_cost) * config.coin_weight
                    + f64::from(pp_cost) * config.pp_weight;
                if !weighted_cost.is_finite() {
                    return Err(CoreError::NonFiniteScore(format!(
                        "ranked upgrade weighted_cost for '{}' is not finite",
                        brawler.name
                    )));
                }
                let denominator = if weighted_cost > 0.0 {
                    weighted_cost
                } else {
                    1.0
                };
                let roi_score = value / denominator;
                if !roi_score.is_finite() {
                    return Err(CoreError::NonFiniteScore(format!(
                        "ranked upgrade roi for '{}' is not finite",
                        brawler.name
                    )));
                }

                let mut reasons = Vec::new();
                if is_rated {
                    reasons.push(format!("{:?}-Tier meta", tier));
                } else {
                    reasons.push("Unrated fallback".to_string());
                }
                if ranked_maps_strong > 0 {
                    reasons.push(format!(
                        "Strong on {ranked_maps_strong}/{total_ranked_maps} Ranked maps"
                    ));
                }
                if !gap_modes.is_empty() {
                    let labels: Vec<String> = gap_modes
                        .iter()
                        .map(|mode| mode_display_label(mode))
                        .collect();
                    reasons.push(format!("Fills {} gap", labels.join(" & ")));
                }
                if is_buffie_polish {
                    reasons.push("Already Ranked-ready — Buffie polish".to_string());
                } else if require_hc && !brawler.owned_hypercharge {
                    reasons.push("Includes Hypercharge".to_string());
                }

                recommendations.push(UpgradeRecommendation {
                    brawler_name: brawler.name.clone(),
                    brawler_id: brawler.id,
                    tier,
                    is_rated,
                    step,
                    current_power: brawler.power_level.clamp(1, 11),
                    target_power,
                    coin_cost,
                    pp_cost,
                    weighted_cost,
                    meta_score,
                    mode_coverage: ranked_maps_strong,
                    milestone_gain: gain,
                    roi_score,
                    affordable_now: config.is_affordable(coin_cost, pp_cost),
                    reasons,
                    ranked_maps_strong,
                });
            }

            recommendations.sort_by(|a, b| {
                b.roi_score
                    .total_cmp(&a.roi_score)
                    .then_with(|| a.brawler_name.cmp(&b.brawler_name))
            });

            Ok(recommendations)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        BuffieState, MapModeMeta, MapPickScore, MetaTier, UpgradeConfig, UpgradeStepKind,
    };

    fn brawler(name: &str, power_level: u8) -> AccountBrawler {
        AccountBrawler {
            name: name.to_string(),
            id: 0,
            power_level,
            owned_gadget: false,
            owned_star_power: false,
            owned_gears: 0,
            owned_hypercharge: false,
            buffies: BuffieState::default(),
        }
    }

    fn brawler_with_id(name: &str, id: u64, power_level: u8) -> AccountBrawler {
        AccountBrawler {
            id,
            ..brawler(name, power_level)
        }
    }

    fn meta_brawler(name: &str, tier: MetaTier, score: f64) -> BrawlerMeta {
        BrawlerMeta {
            name: name.to_string(),
            tier,
            score,
            rated: true,
        }
    }

    #[test]
    fn s_tier_p6_beats_d_tier_p10() {
        let s_brawler = brawler("Sniper", 6);
        let mut d_brawler = brawler("Bruiser", 10);
        d_brawler.owned_gadget = true;
        d_brawler.owned_star_power = true;
        d_brawler.owned_hypercharge = true;

        let player = PlayerProfile {
            player_tag: "8P2LQ0Y9R".to_string(),
            name: "Tester".to_string(),
            brawlers: vec![d_brawler, s_brawler],
        };
        let meta = MetaCatalog {
            ranked_season: None,
            brawlers: vec![
                meta_brawler("Sniper", MetaTier::S, 0.95),
                meta_brawler("Bruiser", MetaTier::D, 0.15),
            ],
            maps: vec![],
        };

        let recs = rank_upgrades(&player, &meta, &UpgradeConfig::default()).expect("valid");
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].brawler_name, "Sniper");
        assert_eq!(recs[0].step, UpgradeStepKind::PowerTo7Gadget);
        assert_eq!(recs[1].brawler_name, "Bruiser");
    }

    #[test]
    fn maxed_brawler_emits_nothing() {
        let maxed = AccountBrawler {
            name: "Maxed".to_string(),
            id: 0,
            power_level: 11,
            owned_gadget: true,
            owned_star_power: true,
            owned_gears: 2,
            owned_hypercharge: true,
            buffies: BuffieState::new(3),
        };
        let player = PlayerProfile {
            player_tag: "8P2LQ0Y9R".to_string(),
            name: "Tester".to_string(),
            brawlers: vec![maxed],
        };
        let meta = MetaCatalog {
            ranked_season: None,
            brawlers: vec![meta_brawler("Maxed", MetaTier::S, 1.0)],
            maps: vec![],
        };

        let recs = rank_upgrades(&player, &meta, &UpgradeConfig::default()).expect("valid");
        assert!(recs.is_empty());
    }

    #[test]
    fn owned_hypercharge_skips_hypercharge_coin_cost() {
        let base = AccountBrawler {
            name: "Mico".to_string(),
            id: 0,
            power_level: 10,
            owned_gadget: true,
            owned_star_power: true,
            owned_gears: 2,
            owned_hypercharge: false,
            buffies: BuffieState::default(),
        };
        let with_hc = AccountBrawler {
            owned_hypercharge: true,
            ..base.clone()
        };
        let meta = MetaCatalog {
            ranked_season: None,
            brawlers: vec![meta_brawler("Mico", MetaTier::A, 0.8)],
            maps: vec![],
        };
        let config = UpgradeConfig::default();

        let without_player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![base],
        };
        let with_player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![with_hc],
        };

        let without_recs = rank_upgrades(&without_player, &meta, &config).expect("valid");
        let with_recs = rank_upgrades(&with_player, &meta, &config).expect("valid");

        assert_eq!(without_recs[0].step, UpgradeStepKind::PowerTo11HyperCharge);
        assert_eq!(with_recs[0].step, UpgradeStepKind::PowerTo11HyperCharge);
        assert_eq!(without_recs[0].coin_cost, 2_800 + 5_000);
        assert_eq!(with_recs[0].coin_cost, 2_800);
        assert_eq!(without_recs[0].pp_cost, 1_440);
        assert_eq!(with_recs[0].pp_cost, 1_440);
    }

    #[test]
    fn budget_flags_affordable_now() {
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![brawler("Sniper", 6)],
        };
        let meta = MetaCatalog {
            ranked_season: None,
            brawlers: vec![meta_brawler("Sniper", MetaTier::S, 0.9)],
            maps: vec![],
        };

        let mut config = UpgradeConfig {
            owned_coins: Some(1_480),
            owned_pp: Some(210),
            ..UpgradeConfig::default()
        };
        let recs = rank_upgrades(&player, &meta, &config).expect("valid");
        assert_eq!(recs[0].coin_cost, 1_480);
        assert_eq!(recs[0].pp_cost, 210);
        assert!(recs[0].affordable_now);

        config.owned_coins = Some(1_479);
        let recs = rank_upgrades(&player, &meta, &config).expect("valid");
        assert!(!recs[0].affordable_now);

        config.owned_coins = Some(10_000);
        config.owned_pp = Some(209);
        let recs = rank_upgrades(&player, &meta, &config).expect("valid");
        assert!(!recs[0].affordable_now);

        let no_budgets = UpgradeConfig::default();
        let recs = rank_upgrades(&player, &meta, &no_budgets).expect("valid");
        assert!(!recs[0].affordable_now);
    }

    #[test]
    fn include_buffies_false_suppresses_buffie_recommendations() {
        let almost_maxed = AccountBrawler {
            name: "Buffie".to_string(),
            id: 0,
            power_level: 11,
            owned_gadget: true,
            owned_star_power: true,
            owned_gears: 2,
            owned_hypercharge: true,
            buffies: BuffieState::default(),
        };
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![almost_maxed],
        };
        let meta = MetaCatalog {
            ranked_season: None,
            brawlers: vec![meta_brawler("Buffie", MetaTier::A, 0.8)],
            maps: vec![],
        };

        let with_buffies = UpgradeConfig {
            include_buffies: true,
            ..UpgradeConfig::default()
        };
        let recs = rank_upgrades(&player, &meta, &with_buffies).expect("valid");
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].step, UpgradeStepKind::Buffies);
        assert_eq!(recs[0].coin_cost, 3_000);
        assert_eq!(recs[0].pp_cost, 6_000);

        let without_buffies = UpgradeConfig {
            include_buffies: false,
            ..UpgradeConfig::default()
        };
        let recs = rank_upgrades(&player, &meta, &without_buffies).expect("valid");
        assert!(recs.is_empty());
    }

    #[test]
    fn pp_bottleneck_weighting_shifts_ranking() {
        let mut pp_heavy = brawler("Alpha", 6);
        pp_heavy.owned_gadget = true;

        let mut coin_only = brawler("Beta", 11);
        coin_only.owned_gadget = true;
        coin_only.owned_star_power = true;
        coin_only.owned_gears = 1;
        coin_only.owned_hypercharge = true;
        coin_only.buffies = BuffieState::new(3);

        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![pp_heavy, coin_only],
        };
        let meta = MetaCatalog {
            ranked_season: None,
            brawlers: vec![
                meta_brawler("Alpha", MetaTier::S, 0.9),
                meta_brawler("Beta", MetaTier::A, 0.6),
            ],
            maps: vec![],
        };

        let low_pp_weight = UpgradeConfig {
            coin_weight: 1.0,
            pp_weight: 0.0,
            owned_coins: None,
            owned_pp: None,
            include_buffies: true,
            ..UpgradeConfig::default()
        };
        let recs = rank_upgrades(&player, &meta, &low_pp_weight).expect("valid");
        assert_eq!(recs[0].brawler_name, "Alpha");

        let high_pp_weight = UpgradeConfig {
            coin_weight: 1.0,
            pp_weight: 50.0,
            owned_coins: None,
            owned_pp: None,
            include_buffies: true,
            ..UpgradeConfig::default()
        };
        let recs = rank_upgrades(&player, &meta, &high_pp_weight).expect("valid");
        assert_eq!(recs[0].brawler_name, "Beta");
    }

    #[test]
    fn deterministic_tie_breaking_sorts_by_name() {
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![brawler("Zed", 6), brawler("Amy", 6)],
        };
        let meta = MetaCatalog {
            ranked_season: None,
            brawlers: vec![
                meta_brawler("Zed", MetaTier::S, 0.9),
                meta_brawler("Amy", MetaTier::S, 0.9),
            ],
            maps: vec![],
        };

        let first = rank_upgrades(&player, &meta, &UpgradeConfig::default()).expect("valid");
        let second = rank_upgrades(&player, &meta, &UpgradeConfig::default()).expect("valid");
        assert_eq!(first, second);
        assert_eq!(first[0].brawler_name, "Amy");
        assert_eq!(first[1].brawler_name, "Zed");
    }

    #[test]
    fn mode_coverage_increases_roi() {
        let mk_player = |name: &str| PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![brawler(name, 6)],
        };
        let meta = MetaCatalog {
            ranked_season: None,
            brawlers: vec![
                meta_brawler("WidelyPlayed", MetaTier::A, 0.7),
                meta_brawler("Niche", MetaTier::A, 0.7),
            ],
            maps: vec![MapModeMeta {
                in_ranked: false,
                map_name: "Gem Fort".to_string(),
                mode: "Gem Grab".to_string(),
                picks: vec![MapPickScore {
                    brawler_name: "WidelyPlayed".to_string(),
                    score: 0.8,
                }],
            }],
        };
        let config = UpgradeConfig::default();

        let wide = rank_upgrades(&mk_player("WidelyPlayed"), &meta, &config).expect("valid");
        let niche = rank_upgrades(&mk_player("Niche"), &meta, &config).expect("valid");
        assert_eq!(wide[0].mode_coverage, 1);
        assert_eq!(niche[0].mode_coverage, 0);
        assert!(wide[0].roi_score > niche[0].roi_score);
    }

    #[test]
    fn validate_meta_catalog_rejects_bad_entries() {
        let ok_brawler = meta_brawler("Ace", MetaTier::A, 0.5);
        let ok_map = MapModeMeta {
            in_ranked: false,
            map_name: "Map".to_string(),
            mode: "Mode".to_string(),
            picks: vec![MapPickScore {
                brawler_name: "Ace".to_string(),
                score: 0.5,
            }],
        };

        let duplicate_brawler = MetaCatalog {
            ranked_season: None,
            brawlers: vec![ok_brawler.clone(), ok_brawler.clone()],
            maps: vec![],
        };
        assert!(matches!(
            validate_meta_catalog(&duplicate_brawler),
            Err(CoreError::InvalidMetaConfig(_))
        ));

        let empty_brawler_name = MetaCatalog {
            ranked_season: None,
            brawlers: vec![meta_brawler("   ", MetaTier::A, 0.5)],
            maps: vec![],
        };
        assert!(matches!(
            validate_meta_catalog(&empty_brawler_name),
            Err(CoreError::InvalidMetaConfig(_))
        ));

        let duplicate_map = MetaCatalog {
            ranked_season: None,
            brawlers: vec![ok_brawler.clone()],
            maps: vec![ok_map.clone(), ok_map],
        };
        assert!(matches!(
            validate_meta_catalog(&duplicate_map),
            Err(CoreError::InvalidMetaConfig(_))
        ));

        let empty_map_name = MetaCatalog {
            ranked_season: None,
            brawlers: vec![ok_brawler.clone()],
            maps: vec![MapModeMeta {
                in_ranked: false,
                map_name: " ".to_string(),
                mode: "Mode".to_string(),
                picks: vec![],
            }],
        };
        assert!(matches!(
            validate_meta_catalog(&empty_map_name),
            Err(CoreError::InvalidMetaConfig(_))
        ));

        let unknown_pick = MetaCatalog {
            ranked_season: None,
            brawlers: vec![ok_brawler.clone()],
            maps: vec![MapModeMeta {
                in_ranked: false,
                map_name: "Map".to_string(),
                mode: "Mode".to_string(),
                picks: vec![MapPickScore {
                    brawler_name: "Ghost".to_string(),
                    score: 0.5,
                }],
            }],
        };
        assert!(matches!(
            validate_meta_catalog(&unknown_pick),
            Err(CoreError::UnknownBrawler(_))
        ));

        let out_of_range = MetaCatalog {
            ranked_season: None,
            brawlers: vec![meta_brawler("Ace", MetaTier::A, 1.5)],
            maps: vec![],
        };
        assert!(matches!(
            validate_meta_catalog(&out_of_range),
            Err(CoreError::InvalidMetaConfig(_))
        ));

        let non_finite = MetaCatalog {
            ranked_season: None,
            brawlers: vec![meta_brawler("Ace", MetaTier::A, f64::NAN)],
            maps: vec![],
        };
        assert!(matches!(
            validate_meta_catalog(&non_finite),
            Err(CoreError::NonFiniteScore(_))
        ));
    }

    #[test]
    fn unknown_owned_brawler_is_skipped_when_unrated_excluded() {
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![brawler("Mystery", 5)],
        };
        let meta = MetaCatalog {
            ranked_season: None,
            brawlers: vec![],
            maps: vec![],
        };
        let config = UpgradeConfig {
            include_unrated: false,
            ..UpgradeConfig::default()
        };
        let recommendations = rank_upgrades(&player, &meta, &config).expect("skip unrated");
        assert!(recommendations.is_empty());
    }

    #[test]
    fn skips_unrated_brawler_and_keeps_rated_brawler() {
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![brawler("Brock", 5), brawler("Spike", 6)],
        };
        let meta = MetaCatalog {
            ranked_season: None,
            brawlers: vec![meta_brawler("Spike", MetaTier::S, 0.95)],
            maps: vec![],
        };
        let config = UpgradeConfig {
            include_unrated: false,
            ..UpgradeConfig::default()
        };

        let recommendations = rank_upgrades(&player, &meta, &config).expect("skip unrated");
        assert_eq!(recommendations.len(), 1);
        assert_eq!(recommendations[0].brawler_name, "Spike");

        let meta_with_unknown_pick = MetaCatalog {
            ranked_season: None,
            brawlers: vec![meta_brawler("Spike", MetaTier::S, 0.95)],
            maps: vec![MapModeMeta {
                in_ranked: false,
                map_name: "Map".to_string(),
                mode: "Mode".to_string(),
                picks: vec![MapPickScore {
                    brawler_name: "Ghost".to_string(),
                    score: 0.5,
                }],
            }],
        };
        assert!(matches!(
            validate_meta_catalog(&meta_with_unknown_pick),
            Err(CoreError::UnknownBrawler(_))
        ));
    }

    #[test]
    fn includes_unrated_brawler_with_id_after_rated_brawler() {
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![
                brawler_with_id("Brock", 777, 6),
                brawler_with_id("Spike", 42, 6),
            ],
        };
        let meta = MetaCatalog {
            ranked_season: None,
            brawlers: vec![meta_brawler("Spike", MetaTier::D, 0.1)],
            maps: vec![],
        };

        let recommendations =
            rank_upgrades(&player, &meta, &UpgradeConfig::default()).expect("include unrated");
        assert_eq!(recommendations.len(), 2);
        assert_eq!(recommendations[0].brawler_name, "Spike");
        assert!(recommendations[0].is_rated);
        assert_eq!(recommendations[0].brawler_id, 42);
        assert_eq!(recommendations[1].brawler_name, "Brock");
        assert!(!recommendations[1].is_rated);
        assert_eq!(recommendations[1].brawler_id, 777);
        assert_eq!(recommendations[1].meta_score, 0.5);
        assert_eq!(recommendations[1].mode_coverage, 0);
    }

    #[test]
    fn rated_false_meta_entry_is_treated_as_unrated() {
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![brawler_with_id("Scaffold", 99, 6)],
        };
        let mut scaffold = meta_brawler("Scaffold", MetaTier::C, 0.5);
        scaffold.rated = false;
        let meta = MetaCatalog {
            ranked_season: None,
            brawlers: vec![scaffold],
            maps: vec![],
        };

        let included =
            rank_upgrades(&player, &meta, &UpgradeConfig::default()).expect("include unrated");
        assert_eq!(included.len(), 1);
        assert!(!included[0].is_rated);
        assert_eq!(included[0].brawler_id, 99);
        assert_eq!(included[0].meta_score, 0.5);

        let excluded = rank_upgrades(
            &player,
            &meta,
            &UpgradeConfig {
                include_unrated: false,
                ..UpgradeConfig::default()
            },
        )
        .expect("exclude unrated");
        assert!(excluded.is_empty());
    }

    #[test]
    fn rejects_invalid_unrated_score() {
        let player = PlayerProfile::default();
        let meta = MetaCatalog::default();

        for (score, expect_non_finite) in [
            (f64::NAN, true),
            (f64::INFINITY, true),
            (1.5, false),
            (-0.1, false),
        ] {
            let config = UpgradeConfig {
                unrated_score: score,
                ..UpgradeConfig::default()
            };
            let result = rank_upgrades(&player, &meta, &config);
            if expect_non_finite {
                assert!(matches!(result, Err(CoreError::NonFiniteScore(_))));
            } else {
                assert!(matches!(result, Err(CoreError::InvalidMetaConfig(_))));
            }
        }
    }

    fn ranked_config() -> UpgradeConfig {
        UpgradeConfig {
            strategy: UpgradeStrategy::RankedEfficiency,
            ..UpgradeConfig::default()
        }
    }

    #[test]
    fn resource_efficiency_preserves_legacy_ordering_and_fields() {
        let mut bruiser = brawler("Bruiser", 10);
        bruiser.owned_gadget = true;
        bruiser.owned_star_power = true;
        bruiser.owned_hypercharge = true;
        let sniper = brawler("Sniper", 6);

        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![bruiser, sniper],
        };
        let meta = MetaCatalog {
            ranked_season: Some(52),
            brawlers: vec![
                meta_brawler("Sniper", MetaTier::S, 0.95),
                meta_brawler("Bruiser", MetaTier::D, 0.15),
            ],
            maps: vec![],
        };

        let config = UpgradeConfig::default();
        assert_eq!(config.strategy, UpgradeStrategy::ResourceEfficiency);
        let recs = rank_upgrades(&player, &meta, &config).expect("valid");
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].brawler_name, "Sniper");
        assert_eq!(recs[0].step, UpgradeStepKind::PowerTo7Gadget);
        assert_eq!(recs[0].coin_cost, 1_480);
        assert_eq!(recs[0].pp_cost, 210);
        assert!(recs[0].reasons.is_empty());
        assert_eq!(recs[0].ranked_maps_strong, 0);
        assert_eq!(recs[1].brawler_name, "Bruiser");
        assert!(recs[1].reasons.is_empty());
        assert_eq!(recs[1].ranked_maps_strong, 0);

        let explicit = UpgradeConfig {
            strategy: UpgradeStrategy::ResourceEfficiency,
            ..UpgradeConfig::default()
        };
        let explicit_recs = rank_upgrades(&player, &meta, &explicit).expect("valid");
        assert_eq!(recs, explicit_recs);
    }

    #[test]
    fn ranked_efficiency_s_tier_flex_beats_cheap_c_d_p10() {
        let flex = AccountBrawler {
            name: "Flex".to_string(),
            id: 1,
            power_level: 8,
            owned_gadget: true,
            owned_star_power: false,
            owned_gears: 0,
            owned_hypercharge: false,
            buffies: BuffieState::default(),
        };
        let cheap = AccountBrawler {
            name: "Cheap".to_string(),
            id: 2,
            power_level: 10,
            owned_gadget: true,
            owned_star_power: true,
            owned_gears: 2,
            owned_hypercharge: false,
            buffies: BuffieState::default(),
        };
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![cheap.clone(), flex.clone()],
        };
        let meta = MetaCatalog {
            ranked_season: Some(52),
            brawlers: vec![
                meta_brawler("Flex", MetaTier::S, 0.95),
                meta_brawler("Cheap", MetaTier::C, 0.40),
            ],
            maps: vec![MapModeMeta {
                in_ranked: true,
                map_name: "Ranked Map".to_string(),
                mode: "gemGrab".to_string(),
                picks: vec![
                    MapPickScore {
                        brawler_name: "Flex".to_string(),
                        score: 0.90,
                    },
                    MapPickScore {
                        brawler_name: "Cheap".to_string(),
                        score: 0.75,
                    },
                ],
            }],
        };

        let recs = rank_upgrades(&player, &meta, &ranked_config()).expect("valid ranked");
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].brawler_name, "Flex");
        assert_eq!(recs[0].step, UpgradeStepKind::RankedReady);
        assert_eq!(recs[0].current_power, 8);
        assert_eq!(recs[0].target_power, 11);
        let (flex_coin, flex_pp) = cost_to_ranked_ready(&flex, true).expect("flex cost");
        assert_eq!(recs[0].coin_cost, flex_coin);
        assert_eq!(recs[0].pp_cost, flex_pp);
        assert_eq!(recs[0].ranked_maps_strong, 1);
        assert!(recs[0].reasons.iter().any(|reason| reason == "S-Tier meta"));
        assert!(
            recs[0]
                .reasons
                .iter()
                .any(|reason| reason == "Includes Hypercharge")
        );
        assert!(
            recs[0]
                .reasons
                .iter()
                .any(|reason| reason == "Strong on 1/1 Ranked maps")
        );

        assert_eq!(recs[1].brawler_name, "Cheap");
        assert_eq!(recs[1].step, UpgradeStepKind::RankedReady);
        assert_eq!(recs[1].coin_cost, 2_800);
        assert_eq!(recs[1].pp_cost, 1_440);
        assert!(recs[1].roi_score < recs[0].roi_score);
        assert!(
            recs[1]
                .reasons
                .iter()
                .all(|reason| reason != "Includes Hypercharge")
        );
    }

    #[test]
    fn ranked_efficiency_mode_gap_boost_ranks_zero_p11_mode_first() {
        let gap = AccountBrawler {
            name: "Gap".to_string(),
            id: 1,
            power_level: 9,
            owned_gadget: true,
            owned_star_power: true,
            owned_gears: 0,
            owned_hypercharge: false,
            buffies: BuffieState::default(),
        };
        let covered = AccountBrawler {
            name: "Covered".to_string(),
            ..gap.clone()
        };
        let anchor_one = AccountBrawler {
            name: "AnchorOne".to_string(),
            id: 10,
            power_level: 11,
            owned_gadget: true,
            owned_star_power: true,
            owned_gears: 2,
            owned_hypercharge: true,
            buffies: BuffieState::new(3),
        };
        let anchor_two = AccountBrawler {
            name: "AnchorTwo".to_string(),
            id: 11,
            ..anchor_one.clone()
        };
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![covered, gap, anchor_one, anchor_two],
        };
        let meta = MetaCatalog {
            ranked_season: Some(52),
            brawlers: vec![
                meta_brawler("Gap", MetaTier::S, 0.90),
                meta_brawler("Covered", MetaTier::S, 0.90),
                meta_brawler("AnchorOne", MetaTier::A, 0.80),
                meta_brawler("AnchorTwo", MetaTier::A, 0.80),
            ],
            maps: vec![
                MapModeMeta {
                    in_ranked: true,
                    map_name: "Bounty Map".to_string(),
                    mode: "bounty".to_string(),
                    picks: vec![MapPickScore {
                        brawler_name: "Gap".to_string(),
                        score: 0.85,
                    }],
                },
                MapModeMeta {
                    in_ranked: true,
                    map_name: "Knockout Map".to_string(),
                    mode: "knockout".to_string(),
                    picks: vec![
                        MapPickScore {
                            brawler_name: "Covered".to_string(),
                            score: 0.85,
                        },
                        MapPickScore {
                            brawler_name: "AnchorOne".to_string(),
                            score: 0.90,
                        },
                        MapPickScore {
                            brawler_name: "AnchorTwo".to_string(),
                            score: 0.90,
                        },
                    ],
                },
            ],
        };

        let recs = rank_upgrades(&player, &meta, &ranked_config()).expect("valid ranked");
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].brawler_name, "Gap");
        assert_eq!(recs[1].brawler_name, "Covered");
        assert!(recs[0].roi_score > recs[1].roi_score);
        assert_eq!(recs[0].ranked_maps_strong, 1);
        assert_eq!(recs[1].ranked_maps_strong, 1);
        assert!(
            recs[0]
                .reasons
                .iter()
                .any(|reason| reason == "Fills Bounty gap")
        );
        assert!(
            recs[1]
                .reasons
                .iter()
                .all(|reason| !reason.starts_with("Fills "))
        );
    }

    #[test]
    fn ranked_efficiency_p11_unlock_beats_buffie_polish_before_twelve() {
        let new_star = AccountBrawler {
            name: "NewStar".to_string(),
            id: 1,
            power_level: 10,
            owned_gadget: true,
            owned_star_power: true,
            owned_gears: 2,
            owned_hypercharge: false,
            buffies: BuffieState::default(),
        };
        let polish = AccountBrawler {
            name: "Polish".to_string(),
            id: 2,
            power_level: 11,
            owned_gadget: true,
            owned_star_power: true,
            owned_gears: 2,
            owned_hypercharge: true,
            buffies: BuffieState::new(2),
        };
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![polish, new_star.clone()],
        };
        let meta = MetaCatalog {
            ranked_season: Some(52),
            brawlers: vec![
                meta_brawler("NewStar", MetaTier::A, 0.80),
                meta_brawler("Polish", MetaTier::S, 1.00),
            ],
            maps: vec![],
        };

        let recs = rank_upgrades(&player, &meta, &ranked_config()).expect("valid ranked");
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].brawler_name, "NewStar");
        assert_eq!(recs[0].step, UpgradeStepKind::RankedReady);
        assert_eq!(recs[0].target_power, 11);
        let (coin, pp) = cost_to_ranked_ready(&new_star, true).expect("new star cost");
        assert_eq!(recs[0].coin_cost, coin);
        assert_eq!(recs[0].pp_cost, pp);
        assert!(
            recs[0]
                .reasons
                .iter()
                .any(|reason| reason == "Includes Hypercharge")
        );

        assert_eq!(recs[1].brawler_name, "Polish");
        assert_eq!(recs[1].step, UpgradeStepKind::Buffies);
        assert_eq!(recs[1].coin_cost, 1_000);
        assert_eq!(recs[1].pp_cost, 2_000);
        assert!(
            recs[1]
                .reasons
                .iter()
                .any(|reason| reason == "Already Ranked-ready — Buffie polish")
        );
        assert!(recs[0].roi_score > recs[1].roi_score);
    }

    #[test]
    fn ranked_readiness_summary_counts_distinct_p11_coverage() {
        let meta = MetaCatalog {
            ranked_season: Some(52),
            brawlers: vec![],
            maps: vec![
                MapModeMeta {
                    in_ranked: true,
                    map_name: "Gem A".to_string(),
                    mode: "gemGrab".to_string(),
                    picks: vec![
                        MapPickScore {
                            brawler_name: "P11A".to_string(),
                            score: 0.9,
                        },
                        MapPickScore {
                            brawler_name: "P11B".to_string(),
                            score: 0.8,
                        },
                        MapPickScore {
                            brawler_name: "Low".to_string(),
                            score: 0.7,
                        },
                    ],
                },
                MapModeMeta {
                    in_ranked: true,
                    map_name: "Gem B".to_string(),
                    mode: "gemGrab".to_string(),
                    picks: vec![MapPickScore {
                        brawler_name: "P11A".to_string(),
                        score: 0.9,
                    }],
                },
                MapModeMeta {
                    in_ranked: true,
                    map_name: "Bounty A".to_string(),
                    mode: "bounty".to_string(),
                    picks: vec![MapPickScore {
                        brawler_name: "P11B".to_string(),
                        score: 0.9,
                    }],
                },
                MapModeMeta {
                    in_ranked: true,
                    map_name: "Knockout A".to_string(),
                    mode: "knockout".to_string(),
                    picks: vec![MapPickScore {
                        brawler_name: "Low".to_string(),
                        score: 0.9,
                    }],
                },
                MapModeMeta {
                    in_ranked: false,
                    map_name: "Casual Heist".to_string(),
                    mode: "heist".to_string(),
                    picks: vec![MapPickScore {
                        brawler_name: "P11A".to_string(),
                        score: 0.9,
                    }],
                },
            ],
        };
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![
                AccountBrawler {
                    name: "P11A".to_string(),
                    id: 1,
                    power_level: 11,
                    owned_gadget: false,
                    owned_star_power: false,
                    owned_gears: 0,
                    owned_hypercharge: false,
                    buffies: BuffieState::default(),
                },
                AccountBrawler {
                    name: "P11B".to_string(),
                    id: 2,
                    power_level: 11,
                    owned_gadget: false,
                    owned_star_power: false,
                    owned_gears: 0,
                    owned_hypercharge: false,
                    buffies: BuffieState::default(),
                },
                AccountBrawler {
                    name: "P11Unused".to_string(),
                    id: 3,
                    power_level: 11,
                    owned_gadget: false,
                    owned_star_power: false,
                    owned_gears: 0,
                    owned_hypercharge: false,
                    buffies: BuffieState::default(),
                },
                AccountBrawler {
                    name: "Low".to_string(),
                    id: 4,
                    power_level: 10,
                    owned_gadget: false,
                    owned_star_power: false,
                    owned_gears: 0,
                    owned_hypercharge: false,
                    buffies: BuffieState::default(),
                },
            ],
        };

        let summary = ranked_readiness_summary(&player, &meta);
        assert_eq!(summary.p11_count, 3);
        assert_eq!(summary.diamond_target, 12);
        assert_eq!(summary.modes_covered, 2);
        assert_eq!(summary.total_ranked_modes, 3);
        assert_eq!(
            summary.mode_coverage,
            vec![
                ModeCoverage {
                    mode: "bounty".to_string(),
                    ready_p11_count: 1,
                    total_ranked_maps: 1,
                },
                ModeCoverage {
                    mode: "gemGrab".to_string(),
                    ready_p11_count: 2,
                    total_ranked_maps: 2,
                },
                ModeCoverage {
                    mode: "knockout".to_string(),
                    ready_p11_count: 0,
                    total_ranked_maps: 1,
                },
            ]
        );

        let fallback_meta = MetaCatalog {
            ranked_season: None,
            brawlers: vec![],
            maps: meta
                .maps
                .iter()
                .cloned()
                .map(|mut map| {
                    map.in_ranked = false;
                    map
                })
                .collect(),
        };
        let fallback = ranked_readiness_summary(&player, &fallback_meta);
        assert_eq!(fallback.total_ranked_modes, 4);
        assert_eq!(
            fallback
                .mode_coverage
                .iter()
                .map(|m| m.total_ranked_maps)
                .sum::<usize>(),
            5
        );
    }

    #[derive(Debug)]
    enum LegacyConfigValue {
        F64(f64),
        Bool(bool),
    }

    impl<'de> serde::de::IntoDeserializer<'de, serde::de::value::Error> for LegacyConfigValue {
        type Deserializer = LegacyConfigValue;

        fn into_deserializer(self) -> Self {
            self
        }
    }

    impl<'de> serde::de::Deserializer<'de> for LegacyConfigValue {
        type Error = serde::de::value::Error;

        fn deserialize_any<V>(self, visitor: V) -> Result<V::Value, Self::Error>
        where
            V: serde::de::Visitor<'de>,
        {
            match self {
                Self::F64(value) => visitor.visit_f64(value),
                Self::Bool(value) => visitor.visit_bool(value),
            }
        }

        serde::forward_to_deserialize_any! {
            bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
            bytes byte_buf option unit unit_struct newtype_struct seq tuple
            tuple_struct map struct identifier ignored_any enum
        }
    }

    #[test]
    fn legacy_upgrade_config_without_strategy_defaults_to_resource_efficiency() {
        use serde::Deserialize;

        let entries = vec![
            ("coin_weight", LegacyConfigValue::F64(1.0)),
            ("pp_weight", LegacyConfigValue::F64(2.0)),
            ("include_buffies", LegacyConfigValue::Bool(true)),
        ];
        let deserializer = serde::de::value::MapDeserializer::<_, serde::de::value::Error>::new(
            entries.into_iter(),
        );
        let config = UpgradeConfig::deserialize(deserializer)
            .expect("deserialize legacy config without strategy");
        assert_eq!(config.strategy, UpgradeStrategy::ResourceEfficiency);
        assert_eq!(config.coin_weight, 1.0);
        assert_eq!(config.pp_weight, 2.0);
        assert!(config.include_buffies);
        assert!(config.include_unrated);
        assert_eq!(config.unrated_score, 0.5);
    }

    #[test]
    fn ranked_readiness_summary_matches_season_52_24_map_shape() {
        let modes = [
            "gemGrab",
            "brawlBall",
            "heist",
            "bounty",
            "hotZone",
            "knockout",
        ];
        let mut maps = Vec::new();
        for mode in modes {
            for index in 0..4 {
                let mut picks = vec![MapPickScore {
                    brawler_name: "Low".to_string(),
                    score: 0.5,
                }];
                if index < 2 {
                    picks.push(MapPickScore {
                        brawler_name: "Anchor".to_string(),
                        score: 0.9,
                    });
                }
                maps.push(MapModeMeta {
                    in_ranked: true,
                    map_name: format!("{mode}-{index}"),
                    mode: mode.to_string(),
                    picks,
                });
            }
        }
        maps.push(MapModeMeta {
            in_ranked: false,
            map_name: "Goldarm Gulch".to_string(),
            mode: "knockout".to_string(),
            picks: vec![MapPickScore {
                brawler_name: "Anchor".to_string(),
                score: 0.9,
            }],
        });
        let meta = MetaCatalog {
            ranked_season: Some(52),
            brawlers: vec![],
            maps,
        };
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![
                AccountBrawler {
                    name: "Anchor".to_string(),
                    id: 1,
                    power_level: 11,
                    owned_gadget: false,
                    owned_star_power: false,
                    owned_gears: 0,
                    owned_hypercharge: false,
                    buffies: BuffieState::default(),
                },
                AccountBrawler {
                    name: "Low".to_string(),
                    id: 2,
                    power_level: 10,
                    owned_gadget: false,
                    owned_star_power: false,
                    owned_gears: 0,
                    owned_hypercharge: false,
                    buffies: BuffieState::default(),
                },
            ],
        };

        let summary = ranked_readiness_summary(&player, &meta);
        assert_eq!(summary.p11_count, 1);
        assert_eq!(summary.diamond_target, 12);
        assert_eq!(summary.modes_covered, 6);
        assert_eq!(summary.total_ranked_modes, 6);
        assert_eq!(summary.mode_coverage.len(), 6);
        assert!(
            summary
                .mode_coverage
                .iter()
                .all(|coverage| coverage.ready_p11_count == 1 && coverage.total_ranked_maps == 4)
        );
        assert_eq!(
            summary
                .mode_coverage
                .iter()
                .map(|coverage| coverage.total_ranked_maps)
                .sum::<usize>(),
            24
        );
    }
}
