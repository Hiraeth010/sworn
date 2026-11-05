//! Vault math: prices, NAV, weights, shares, trade sizing, fees.
//!
//! Units:
//! - USD amounts in micro-USD (1e-6), the same as USDC base units (USDC is treated as $1).
//! - The base token in its own base units, with `decimals` (SOL 9, BONK 5, ...).
//! - Prices in pico-USD (1e-12) per whole base token, so tokens worth a fraction of a cent keep
//!   their precision. A u64 holds prices up to ~$18M per token.
//! - Prompt prices in "units" of 10^-price_decimals USD (price_decimals ≤ 12).

pub const BPS: u128 = 10_000;
pub const PRICE_SCALE: u128 = 1_000_000_000_000;
const MICRO: u128 = 1_000_000;
pub const YEAR_SECS: u128 = 365 * 86_400;
/// Fixed-point scale for NAV per share (the high-water mark).
pub const NPS_SCALE: u128 = 1_000_000_000_000;

fn pow10(n: u32) -> u128 {
    10u128.pow(n)
}

/// Pyth (price, expo) → pico-USD per whole token. None if non-positive or out of range.
pub fn pyth_to_pico(price: i64, expo: i32) -> Option<u64> {
    if price <= 0 {
        return None;
    }
    let p = price as u128;
    let shift = expo + 12;
    let v = if shift >= 0 { p.checked_mul(10u128.checked_pow(shift as u32)?)? } else { p / 10u128.checked_pow((-shift) as u32)? };
    u64::try_from(v).ok()
}

/// Round a pico price to the nearest multiple of `step` units of 10^-price_decimals USD.
/// Returns the price in those units. Coarse rounding limits "snapshot grinding" (choosing among
/// valid oracle updates to steer the prompt).
pub fn round_price_units(price_pico: u64, price_decimals: u32, step: u64) -> u64 {
    let unit = pow10(12 - price_decimals.min(12));
    let units = (price_pico as u128 + unit / 2) / unit;
    let step = step.max(1) as u128;
    u64::try_from(((units + step / 2) / step) * step).unwrap_or(u64::MAX)
}

/// A price in units of 10^-price_decimals USD back to pico-USD.
pub fn units_to_pico(units: u64, price_decimals: u32) -> u64 {
    u64::try_from(units as u128 * pow10(12 - price_decimals.min(12))).unwrap_or(u64::MAX)
}

/// USD value (micro) of `amount` base units.
pub fn base_value_micro(amount: u64, decimals: u8, price_pico: u64) -> u64 {
    let v = amount as u128 * price_pico as u128 / pow10(decimals as u32) / MICRO;
    u64::try_from(v).unwrap_or(u64::MAX)
}

/// Base units worth `usd_micro`.
pub fn base_for_usd(usd_micro: u64, decimals: u8, price_pico: u64) -> u64 {
    if price_pico == 0 {
        return 0;
    }
    let v = usd_micro as u128 * MICRO * pow10(decimals as u32) / price_pico as u128;
    u64::try_from(v).unwrap_or(u64::MAX)
}

pub fn nav_micro(usdc: u64, base: u64, decimals: u8, price_pico: u64) -> u64 {
    usdc.saturating_add(base_value_micro(base, decimals, price_pico))
}

/// Base-token weight in bps of NAV (0 when NAV is 0).
pub fn base_weight_bps(usdc: u64, base: u64, decimals: u8, price_pico: u64) -> u64 {
    let nav = nav_micro(usdc, base, decimals, price_pico) as u128;
    if nav == 0 {
        return 0;
    }
    ((base_value_micro(base, decimals, price_pico) as u128 * BPS) / nav) as u64
}

/// Shares to mint for a USDC deposit. First deposit mints 1:1.
pub fn shares_for_deposit(amount: u64, supply: u64, nav: u64) -> Option<u64> {
    if supply == 0 || nav == 0 {
        return Some(amount);
    }
    u64::try_from((amount as u128 * supply as u128) / nav as u128).ok()
}

/// Pro-rata amount of a balance for burning `shares` of `supply` (in-kind withdrawal).
pub fn pro_rata(balance: u64, shares: u64, supply: u64) -> u64 {
    if supply == 0 {
        return 0;
    }
    ((balance as u128 * shares as u128) / supply as u128) as u64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Spend USDC, receive the base token.
    BuyBase,
    /// Spend the base token, receive USDC.
    SellBase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TradePlan {
    pub side: Side,
    /// Most the vault may spend (USDC or base units).
    pub max_in: u64,
    /// Least it must receive for that `max_in` (base or USDC units).
    pub min_out: u64,
    /// The base weight the trade moves to, after clamping.
    pub new_weight_bps: u64,
}

/// Size the rebalance toward `target_pct`, moving at most `max_move_bps` of weight per epoch,
/// with `min_out` bounded by the oracle price less `max_slippage_bps`. None if the trade is
/// smaller than `min_trade_micro` (nothing to do).
#[allow(clippy::too_many_arguments)]
pub fn plan_trade(
    usdc: u64,
    base: u64,
    decimals: u8,
    price_pico: u64,
    target_pct: u8,
    max_move_bps: u64,
    max_slippage_bps: u64,
    min_trade_micro: u64,
) -> Option<TradePlan> {
    let nav = nav_micro(usdc, base, decimals, price_pico) as u128;
    if nav == 0 {
        return None;
    }
    let cur = base_weight_bps(usdc, base, decimals, price_pico) as i128;
    let target = (target_pct.min(100) as i128) * 100;
    let mv = max_move_bps as i128;
    let new_w = target.clamp(cur - mv, cur + mv).clamp(0, BPS as i128);
    let target_value = (nav as i128 * new_w) / BPS as i128;
    let cur_value = base_value_micro(base, decimals, price_pico) as i128;
    let delta = target_value - cur_value;
    if delta.unsigned_abs() < min_trade_micro as u128 {
        return None;
    }
    let keep = BPS - max_slippage_bps.min(BPS as u64) as u128;
    let d = delta.unsigned_abs() as u64;
    let plan = if delta > 0 {
        let max_in = d.min(usdc);
        TradePlan {
            side: Side::BuyBase,
            max_in,
            min_out: ((base_for_usd(max_in, decimals, price_pico) as u128 * keep) / BPS) as u64,
            new_weight_bps: new_w as u64,
        }
    } else {
        let max_in = base_for_usd(d, decimals, price_pico).min(base);
        TradePlan {
            side: Side::SellBase,
            max_in,
            min_out: ((base_value_micro(max_in, decimals, price_pico) as u128 * keep) / BPS) as u64,
            new_weight_bps: new_w as u64,
        }
    };
    Some(plan)
}

// ---------------- fees ----------------

/// NAV per share, scaled by NPS_SCALE.
pub fn nav_per_share(nav: u64, supply: u64) -> u128 {
    if supply == 0 {
        return 0;
    }
    nav as u128 * NPS_SCALE / supply as u128
}

/// Shares to mint so that holders of the new shares own `rate_bps` per year of the vault, pro rata
/// over `dt` seconds (capped at a year). Dilution: new = supply · f / (1 − f), f = rate·dt/year.
pub fn mgmt_fee_shares(supply: u64, rate_bps: u64, dt: i64) -> u64 {
    if supply == 0 || rate_bps == 0 || dt <= 0 {
        return 0;
    }
    let dt = (dt as u128).min(YEAR_SECS);
    let f_num = rate_bps as u128 * dt; // f = f_num / (BPS · YEAR)
    let den = BPS * YEAR_SECS;
    if f_num >= den {
        return 0;
    }
    u64::try_from(supply as u128 * f_num / (den - f_num)).unwrap_or(0)
}

/// Performance fee as new shares: `perf_bps` of the gain in NAV per share above the high-water
/// mark, times the supply. Returns (shares to mint, new high-water mark). A zero `hwm` (no
/// history yet) just sets the mark.
pub fn perf_fee_shares(nav: u64, supply: u64, hwm: u128, perf_bps: u64) -> (u64, u128) {
    let nps = nav_per_share(nav, supply);
    if supply == 0 || nav == 0 {
        return (0, hwm);
    }
    if hwm == 0 || nps <= hwm || perf_bps == 0 {
        return (0, hwm.max(nps));
    }
    let gain = (nps - hwm) * supply as u128 / NPS_SCALE; // micro-USD
    let fee = gain * perf_bps.min(BPS as u64) as u128 / BPS;
    if fee == 0 || fee >= nav as u128 {
        return (0, nps);
    }
    let shares = u64::try_from(fee * supply as u128 / (nav as u128 - fee)).unwrap_or(0);
    (shares, nav_per_share(nav, supply.saturating_add(shares)))
}

/// Split `total` shares between the creator and the protocol in proportion to their rates.
pub fn split(total: u64, creator_part: u64, protocol_part: u64) -> (u64, u64) {
    let sum = creator_part as u128 + protocol_part as u128;
    if total == 0 || sum == 0 {
        return (0, 0);
    }
    let p = (total as u128 * protocol_part as u128 / sum) as u64;
    (total - p, p)
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: u64 = 187_420_000_000_000; // $187.42 in pico
    const SOL: u64 = 1_000_000_000;

    #[test]
    fn pyth_conversion() {
        assert_eq!(pyth_to_pico(18_742_000_000, -8), Some(P));
        assert_eq!(pyth_to_pico(-1, -8), None);
        // BONK at $0.00002134 (expo -10)
        assert_eq!(pyth_to_pico(213_400, -10), Some(21_340_000));
    }

    #[test]
    fn rounding() {
        assert_eq!(round_price_units(P, 2, 50), 18_750); // $187.42 → $187.50 at $0.50 steps
        assert_eq!(round_price_units(187_240_000_000_000, 2, 50), 18_700);
        assert_eq!(round_price_units(P, 2, 1), 18_742);
        assert_eq!(units_to_pico(18_742, 2), P);
        // BONK with 8 price decimals: 0.00002134 → 2134 units
        assert_eq!(round_price_units(21_340_000, 8, 1), 2_134);
    }

    #[test]
    fn weights_and_shares() {
        // 1 SOL + $187.42 USDC → 50/50.
        assert_eq!(base_weight_bps(187_420_000, SOL, 9, P), 5_000);
        // 10M BONK (5 decimals) at $0.00002134 = $213.40
        assert_eq!(base_value_micro(10_000_000 * 100_000, 5, 21_340_000), 213_400_000);
        assert_eq!(base_for_usd(213_400_000, 5, 21_340_000), 10_000_000 * 100_000);
        assert_eq!(shares_for_deposit(100, 0, 0), Some(100));
        assert_eq!(shares_for_deposit(100, 1_000, 2_000), Some(50));
        assert_eq!(pro_rata(1_000, 25, 100), 250);
    }

    #[test]
    fn trade_is_clamped_and_bounded() {
        // All USDC ($1,000), target 100%, max move 20% → buy $200 of SOL.
        let t = plan_trade(1_000_000_000, 0, 9, P, 100, 2_000, 100, 1_000_000).unwrap();
        assert_eq!(t.side, Side::BuyBase);
        assert_eq!(t.max_in, 200_000_000);
        assert_eq!(t.new_weight_bps, 2_000);
        let fair = base_for_usd(200_000_000, 9, P);
        assert_eq!(t.min_out, fair * 9_900 / 10_000);
        // Already at target → nothing.
        assert_eq!(plan_trade(187_420_000, SOL, 9, P, 50, 2_000, 100, 1_000_000), None);
        // 50/50, target 0% → sell 20% of NAV.
        let t = plan_trade(187_420_000, SOL, 9, P, 0, 2_000, 100, 1_000_000).unwrap();
        assert_eq!(t.side, Side::SellBase);
        assert_eq!(t.new_weight_bps, 3_000);
    }

    #[test]
    fn management_fee_dilutes_by_rate() {
        // 1% a year on 1,000,000 shares for a full year → holders of new shares own 1%.
        let s = mgmt_fee_shares(1_000_000_000, 100, YEAR_SECS as i64);
        assert_eq!(s, 10_101_010); // = supply · 0.01 / 0.99, so the new shares are 1% of the total
        assert_eq!(mgmt_fee_shares(1_000_000_000, 100, 0), 0);
        assert_eq!(mgmt_fee_shares(0, 100, 1000), 0);
        // 15 minutes at 1%: tiny but non-zero.
        assert!(mgmt_fee_shares(1_000_000_000, 100, 900) > 0);
    }

    #[test]
    fn performance_fee_only_above_high_water_mark() {
        let supply = 1_000_000_000; // 1,000 shares (6 dp)
        // First look: sets the mark, no fee.
        let (s, hwm) = perf_fee_shares(1_000_000_000, supply, 0, 2_000);
        assert_eq!((s, hwm), (0, NPS_SCALE));
        // NAV up 10% → 20% of $100 gain = $20 fee.
        let (s, hwm2) = perf_fee_shares(1_100_000_000, supply, hwm, 2_000);
        let fee_value = base_value_like(s, 1_100_000_000, supply + s);
        assert!((19_999_000..=20_000_000).contains(&fee_value), "{fee_value}");
        assert_eq!(hwm2, nav_per_share(1_100_000_000, supply + s));
        // Down again → no fee, mark kept.
        assert_eq!(perf_fee_shares(1_050_000_000, supply + s, hwm2, 2_000), (0, hwm2));
    }

    fn base_value_like(shares: u64, nav: u64, supply: u64) -> u64 {
        (shares as u128 * nav as u128 / supply as u128) as u64
    }

    #[test]
    fn split_by_rates() {
        assert_eq!(split(1000, 200, 100), (667, 333));
        assert_eq!(split(1000, 0, 100), (0, 1000));
        assert_eq!(split(0, 1, 1), (0, 0));
    }
}
