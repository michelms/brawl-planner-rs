//! Exact in-game upgrade cost tables and item constants.

use crate::model::AccountBrawler;

/// Coins required to advance each power level step: P1->P2 ... P10->P11.
pub const POWER_LEVEL_COIN_COSTS: [u32; 10] = [20, 35, 75, 140, 290, 480, 800, 1250, 1875, 2800];

/// Power Points required to advance each power level step: P1->P2 ... P10->P11.
pub const POWER_LEVEL_PP_COSTS: [u32; 10] = [20, 30, 50, 80, 130, 210, 340, 550, 890, 1440];

pub const GADGET_COINS: u32 = 1_000;
pub const SUPER_RARE_GEAR_COINS: u32 = 1_000;
pub const STAR_POWER_COINS: u32 = 2_000;
pub const HYPER_CHARGE_COINS: u32 = 5_000;
pub const BUFFIE_COINS: u32 = 1_000;
pub const BUFFIE_PP: u32 = 2_000;

/// Maximum gear slots per brawler.
pub const MAX_GEARS: u8 = 2;

/// Maximum buffie slots per brawler.
pub const MAX_BUFFIES: u8 = 3;

/// Sum the coin and Power Point cost of advancing from `from` to `to` power level.
///
/// Inputs are clamped to the valid `1..=11` power-level range. If `from >= to`
/// after clamping, the cost is `(0, 0)`.
pub fn power_level_cost(from: u8, to: u8) -> (u32, u32) {
    let from = from.clamp(1, 11);
    let to = to.clamp(1, 11);

    if from >= to {
        return (0, 0);
    }

    let start = usize::from(from - 1);
    let count = usize::from(to - from);

    let coins: u32 = POWER_LEVEL_COIN_COSTS.iter().skip(start).take(count).sum();
    let pp: u32 = POWER_LEVEL_PP_COSTS.iter().skip(start).take(count).sum();

    (coins, pp)
}

/// Remaining cost to make an owned brawler Ranked-ready.
///
/// Readiness requires Power 11, a Gadget, a Star Power, two Gears, and
/// optionally a Hypercharge. Returns `None` when no further cost is required.
pub fn cost_to_ranked_ready(
    brawler: &AccountBrawler,
    require_hyper_charge: bool,
) -> Option<(u32, u32)> {
    let (mut coin_cost, pp_cost) = power_level_cost(brawler.power_level, 11);

    if !brawler.owned_gadget {
        coin_cost = coin_cost.saturating_add(GADGET_COINS);
    }
    if !brawler.owned_star_power {
        coin_cost = coin_cost.saturating_add(STAR_POWER_COINS);
    }
    let missing_gears = MAX_GEARS.saturating_sub(brawler.owned_gears.min(MAX_GEARS));
    coin_cost =
        coin_cost.saturating_add(u32::from(missing_gears).saturating_mul(SUPER_RARE_GEAR_COINS));
    if require_hyper_charge && !brawler.owned_hypercharge {
        coin_cost = coin_cost.saturating_add(HYPER_CHARGE_COINS);
    }

    if coin_cost == 0 && pp_cost == 0 {
        None
    } else {
        Some((coin_cost, pp_cost))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::BuffieState;

    fn owned_brawler(
        name: &str,
        power_level: u8,
        owned_gadget: bool,
        owned_star_power: bool,
        owned_gears: u8,
        owned_hypercharge: bool,
    ) -> AccountBrawler {
        AccountBrawler {
            name: name.to_string(),
            id: 0,
            power_level,
            owned_gadget,
            owned_star_power,
            owned_gears,
            owned_hypercharge,
            buffies: BuffieState::default(),
        }
    }

    #[test]
    fn table_sums_match_full_progression() {
        assert_eq!(POWER_LEVEL_COIN_COSTS.iter().sum::<u32>(), 7_765);
        assert_eq!(POWER_LEVEL_PP_COSTS.iter().sum::<u32>(), 3_740);
    }

    #[test]
    fn exact_power_level_costs() {
        assert_eq!(power_level_cost(1, 11), (7_765, 3_740));
        assert_eq!(power_level_cost(1, 9), (3_090, 1_410));
        assert_eq!(power_level_cost(9, 11), (4_675, 2_330));
        assert_eq!(power_level_cost(10, 10), (0, 0));
        assert_eq!(power_level_cost(11, 1), (0, 0));
    }

    #[test]
    fn clamps_out_of_range_power_levels() {
        assert_eq!(power_level_cost(0, 1), (0, 0));
        assert_eq!(power_level_cost(0, 2), (20, 20));
        assert_eq!(power_level_cost(10, 99), (2_800, 1_440));
        assert_eq!(power_level_cost(99, 99), (0, 0));
    }

    #[test]
    fn ranked_ready_cost_p1_fresh_brawler() {
        let fresh = owned_brawler("Fresh", 1, false, false, 0, false);
        assert_eq!(cost_to_ranked_ready(&fresh, false), Some((12_765, 3_740)));
        assert_eq!(cost_to_ranked_ready(&fresh, true), Some((17_765, 3_740)));
    }

    #[test]
    fn ranked_ready_cost_p9_with_gadget_and_star_power() {
        let p9 = owned_brawler("P9", 9, true, true, 0, false);
        assert_eq!(cost_to_ranked_ready(&p9, false), Some((6_675, 2_330)));
        assert_eq!(cost_to_ranked_ready(&p9, true), Some((11_675, 2_330)));
    }

    #[test]
    fn ranked_ready_cost_p10_full_base_kit_hypercharge_toggle() {
        let p10 = owned_brawler("P10", 10, true, true, 2, false);
        assert_eq!(cost_to_ranked_ready(&p10, true), Some((7_800, 1_440)));
        assert_eq!(cost_to_ranked_ready(&p10, false), Some((2_800, 1_440)));
    }

    #[test]
    fn ranked_ready_cost_maxed_p11_is_none() {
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
        assert_eq!(cost_to_ranked_ready(&maxed, true), None);
        assert_eq!(cost_to_ranked_ready(&maxed, false), None);
    }
}
