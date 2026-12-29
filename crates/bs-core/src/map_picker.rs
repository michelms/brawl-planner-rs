use std::collections::HashMap;

use crate::costs::{MAX_BUFFIES, MAX_GEARS};
use crate::error::CoreError;
use crate::model::{AccountBrawler, AccountPick, MapRecommendation, MetaCatalog, PlayerProfile};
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

/// Recommend top ready-now owned picks for every map/mode, plus an upgrade target.
pub fn recommend_by_map_mode(
    player: &PlayerProfile,
    meta: &MetaCatalog,
    top_n: usize,
) -> Result<Vec<MapRecommendation>, CoreError> {
    validate_meta_catalog(meta)?;

    let mut owned_by_name: HashMap<&str, &AccountBrawler> = HashMap::new();
    for brawler in &player.brawlers {
        owned_by_name
            .entry(brawler.name.as_str())
            .or_insert(brawler);
    }

    let mut recommendations = Vec::with_capacity(meta.maps.len());

    for map in &meta.maps {
        let mut ready: Vec<AccountPick> = Vec::new();

        for pick in &map.picks {
            let Some(brawler) = owned_by_name.get(pick.brawler_name.as_str()) else {
                continue;
            };
            let readiness = readiness_multiplier(brawler);
            let account_fit = pick.score * readiness;
            ready.push(AccountPick {
                brawler_name: pick.brawler_name.clone(),
                brawler_id: brawler.id,
                power_level: brawler.power_level,
                fit_score: pick.score,
                readiness,
                account_fit,
            });
        }

        ready.sort_by(|a, b| {
            b.account_fit
                .total_cmp(&a.account_fit)
                .then_with(|| b.power_level.cmp(&a.power_level))
                .then_with(|| a.brawler_name.cmp(&b.brawler_name))
        });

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

        ready.truncate(top_n);

        recommendations.push(MapRecommendation {
            map_name: map.map_name.clone(),
            mode: map.mode.clone(),
            picks: ready,
            upgrade_target,
        });
    }

    Ok(recommendations)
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
}
