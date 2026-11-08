//! Price math: Pyth prices and USD values of token amounts (used by devnet-swap and the devnet tools).
//!
//! Units:
//! - USD amounts in micro-USD (1e-6), the same as USDC base units (USDC is treated as $1).
//! - The base token in its own base units, with `decimals` (SOL 9, BONK 5, ...).
//! - Prices in pico-USD (1e-12) per whole base token, so tokens worth a fraction of a cent keep
//!   their precision. A u64 holds prices up to ~$18M per token.

const MICRO: u128 = 1_000_000;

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

#[cfg(test)]
mod tests {
    use super::*;

    const P: u64 = 187_420_000_000_000; // $187.42 in pico

    #[test]
    fn pyth_conversion() {
        assert_eq!(pyth_to_pico(18_742_000_000, -8), Some(P));
        assert_eq!(pyth_to_pico(-1, -8), None);
        // BONK at $0.00002134 (expo -10)
        assert_eq!(pyth_to_pico(213_400, -10), Some(21_340_000));
    }

    #[test]
    fn values() {
        // 1 SOL at $187.42
        assert_eq!(base_value_micro(1_000_000_000, 9, P), 187_420_000);
        // 10M BONK (5 decimals) at $0.00002134 = $213.40
        assert_eq!(base_value_micro(10_000_000 * 100_000, 5, 21_340_000), 213_400_000);
        assert_eq!(base_for_usd(213_400_000, 5, 21_340_000), 10_000_000 * 100_000);
        assert_eq!(base_for_usd(1, 9, 0), 0);
    }
}
