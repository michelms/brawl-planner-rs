//! Exact in-game upgrade cost tables and item constants.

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
