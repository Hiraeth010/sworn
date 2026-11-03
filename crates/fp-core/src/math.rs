//! Vault math: prices, NAV, weights, shares, trade sizing.
//!
//! Units: USD amounts in micro-USD (1e-6, same as USDC base units, treating USDC = $1).
//! SOL in lamports (1e-9). Prices in micro-USD per whole SOL.

pub const LAMPORTS_PER_SOL: u128 = 1_000_000_000;
pub const BPS: u128 = 10_000;

/// Pyth (price, expo) → micro-USD per SOL. None if negative or out of range.
pub fn pyth_to_micro(price: i64, expo: i32) -> Option<u64> {
    if price <= 0 {
        return None;
    }
    let p = price as u128;
    let shift = expo + 6;
    let v = if shift >= 0 {
        p.checked_mul(10u128.checked_pow(shift as u32)?)?
    } else {
        p / 10u128.checked_pow((-shift) as u32)?
    };
    u64::try_from(v).ok()
}

/// Round a micro-USD price to the nearest multiple of `step_cents` cents, returned in cents.
/// Coarse rounding limits "snapshot grinding" (choosing among valid oracle updates to steer the prompt).
pub fn round_price_cents(price_micro: u64, step_cents: u64) -> u64 {
    let cents = (price_micro as u128 + 5_000) / 10_000;
    let step = step_cents.max(1) as u128;
    (((cents + step / 2) / step) * step) as u64
}

/// USD value (micro) of `lamports` at `price_micro`.
pub fn sol_value_micro(lamports: u64, price_micro: u64) -> u64 {
    ((lamports as u128 * price_micro as u128) / LAMPORTS_PER_SOL) as u64
}

/// Lamports worth `usd_micro` at `price_micro`.
pub fn lamports_for_usd(usd_micro: u64, price_micro: u64) -> u64 {
    if price_micro == 0 {
        return 0;
    }
    ((usd_micro as u128 * LAMPORTS_PER_SOL) / price_micro as u128) as u64
}

pub fn nav_micro(usdc: u64, lamports: u64, price_micro: u64) -> u64 {
    usdc.saturating_add(sol_value_micro(lamports, price_micro))
}

/// SOL weight in bps of NAV (0 when NAV is 0).
pub fn sol_weight_bps(usdc: u64, lamports: u64, price_micro: u64) -> u64 {
    let nav = nav_micro(usdc, lamports, price_micro) as u128;
    if nav == 0 {
        return 0;
    }
    ((sol_value_micro(lamports, price_micro) as u128 * BPS) / nav) as u64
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
    /// Spend USDC, receive SOL.
    BuySol,
    /// Spend SOL, receive USDC.
    SellSol,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TradePlan {
    pub side: Side,
    /// Most the vault may spend (USDC base units or lamports).
    pub max_in: u64,
    /// Least it must receive for that `max_in` (lamports or USDC base units).
    pub min_out: u64,
    /// The SOL weight the trade moves to, after clamping.
    pub new_weight_bps: u64,
}

/// Size the rebalance toward `target_pct`, moving at most `max_move_bps` of weight per epoch,
/// with `min_out` bounded by the oracle price less `max_slippage_bps`. None if the trade is
/// smaller than `min_trade_micro` (nothing to do).
pub fn plan_trade(
    usdc: u64,
    lamports: u64,
    price_micro: u64,
    target_pct: u8,
    max_move_bps: u64,
    max_slippage_bps: u64,
    min_trade_micro: u64,
) -> Option<TradePlan> {
    let nav = nav_micro(usdc, lamports, price_micro) as u128;
    if nav == 0 {
        return None;
    }
    let cur = sol_weight_bps(usdc, lamports, price_micro) as i128;
    let target = (target_pct.min(100) as i128) * 100;
    let mv = max_move_bps as i128;
    let new_w = target.clamp(cur - mv, cur + mv).clamp(0, BPS as i128);
    let target_sol_value = (nav as i128 * new_w) / BPS as i128;
    let cur_sol_value = sol_value_micro(lamports, price_micro) as i128;
    let delta = target_sol_value - cur_sol_value;
    if delta.unsigned_abs() < min_trade_micro as u128 {
        return None;
    }
    let keep = BPS - max_slippage_bps.min(BPS as u64) as u128;
    let d = delta.unsigned_abs() as u64;
    let plan = if delta > 0 {
        let max_in = d.min(usdc);
        TradePlan {
            side: Side::BuySol,
            max_in,
            min_out: ((lamports_for_usd(max_in, price_micro) as u128 * keep) / BPS) as u64,
            new_weight_bps: new_w as u64,
        }
    } else {
        let max_in = lamports_for_usd(d, price_micro).min(lamports);
        TradePlan {
            side: Side::SellSol,
            max_in,
            min_out: ((sol_value_micro(max_in, price_micro) as u128 * keep) / BPS) as u64,
            new_weight_bps: new_w as u64,
        }
    };
    Some(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: u64 = 187_420_000; // $187.42

    #[test]
    fn pyth_conversion() {
        assert_eq!(pyth_to_micro(18_742_000_000, -8), Some(P));
        assert_eq!(pyth_to_micro(-1, -8), None);
        assert_eq!(pyth_to_micro(2, 0), Some(2_000_000));
    }

    #[test]
    fn rounding() {
        assert_eq!(round_price_cents(P, 50), 18_750); // $187.42 → $187.50 at $0.50 steps
        assert_eq!(round_price_cents(187_240_000, 50), 18_700);
        assert_eq!(round_price_cents(P, 1), 18_742);
    }

    #[test]
    fn weights_and_shares() {
        // 1 SOL + $187.42 USDC → 50/50.
        assert_eq!(sol_weight_bps(187_420_000, 1_000_000_000, P), 5_000);
        assert_eq!(shares_for_deposit(100, 0, 0), Some(100));
        assert_eq!(shares_for_deposit(100, 1_000, 2_000), Some(50));
        assert_eq!(pro_rata(1_000, 25, 100), 250);
    }

    #[test]
    fn trade_is_clamped_and_bounded() {
        // All USDC ($1,000), target 100% SOL, max move 20% → buy $200 of SOL.
        let t = plan_trade(1_000_000_000, 0, P, 100, 2_000, 100, 1_000_000).unwrap();
        assert_eq!(t.side, Side::BuySol);
        assert_eq!(t.max_in, 200_000_000);
        assert_eq!(t.new_weight_bps, 2_000);
        let fair = lamports_for_usd(200_000_000, P);
        assert_eq!(t.min_out, fair * 9_900 / 10_000);

        // Already at target → nothing.
        assert_eq!(plan_trade(187_420_000, 1_000_000_000, P, 50, 2_000, 100, 1_000_000), None);

        // 50/50, target 0% → sell 20% of NAV in SOL.
        let t = plan_trade(187_420_000, 1_000_000_000, P, 0, 2_000, 100, 1_000_000).unwrap();
        assert_eq!(t.side, Side::SellSol);
        assert_eq!(t.new_weight_bps, 3_000);
    }
}
