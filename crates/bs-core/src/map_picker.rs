use std::collections::{BTreeMap, HashMap};

use crate::costs::{MAX_BUFFIES, MAX_GEARS};
use crate::error::CoreError;
use crate::model::{
    AccountBrawler, AccountPick, BrawlerMeta, MapModeMeta, MapPickScore, MapPool,
    MapRecommendation, MetaCatalog, MetaTier, ModePickSummary, ModeRankedSummary, PlayerProfile,
    UnderleveledWarning,
};
use crate::upgrade::{is_maxed, validate_meta_catalog};

/// Readiness multiplier in `(0.0, 1.0]` reflecting power level and owned kit.
pub fn readiness_multiplier(brawler: &AccountBrawler) -> f64 {
    let power = brawler.power_level.clamp(1, 11);
    let power_component = 0.40 + 0.40 * f64::from(power - 1) / 10.0;
    let gadget_component = if brawler.owned_gadget { 0.04 } else { 0.0 };
    let star_power_component = if brawler.owned_star_power { 0.05 } else { 0.0 };
    let gears_component =
        f64::from(brawler.owned_gears.min(MAX_GEARS)) / f64::from(MAX_GEARS) * 0.04;
    let hypercharge_component = if brawler.owned_hypercharge { 0.04 } else { 0.0 };
    let buffies_component =
        f64::from(brawler.buffies.owned_count().min(MAX_BUFFIES)) / f64::from(MAX_BUFFIES) * 0.03;

    let total = power_component
        + gadget_component
        + star_power_component
        + gears_component
        + hypercharge_component
        + buffies_component;

    total.clamp(0.001, 1.0)
}

/// Strict Ranked readiness: Power 11 is required, then the normal kit scaling applies.
pub fn ranked_readiness_multiplier(brawler: &AccountBrawler) -> f64 {
    if brawler.power_level < 11 {
        0.0
    } else {
        readiness_multiplier(brawler)
    }
}

/// Derive a personal effective tier from an account fit score.
pub fn tier_from_account_fit(account_fit: f64) -> MetaTier {
    if account_fit >= 0.80 {
        MetaTier::S
    } else if account_fit >= 0.70 {
        MetaTier::A
    } else if account_fit >= 0.58 {
        MetaTier::B
    } else if account_fit >= 0.45 {
        MetaTier::C
    } else {
        MetaTier::D
    }
}

fn ensure_finite(value: f64, context: &str) -> Result<(), CoreError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(CoreError::NonFiniteScore(format!(
            "{context} is not finite: {value}"
        )))
    }
}

/// Recommend top ready-now owned picks for every map/mode, plus an upgrade target.
pub fn recommend_by_map_mode(
    player: &PlayerProfile,
    meta: &MetaCatalog,
    top_n: usize,
) -> Result<Vec<MapRecommendation>, CoreError> {
    recommend_by_map_mode_with_pool(player, meta, None, top_n, MapPool::All)
}

/// Recommend top ready-now owned picks for a map pool (All or Ranked).
pub fn recommend_by_map_mode_with_pool(
    player: &PlayerProfile,
    meta: &MetaCatalog,
    mode_filter: Option<&str>,
    top_n: usize,
    pool: MapPool,
) -> Result<Vec<MapRecommendation>, CoreError> {
    validate_meta_catalog(meta)?;

    let mode_filter = mode_filter.map(str::trim).filter(|mode| !mode.is_empty());

    let mut owned_by_name: HashMap<&str, &AccountBrawler> = HashMap::new();
    for brawler in &player.brawlers {
        owned_by_name
            .entry(brawler.name.as_str())
            .or_insert(brawler);
    }

    let meta_by_name: HashMap<&str, &BrawlerMeta> = meta
        .brawlers
        .iter()
        .map(|brawler| (brawler.name.as_str(), brawler))
        .collect();

    let filtered_maps: Vec<&MapModeMeta> = meta
        .maps
        .iter()
        .filter(|map| pool != MapPool::Ranked || map.in_ranked)
        .filter(|map| mode_filter.is_none_or(|mode| map.mode.eq_ignore_ascii_case(mode)))
        .collect();

    let mut recommendations = Vec::with_capacity(filtered_maps.len());

    for map in filtered_maps {
        let mut ready: Vec<AccountPick> = Vec::new();

        for pick in &map.picks {
            let Some(brawler) = owned_by_name.get(pick.brawler_name.as_str()) else {
                continue;
            };
            let readiness = match pool {
                MapPool::All => readiness_multiplier(brawler),
                MapPool::Ranked => ranked_readiness_multiplier(brawler),
            };
            if pool == MapPool::Ranked && readiness == 0.0 {
                continue;
            }
            let account_fit = pick.score * readiness;
            ensure_finite(
                account_fit,
                &format!(
                    "map '{}' pick '{}' account_fit",
                    map.map_name, pick.brawler_name
                ),
            )?;
            ready.push(AccountPick {
                brawler_name: pick.brawler_name.clone(),
                brawler_id: brawler.id,
                power_level: brawler.power_level,
                fit_score: pick.score,
                readiness,
                account_fit,
                my_tier: tier_from_account_fit(account_fit),
            });
        }

        ready.sort_by(|a, b| {
            b.account_fit
                .total_cmp(&a.account_fit)
                .then_with(|| b.power_level.cmp(&a.power_level))
                .then_with(|| a.brawler_name.cmp(&b.brawler_name))
        });

        let current_best_account_fit = ready.first().map_or(0.0, |pick| pick.account_fit);
        let ready_is_empty = ready.is_empty();

        let upgrade_target = ready.first().and_then(|best_ready| {
            let mut targets: Vec<AccountPick> = map
                .picks
                .iter()
                .filter_map(|pick| {
                    let brawler = owned_by_name.get(pick.brawler_name.as_str())?;
                    if is_maxed(brawler) || pick.score <= best_ready.account_fit {
                        return None;
                    }
                    Some(AccountPick {
                        brawler_name: pick.brawler_name.clone(),
                        brawler_id: brawler.id,
                        power_level: brawler.power_level,
                        fit_score: pick.score,
                        readiness: 1.0,
                        account_fit: pick.score,
                        my_tier: tier_from_account_fit(pick.score),
                    })
                })
                .collect();

            targets.sort_by(|a, b| {
                b.fit_score
                    .total_cmp(&a.fit_score)
                    .then_with(|| b.power_level.cmp(&a.power_level))
                    .then_with(|| a.brawler_name.cmp(&b.brawler_name))
            });
            targets.into_iter().next()
        });

        let mut warnings: Vec<UnderleveledWarning> = Vec::new();
        for pick in &map.picks {
            let Some(brawler) = owned_by_name.get(pick.brawler_name.as_str()) else {
                continue;
            };
            let raw_readiness = readiness_multiplier(brawler);
            let is_underleveled = match pool {
                MapPool::All => raw_readiness < 0.90,
                MapPool::Ranked => brawler.power_level < 11,
            };
            if !is_underleveled {
                continue;
            }

            let ranked_ineligible = pool == MapPool::Ranked && brawler.power_level < 11;
            let current_readiness = match pool {
                MapPool::All => raw_readiness,
                MapPool::Ranked => ranked_readiness_multiplier(brawler),
            };
            let current_account_fit = pick.score * current_readiness;
            let potential_account_fit = pick.score;
            let beats_current_best_by = potential_account_fit - current_best_account_fit;

            ensure_finite(
                current_account_fit,
                &format!(
                    "map '{}' warning '{}' current_account_fit",
                    map.map_name, pick.brawler_name
                ),
            )?;
            ensure_finite(
                potential_account_fit,
                &format!(
                    "map '{}' warning '{}' potential_account_fit",
                    map.map_name, pick.brawler_name
                ),
            )?;
            ensure_finite(
                beats_current_best_by,
                &format!(
                    "map '{}' warning '{}' beats_current_best_by",
                    map.map_name, pick.brawler_name
                ),
            )?;

            let beats_threshold = pick.score > current_best_account_fit + 0.05;
            let unlocks_empty_ranked =
                pool == MapPool::Ranked && ready_is_empty && pick.score >= 0.75;
            if !beats_threshold && !unlocks_empty_ranked {
                continue;
            }

            let meta_tier = meta_by_name
                .get(pick.brawler_name.as_str())
                .map_or(MetaTier::default(), |brawler| brawler.tier);
            let message = if ranked_ineligible {
                format!(
                    "{} is top meta on {} ({:.0}% fit) but Power {} — upgrade to Power 11 to unlock for Ranked.",
                    pick.brawler_name,
                    map.map_name,
                    pick.score * 100.0,
                    brawler.power_level
                )
            } else {
                format!(
                    "{} is top meta on {} ({:.0}% fit) at Power {} — upgrading beats your current best pick.",
                    pick.brawler_name,
                    map.map_name,
                    pick.score * 100.0,
                    brawler.power_level
                )
            };

            warnings.push(UnderleveledWarning {
                brawler_name: pick.brawler_name.clone(),
                meta_tier,
                map_fit_score: pick.score,
                current_power: brawler.power_level,
                current_account_fit,
                potential_account_fit,
                beats_current_best_by,
                ranked_ineligible,
                message,
            });
        }

        warnings.sort_by(|a, b| {
            b.potential_account_fit
                .total_cmp(&a.potential_account_fit)
                .then_with(|| b.beats_current_best_by.total_cmp(&a.beats_current_best_by))
                .then_with(|| a.brawler_name.cmp(&b.brawler_name))
        });
        warnings.truncate(2);

        let mut unowned_top_picks: Vec<MapPickScore> = map
            .picks
            .iter()
            .filter(|pick| !owned_by_name.contains_key(pick.brawler_name.as_str()))
            .cloned()
            .collect();
        for pick in &unowned_top_picks {
            ensure_finite(
                pick.score,
                &format!(
                    "map '{}' unowned pick '{}' fit_score",
                    map.map_name, pick.brawler_name
                ),
            )?;
        }
        unowned_top_picks.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.brawler_name.cmp(&b.brawler_name))
        });
        unowned_top_picks.truncate(3);

        ready.truncate(top_n);

        recommendations.push(MapRecommendation {
            map_name: map.map_name.clone(),
            mode: map.mode.clone(),
            in_ranked: map.in_ranked,
            picks: ready,
            upgrade_target,
            underleveled_warnings: warnings,
            unowned_top_picks,
        });
    }

    Ok(recommendations)
}

/// Aggregate top meta picks per mode for the selected map pool.
pub fn summarize_modes(
    player: &PlayerProfile,
    meta: &MetaCatalog,
    pool: MapPool,
    top_per_mode: usize,
) -> Result<Vec<ModeRankedSummary>, CoreError> {
    validate_meta_catalog(meta)?;

    let mut owned_by_name: HashMap<&str, &AccountBrawler> = HashMap::new();
    for brawler in &player.brawlers {
        owned_by_name
            .entry(brawler.name.as_str())
            .or_insert(brawler);
    }

    let meta_by_name: HashMap<&str, &BrawlerMeta> = meta
        .brawlers
        .iter()
        .map(|brawler| (brawler.name.as_str(), brawler))
        .collect();

    let mut maps_by_mode: BTreeMap<&str, Vec<&MapModeMeta>> = BTreeMap::new();
    for map in &meta.maps {
        if pool == MapPool::Ranked && !map.in_ranked {
            continue;
        }
        maps_by_mode.entry(map.mode.as_str()).or_default().push(map);
    }

    let mut summaries = Vec::with_capacity(maps_by_mode.len());

    for (mode, maps) in maps_by_mode {
        let mode_map_count = maps.len();
        let mut aggregates: BTreeMap<&str, (usize, f64)> = BTreeMap::new();
        for map in &maps {
            for pick in &map.picks {
                let entry = aggregates
                    .entry(pick.brawler_name.as_str())
                    .or_insert((0, 0.0));
                entry.0 += 1;
                entry.1 += pick.score;
                ensure_finite(
                    entry.1,
                    &format!("mode '{}' brawler '{}' fit sum", mode, pick.brawler_name),
                )?;
            }
        }

        let mut picks = Vec::with_capacity(aggregates.len());
        for (brawler_name, (map_count, sum_fit)) in aggregates {
            if map_count == 0 || mode_map_count == 0 {
                continue;
            }
            let average_fit = sum_fit / map_count as f64;
            let mode_score = sum_fit / mode_map_count as f64;
            ensure_finite(
                average_fit,
                &format!("mode '{mode}' brawler '{brawler_name}' average_fit"),
            )?;
            ensure_finite(
                mode_score,
                &format!("mode '{mode}' brawler '{brawler_name}' mode_score"),
            )?;

            let meta_tier = meta_by_name.get(brawler_name).map(|brawler| brawler.tier);
            let owned_power = owned_by_name
                .get(brawler_name)
                .map(|brawler| brawler.power_level);
            let ranked_ready = owned_power == Some(11);

            picks.push(ModePickSummary {
                brawler_name: brawler_name.to_string(),
                meta_tier,
                average_fit,
                mode_score,
                map_count,
                owned_power,
                ranked_ready,
            });
        }

        picks.sort_by(|a, b| {
            b.mode_score
                .total_cmp(&a.mode_score)
                .then_with(|| b.average_fit.total_cmp(&a.average_fit))
                .then_with(|| a.brawler_name.cmp(&b.brawler_name))
        });
        picks.truncate(top_per_mode);

        summaries.push(ModeRankedSummary {
            mode: mode.to_string(),
            map_count: mode_map_count,
            top_picks: picks,
        });
    }

    Ok(summaries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BrawlerMeta, BuffieState, MapModeMeta, MapPickScore, MetaTier};

    fn maxed_brawler(name: &str) -> AccountBrawler {
        AccountBrawler {
            name: name.to_string(),
            id: 101,
            power_level: 11,
            owned_gadget: true,
            owned_star_power: true,
            owned_gears: 2,
            owned_hypercharge: true,
            buffies: BuffieState::new(3),
        }
    }

    fn underleveled_brawler(name: &str) -> AccountBrawler {
        AccountBrawler {
            name: name.to_string(),
            id: 202,
            power_level: 1,
            owned_gadget: false,
            owned_star_power: false,
            owned_gears: 0,
            owned_hypercharge: false,
            buffies: BuffieState::default(),
        }
    }

    fn catalog() -> MetaCatalog {
        MetaCatalog {
            ranked_season: None,
            brawlers: vec![
                BrawlerMeta {
                    name: "Ace".to_string(),
                    tier: MetaTier::A,
                    score: 0.8,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Sniper".to_string(),
                    tier: MetaTier::S,
                    score: 1.0,
                    rated: true,
                },
            ],
            maps: vec![MapModeMeta {
                in_ranked: false,
                map_name: "Gem Fort".to_string(),
                mode: "Gem Grab".to_string(),
                picks: vec![
                    MapPickScore {
                        brawler_name: "Ace".to_string(),
                        score: 0.75,
                    },
                    MapPickScore {
                        brawler_name: "Sniper".to_string(),
                        score: 0.95,
                    },
                ],
            }],
        }
    }

    #[test]
    fn readiness_is_strictly_bounded() {
        let low = readiness_multiplier(&underleveled_brawler("Low"));
        let high = readiness_multiplier(&maxed_brawler("High"));
        assert!(low > 0.0);
        assert!(low < 1.0);
        assert!((high - 1.0).abs() < 1e-12);
    }

    #[test]
    fn maxed_a_tier_beats_underleveled_s_tier_and_flags_upgrade_target() {
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![maxed_brawler("Ace"), underleveled_brawler("Sniper")],
        };

        let recs = recommend_by_map_mode(&player, &catalog(), 1).expect("valid");
        assert_eq!(recs.len(), 1);
        let rec = &recs[0];
        assert_eq!(rec.map_name, "Gem Fort");
        assert_eq!(rec.mode, "Gem Grab");
        assert_eq!(rec.picks.len(), 1);
        assert_eq!(rec.picks[0].brawler_name, "Ace");
        assert_eq!(rec.picks[0].brawler_id, 101);
        assert!((rec.picks[0].account_fit - 0.75).abs() < 1e-12);

        let target = rec.upgrade_target.as_ref().expect("upgrade target");
        assert_eq!(target.brawler_name, "Sniper");
        assert_eq!(target.brawler_id, 202);
        assert_eq!(target.power_level, 1);
        assert_eq!(target.fit_score, 0.95);
        assert_eq!(target.readiness, 1.0);
        assert_eq!(target.account_fit, 0.95);
    }

    #[test]
    fn ready_picks_sort_by_account_fit_desc() {
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![maxed_brawler("Ace"), underleveled_brawler("Sniper")],
        };

        let recs = recommend_by_map_mode(&player, &catalog(), 2).expect("valid");
        let names: Vec<&str> = recs[0]
            .picks
            .iter()
            .map(|pick| pick.brawler_name.as_str())
            .collect();
        assert_eq!(names, vec!["Ace", "Sniper"]);
        assert!(recs[0].picks[0].account_fit > recs[0].picks[1].account_fit);
    }

    #[test]
    fn empty_and_partial_rosters_are_handled_cleanly() {
        let meta = catalog();

        let empty_player = PlayerProfile::default();
        let recs = recommend_by_map_mode(&empty_player, &meta, 3).expect("valid");
        assert_eq!(recs.len(), 1);
        assert!(recs[0].picks.is_empty());
        assert!(recs[0].upgrade_target.is_none());

        let partial_player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![underleveled_brawler("Unlisted")],
        };
        let recs = recommend_by_map_mode(&partial_player, &meta, 3).expect("valid");
        assert!(recs[0].picks.is_empty());
        assert!(recs[0].upgrade_target.is_none());

        let one_owned = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![maxed_brawler("Ace")],
        };
        let recs = recommend_by_map_mode(&one_owned, &meta, 0).expect("valid");
        assert!(recs[0].picks.is_empty());
        assert!(recs[0].upgrade_target.is_none());

        let no_maps = MetaCatalog {
            ranked_season: None,
            brawlers: meta.brawlers.clone(),
            maps: vec![],
        };
        let recs = recommend_by_map_mode(&one_owned, &no_maps, 3).expect("valid");
        assert!(recs.is_empty());
    }

    #[test]
    fn rejects_non_finite_meta_scores() {
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![maxed_brawler("Ace")],
        };

        let nan_brawler = MetaCatalog {
            ranked_season: None,
            brawlers: vec![BrawlerMeta {
                name: "Ace".to_string(),
                tier: MetaTier::A,
                score: f64::NAN,
                rated: true,
            }],
            maps: vec![],
        };
        assert!(matches!(
            recommend_by_map_mode(&player, &nan_brawler, 1),
            Err(CoreError::NonFiniteScore(_))
        ));

        let inf_pick = MetaCatalog {
            ranked_season: None,
            brawlers: vec![BrawlerMeta {
                name: "Ace".to_string(),
                tier: MetaTier::A,
                score: 0.5,
                rated: true,
            }],
            maps: vec![MapModeMeta {
                in_ranked: false,
                map_name: "Map".to_string(),
                mode: "Mode".to_string(),
                picks: vec![MapPickScore {
                    brawler_name: "Ace".to_string(),
                    score: f64::INFINITY,
                }],
            }],
        };
        assert!(matches!(
            recommend_by_map_mode(&player, &inf_pick, 1),
            Err(CoreError::NonFiniteScore(_))
        ));
    }

    #[test]
    fn upgrade_target_must_beat_top_ready_pick() {
        let mut meta = catalog();
        meta.maps[0].picks[1].score = 0.70;
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![maxed_brawler("Ace"), underleveled_brawler("Sniper")],
        };

        let recs = recommend_by_map_mode(&player, &meta, 2).expect("valid");
        assert_eq!(recs[0].picks[0].brawler_name, "Ace");
        assert!(recs[0].upgrade_target.is_none());
    }

    #[test]
    fn tier_from_account_fit_boundaries() {
        assert_eq!(tier_from_account_fit(1.0), MetaTier::S);
        assert_eq!(tier_from_account_fit(0.80), MetaTier::S);
        assert_eq!(tier_from_account_fit(0.7999), MetaTier::A);
        assert_eq!(tier_from_account_fit(0.70), MetaTier::A);
        assert_eq!(tier_from_account_fit(0.6999), MetaTier::B);
        assert_eq!(tier_from_account_fit(0.58), MetaTier::B);
        assert_eq!(tier_from_account_fit(0.5799), MetaTier::C);
        assert_eq!(tier_from_account_fit(0.45), MetaTier::C);
        assert_eq!(tier_from_account_fit(0.4499), MetaTier::D);
        assert_eq!(tier_from_account_fit(0.0), MetaTier::D);
    }

    #[test]
    fn ranked_readiness_requires_power_11() {
        let p10 = AccountBrawler {
            power_level: 10,
            ..maxed_brawler("P10")
        };
        let p11_partial = AccountBrawler {
            name: "P11Partial".to_string(),
            id: 44,
            power_level: 11,
            owned_gadget: false,
            owned_star_power: false,
            owned_gears: 0,
            owned_hypercharge: false,
            buffies: BuffieState::default(),
        };
        let p11_full = maxed_brawler("P11Full");

        assert_eq!(
            ranked_readiness_multiplier(&underleveled_brawler("P1")),
            0.0
        );
        assert_eq!(ranked_readiness_multiplier(&p10), 0.0);
        assert_eq!(
            ranked_readiness_multiplier(&p11_partial),
            readiness_multiplier(&p11_partial)
        );
        assert!((ranked_readiness_multiplier(&p11_full) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn p11_b_tier_outranks_low_power_s_tier_and_flags_warning() {
        let meta = MetaCatalog {
            ranked_season: None,
            brawlers: vec![
                BrawlerMeta {
                    name: "Bulwark".to_string(),
                    tier: MetaTier::B,
                    score: 0.60,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Sniper".to_string(),
                    tier: MetaTier::S,
                    score: 1.00,
                    rated: true,
                },
            ],
            maps: vec![MapModeMeta {
                in_ranked: true,
                map_name: "Center Stage".to_string(),
                mode: "brawlBall".to_string(),
                picks: vec![
                    MapPickScore {
                        brawler_name: "Sniper".to_string(),
                        score: 0.95,
                    },
                    MapPickScore {
                        brawler_name: "Bulwark".to_string(),
                        score: 0.80,
                    },
                ],
            }],
        };
        let sniper = AccountBrawler {
            power_level: 2,
            ..underleveled_brawler("Sniper")
        };
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![maxed_brawler("Bulwark"), sniper],
        };

        let recs = recommend_by_map_mode(&player, &meta, 2).expect("valid all-pool recs");
        let rec = &recs[0];
        assert_eq!(rec.picks[0].brawler_name, "Bulwark");
        assert!((rec.picks[0].account_fit - 0.80).abs() < 1e-12);
        assert_eq!(rec.picks[0].my_tier, MetaTier::S);
        assert_eq!(rec.picks[1].brawler_name, "Sniper");
        assert_eq!(
            rec.picks[1].my_tier,
            tier_from_account_fit(rec.picks[1].account_fit)
        );

        assert_eq!(rec.underleveled_warnings.len(), 1);
        let warning = &rec.underleveled_warnings[0];
        assert_eq!(warning.brawler_name, "Sniper");
        assert_eq!(warning.meta_tier, MetaTier::S);
        assert_eq!(warning.map_fit_score, 0.95);
        assert_eq!(warning.current_power, 2);
        assert!(!warning.ranked_ineligible);
        assert!((warning.current_account_fit - 0.95 * 0.44).abs() < 1e-12);
        assert_eq!(warning.potential_account_fit, 0.95);
        assert!((warning.beats_current_best_by - 0.15).abs() < 1e-12);
        assert!(warning.message.contains("Sniper"));
        assert!(warning.message.contains("Power 2"));
        assert!(
            warning
                .message
                .contains("upgrading beats your current best pick")
        );
    }

    #[test]
    fn ranked_pool_filters_maps_excludes_below_power_11_and_marks_ineligible() {
        let meta = MetaCatalog {
            ranked_season: Some(52),
            brawlers: vec![
                BrawlerMeta {
                    name: "Staple".to_string(),
                    tier: MetaTier::A,
                    score: 0.80,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Almost".to_string(),
                    tier: MetaTier::S,
                    score: 1.00,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Low".to_string(),
                    tier: MetaTier::B,
                    score: 0.60,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Casual".to_string(),
                    tier: MetaTier::A,
                    score: 0.80,
                    rated: true,
                },
            ],
            maps: vec![
                MapModeMeta {
                    in_ranked: true,
                    map_name: "Ranked Map".to_string(),
                    mode: "gemGrab".to_string(),
                    picks: vec![
                        MapPickScore {
                            brawler_name: "Staple".to_string(),
                            score: 0.80,
                        },
                        MapPickScore {
                            brawler_name: "Almost".to_string(),
                            score: 0.90,
                        },
                        MapPickScore {
                            brawler_name: "Low".to_string(),
                            score: 0.78,
                        },
                    ],
                },
                MapModeMeta {
                    in_ranked: false,
                    map_name: "Casual Map".to_string(),
                    mode: "gemGrab".to_string(),
                    picks: vec![MapPickScore {
                        brawler_name: "Casual".to_string(),
                        score: 0.99,
                    }],
                },
            ],
        };
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![
                maxed_brawler("Staple"),
                AccountBrawler {
                    power_level: 10,
                    ..maxed_brawler("Almost")
                },
                AccountBrawler {
                    power_level: 9,
                    ..maxed_brawler("Low")
                },
                maxed_brawler("Casual"),
            ],
        };

        let recs = recommend_by_map_mode_with_pool(&player, &meta, None, 3, MapPool::Ranked)
            .expect("valid ranked recommendations");
        assert_eq!(recs.len(), 1);
        let rec = &recs[0];
        assert_eq!(rec.map_name, "Ranked Map");
        assert!(rec.in_ranked);
        assert_eq!(rec.picks.len(), 1);
        assert_eq!(rec.picks[0].brawler_name, "Staple");
        assert!((rec.picks[0].account_fit - 0.80).abs() < 1e-12);
        assert_eq!(rec.underleveled_warnings.len(), 1);
        let warning = &rec.underleveled_warnings[0];
        assert_eq!(warning.brawler_name, "Almost");
        assert!(warning.ranked_ineligible);
        assert_eq!(warning.current_power, 10);
        assert_eq!(warning.current_account_fit, 0.0);
        assert_eq!(warning.potential_account_fit, 0.90);
        assert!((warning.beats_current_best_by - 0.10).abs() < 1e-12);
        assert!(
            warning
                .message
                .contains("upgrade to Power 11 to unlock for Ranked")
        );

        let all_recs = recommend_by_map_mode_with_pool(&player, &meta, None, 3, MapPool::All)
            .expect("valid all-pool recommendations");
        assert_eq!(all_recs.len(), 2);
        assert!(all_recs.iter().any(|rec| rec.map_name == "Casual Map"));

        let filtered =
            recommend_by_map_mode_with_pool(&player, &meta, Some("GEMGRAB"), 3, MapPool::Ranked)
                .expect("valid mode-filtered recommendations");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].map_name, "Ranked Map");
    }

    #[test]
    fn ranked_zero_ready_picks_warns_high_fit_ineligible_brawler() {
        let meta = MetaCatalog {
            ranked_season: Some(52),
            brawlers: vec![BrawlerMeta {
                name: "Almost".to_string(),
                tier: MetaTier::S,
                score: 1.00,
                rated: true,
            }],
            maps: vec![MapModeMeta {
                in_ranked: true,
                map_name: "Ranked Map".to_string(),
                mode: "gemGrab".to_string(),
                picks: vec![MapPickScore {
                    brawler_name: "Almost".to_string(),
                    score: 0.82,
                }],
            }],
        };
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![AccountBrawler {
                power_level: 10,
                ..maxed_brawler("Almost")
            }],
        };

        let recs = recommend_by_map_mode_with_pool(&player, &meta, None, 3, MapPool::Ranked)
            .expect("valid ranked recommendations");
        assert_eq!(recs.len(), 1);
        assert!(recs[0].picks.is_empty());
        assert!(recs[0].upgrade_target.is_none());
        assert_eq!(recs[0].underleveled_warnings.len(), 1);
        let warning = &recs[0].underleveled_warnings[0];
        assert_eq!(warning.brawler_name, "Almost");
        assert!(warning.ranked_ineligible);
        assert_eq!(warning.current_account_fit, 0.0);
        assert_eq!(warning.potential_account_fit, 0.82);
        assert!((warning.beats_current_best_by - 0.82).abs() < 1e-12);
        assert!(warning.message.contains("unlock for Ranked"));
    }

    #[test]
    fn unowned_top_picks_are_reported_separately_from_warnings() {
        let meta = MetaCatalog {
            ranked_season: Some(52),
            brawlers: vec![
                BrawlerMeta {
                    name: "Anchor".to_string(),
                    tier: MetaTier::A,
                    score: 0.80,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Sniper".to_string(),
                    tier: MetaTier::S,
                    score: 1.00,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Zed".to_string(),
                    tier: MetaTier::A,
                    score: 0.80,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Amy".to_string(),
                    tier: MetaTier::A,
                    score: 0.80,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Bea".to_string(),
                    tier: MetaTier::B,
                    score: 0.60,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Cara".to_string(),
                    tier: MetaTier::C,
                    score: 0.40,
                    rated: true,
                },
            ],
            maps: vec![MapModeMeta {
                in_ranked: true,
                map_name: "Ranked Map".to_string(),
                mode: "bounty".to_string(),
                picks: vec![
                    MapPickScore {
                        brawler_name: "Sniper".to_string(),
                        score: 0.86,
                    },
                    MapPickScore {
                        brawler_name: "Zed".to_string(),
                        score: 0.92,
                    },
                    MapPickScore {
                        brawler_name: "Amy".to_string(),
                        score: 0.92,
                    },
                    MapPickScore {
                        brawler_name: "Bea".to_string(),
                        score: 0.84,
                    },
                    MapPickScore {
                        brawler_name: "Cara".to_string(),
                        score: 0.70,
                    },
                    MapPickScore {
                        brawler_name: "Anchor".to_string(),
                        score: 0.70,
                    },
                ],
            }],
        };
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![
                maxed_brawler("Anchor"),
                AccountBrawler {
                    power_level: 2,
                    ..underleveled_brawler("Sniper")
                },
            ],
        };

        let recs = recommend_by_map_mode_with_pool(&player, &meta, None, 3, MapPool::Ranked)
            .expect("valid ranked recommendations");
        let rec = &recs[0];
        assert_eq!(rec.picks.len(), 1);
        assert_eq!(rec.picks[0].brawler_name, "Anchor");

        let unowned: Vec<&str> = rec
            .unowned_top_picks
            .iter()
            .map(|pick| pick.brawler_name.as_str())
            .collect();
        assert_eq!(unowned, vec!["Amy", "Zed", "Bea"]);
        assert!(
            rec.unowned_top_picks
                .iter()
                .all(|pick| pick.brawler_name != "Sniper")
        );

        let warning_names: Vec<&str> = rec
            .underleveled_warnings
            .iter()
            .map(|warning| warning.brawler_name.as_str())
            .collect();
        assert_eq!(warning_names, vec!["Sniper"]);
        assert!(
            rec.underleveled_warnings
                .iter()
                .all(|warning| !unowned.contains(&warning.brawler_name.as_str()))
        );
    }

    #[test]
    fn underleveled_warnings_sort_and_cap_at_two() {
        let meta = MetaCatalog {
            ranked_season: Some(52),
            brawlers: vec![
                BrawlerMeta {
                    name: "High".to_string(),
                    tier: MetaTier::S,
                    score: 1.00,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Beta".to_string(),
                    tier: MetaTier::A,
                    score: 0.80,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Alpha".to_string(),
                    tier: MetaTier::A,
                    score: 0.80,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Low".to_string(),
                    tier: MetaTier::D,
                    score: 0.20,
                    rated: true,
                },
            ],
            maps: vec![MapModeMeta {
                in_ranked: true,
                map_name: "Ranked Map".to_string(),
                mode: "gemGrab".to_string(),
                picks: vec![
                    MapPickScore {
                        brawler_name: "High".to_string(),
                        score: 0.95,
                    },
                    MapPickScore {
                        brawler_name: "Beta".to_string(),
                        score: 0.90,
                    },
                    MapPickScore {
                        brawler_name: "Alpha".to_string(),
                        score: 0.90,
                    },
                    MapPickScore {
                        brawler_name: "Low".to_string(),
                        score: 0.70,
                    },
                ],
            }],
        };
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![
                AccountBrawler {
                    power_level: 10,
                    ..maxed_brawler("High")
                },
                AccountBrawler {
                    power_level: 10,
                    ..maxed_brawler("Beta")
                },
                AccountBrawler {
                    power_level: 10,
                    ..maxed_brawler("Alpha")
                },
                AccountBrawler {
                    power_level: 10,
                    ..maxed_brawler("Low")
                },
            ],
        };

        let recs = recommend_by_map_mode_with_pool(&player, &meta, None, 3, MapPool::Ranked)
            .expect("valid ranked recommendations");
        let warning_names: Vec<&str> = recs[0]
            .underleveled_warnings
            .iter()
            .map(|warning| warning.brawler_name.as_str())
            .collect();
        assert_eq!(warning_names, vec!["High", "Alpha"]);
    }

    #[test]
    fn summarize_modes_ranks_multi_map_staple_above_specialist() {
        let meta = MetaCatalog {
            ranked_season: Some(52),
            brawlers: vec![
                BrawlerMeta {
                    name: "Staple".to_string(),
                    tier: MetaTier::A,
                    score: 0.80,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Specialist".to_string(),
                    tier: MetaTier::S,
                    score: 1.00,
                    rated: true,
                },
                BrawlerMeta {
                    name: "FreeAgent".to_string(),
                    tier: MetaTier::B,
                    score: 0.60,
                    rated: true,
                },
            ],
            maps: vec![
                MapModeMeta {
                    in_ranked: true,
                    map_name: "Map A".to_string(),
                    mode: "gemGrab".to_string(),
                    picks: vec![
                        MapPickScore {
                            brawler_name: "Staple".to_string(),
                            score: 0.80,
                        },
                        MapPickScore {
                            brawler_name: "Specialist".to_string(),
                            score: 0.95,
                        },
                    ],
                },
                MapModeMeta {
                    in_ranked: true,
                    map_name: "Map B".to_string(),
                    mode: "gemGrab".to_string(),
                    picks: vec![MapPickScore {
                        brawler_name: "Staple".to_string(),
                        score: 0.82,
                    }],
                },
                MapModeMeta {
                    in_ranked: true,
                    map_name: "Map C".to_string(),
                    mode: "brawlBall".to_string(),
                    picks: vec![
                        MapPickScore {
                            brawler_name: "Specialist".to_string(),
                            score: 0.90,
                        },
                        MapPickScore {
                            brawler_name: "FreeAgent".to_string(),
                            score: 0.88,
                        },
                    ],
                },
            ],
        };
        let player = PlayerProfile {
            player_tag: String::new(),
            name: String::new(),
            brawlers: vec![
                maxed_brawler("Staple"),
                AccountBrawler {
                    power_level: 10,
                    ..maxed_brawler("Specialist")
                },
            ],
        };

        let summaries =
            summarize_modes(&player, &meta, MapPool::Ranked, 2).expect("valid mode summaries");
        assert_eq!(summaries.len(), 2);

        assert_eq!(summaries[0].mode, "brawlBall");
        assert_eq!(summaries[0].map_count, 1);
        assert_eq!(summaries[0].top_picks.len(), 2);
        let specialist_ball = &summaries[0].top_picks[0];
        assert_eq!(specialist_ball.brawler_name, "Specialist");
        assert_eq!(specialist_ball.meta_tier, Some(MetaTier::S));
        assert_eq!(specialist_ball.map_count, 1);
        assert_eq!(specialist_ball.owned_power, Some(10));
        assert!(!specialist_ball.ranked_ready);
        assert!((specialist_ball.average_fit - 0.90).abs() < 1e-12);
        assert!((specialist_ball.mode_score - 0.90).abs() < 1e-12);
        let free_agent = &summaries[0].top_picks[1];
        assert_eq!(free_agent.brawler_name, "FreeAgent");
        assert_eq!(free_agent.meta_tier, Some(MetaTier::B));
        assert_eq!(free_agent.map_count, 1);
        assert_eq!(free_agent.owned_power, None);
        assert!(!free_agent.ranked_ready);

        assert_eq!(summaries[1].mode, "gemGrab");
        assert_eq!(summaries[1].map_count, 2);
        assert_eq!(summaries[1].top_picks.len(), 2);
        let staple = &summaries[1].top_picks[0];
        assert_eq!(staple.brawler_name, "Staple");
        assert_eq!(staple.meta_tier, Some(MetaTier::A));
        assert_eq!(staple.map_count, 2);
        assert_eq!(staple.owned_power, Some(11));
        assert!(staple.ranked_ready);
        assert!((staple.average_fit - 0.81).abs() < 1e-12);
        assert!((staple.mode_score - 0.81).abs() < 1e-12);
        let specialist_gem = &summaries[1].top_picks[1];
        assert_eq!(specialist_gem.brawler_name, "Specialist");
        assert_eq!(specialist_gem.map_count, 1);
        assert_eq!(specialist_gem.owned_power, Some(10));
        assert!(!specialist_gem.ranked_ready);
        assert!((specialist_gem.average_fit - 0.95).abs() < 1e-12);
        assert!((specialist_gem.mode_score - 0.475).abs() < 1e-12);
    }

    #[test]
    fn summarize_modes_breaks_ties_by_name_and_respects_pool() {
        let meta = MetaCatalog {
            ranked_season: Some(52),
            brawlers: vec![
                BrawlerMeta {
                    name: "Zed".to_string(),
                    tier: MetaTier::A,
                    score: 0.80,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Amy".to_string(),
                    tier: MetaTier::A,
                    score: 0.80,
                    rated: true,
                },
                BrawlerMeta {
                    name: "Casual".to_string(),
                    tier: MetaTier::B,
                    score: 0.60,
                    rated: true,
                },
            ],
            maps: vec![
                MapModeMeta {
                    in_ranked: true,
                    map_name: "Ranked Map".to_string(),
                    mode: "gemGrab".to_string(),
                    picks: vec![
                        MapPickScore {
                            brawler_name: "Zed".to_string(),
                            score: 0.80,
                        },
                        MapPickScore {
                            brawler_name: "Amy".to_string(),
                            score: 0.80,
                        },
                    ],
                },
                MapModeMeta {
                    in_ranked: false,
                    map_name: "Casual Map".to_string(),
                    mode: "gemGrab".to_string(),
                    picks: vec![MapPickScore {
                        brawler_name: "Casual".to_string(),
                        score: 0.99,
                    }],
                },
            ],
        };
        let player = PlayerProfile::default();

        let ranked = summarize_modes(&player, &meta, MapPool::Ranked, 5)
            .expect("valid ranked mode summaries");
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].map_count, 1);
        let ranked_names: Vec<&str> = ranked[0]
            .top_picks
            .iter()
            .map(|pick| pick.brawler_name.as_str())
            .collect();
        assert_eq!(ranked_names, vec!["Amy", "Zed"]);
        assert!(
            ranked[0]
                .top_picks
                .iter()
                .all(|pick| pick.owned_power.is_none() && !pick.ranked_ready)
        );

        let all = summarize_modes(&player, &meta, MapPool::All, 5)
            .expect("valid all-pool mode summaries");
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].map_count, 2);
        let all_names: Vec<&str> = all[0]
            .top_picks
            .iter()
            .map(|pick| pick.brawler_name.as_str())
            .collect();
        assert_eq!(all_names, vec!["Casual", "Amy", "Zed"]);
    }
}
