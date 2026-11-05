//! Rendering snapshot numbers as token ids, so the program can build the prompt on-chain.
//!
//! The Llama 4 pre-tokenizer splits a run of digits into left-aligned groups of up to 3
//! (`\p{N}{1,3}`), and every 1-, 2- and 3-digit string (leading zeros included) is a single token
//! (checked against the real tokenizer in step 0). So rendering a number = looking up its digit
//! groups in a table of 1,110 token ids, which lives in the model's shared digits account.
//!
//! Template tokens at or above `SLOT_MARK` are slots: `SLOT_MARK | kind << 8 | arg`.

use alloc::vec::Vec;

/// 10 one-digit + 100 two-digit + 1,000 three-digit strings.
pub const DIGIT_TABLE_LEN: usize = 1110;
/// Snapshot prices a vault remembers for the history slots.
pub const HISTORY: usize = 24;

/// Index into the digit table for a group of `len` digits (1..=3) with value `val`.
pub fn digit_index(len: usize, val: u32) -> usize {
    match len {
        1 => val as usize,
        2 => 10 + val as usize,
        3 => 110 + val as usize,
        _ => unreachable!("digit groups are 1 to 3 long"),
    }
}

/// Left-aligned groups of 3 (as `\p{N}{1,3}` splits). 1234567 → (3,123) (3,456) (1,7).
pub fn digit_groups(digits: &[u8]) -> Vec<(usize, u32)> {
    digits.chunks(3).map(|c| (c.len(), c.iter().fold(0u32, |acc, d| acc * 10 + *d as u32))).collect()
}

fn decimal_digits(mut n: u64, min_len: usize) -> Vec<u8> {
    let mut d = Vec::new();
    loop {
        d.push((n % 10) as u8);
        n /= 10;
        if n == 0 && d.len() >= min_len {
            break;
        }
    }
    d.reverse();
    d
}

fn push_digits(digits: &[u8], table: &[u32], out: &mut Vec<u32>) {
    for (len, val) in digit_groups(digits) {
        out.push(table[digit_index(len, val)]);
    }
}

/// Render an unsigned integer: 187 → ["187"], 1234 → ["123", "4"].
pub fn render_uint(n: u64, table: &[u32], out: &mut Vec<u32>) {
    push_digits(&decimal_digits(n, 1), table, out);
}

/// Render a fixed-point number with exactly `decimals` fraction digits: (18742, 2) → "187" "." "42".
pub fn render_fixed(value: u64, decimals: u32, table: &[u32], dot_token: u32, out: &mut Vec<u32>) {
    let scale = 10u64.pow(decimals);
    render_uint(value / scale, table, out);
    if decimals > 0 {
        out.push(dot_token);
        push_digits(&decimal_digits(value % scale, decimals as usize), table, out);
    }
}

pub const SLOT_MARK: u32 = 0xFFFF_0000;

/// What a slot renders. `n` counts snapshots back (1 = the previous snapshot), 1..=HISTORY.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// Rounded base-token price, with the vault's price decimals.
    Price,
    /// The price `n` snapshots ago.
    PriceAgo(u8),
    /// Base-token weight, whole percent.
    BasePct,
    /// USDC weight, whole percent.
    UsdcPct,
    /// NAV, whole dollars.
    NavUsd,
    EpochIndex,
    /// Highest price over the last `n` snapshots, this one included.
    High(u8),
    /// Lowest price over the last `n` snapshots, this one included.
    Low(u8),
    /// The last proven target weight (the current weight if there is none yet).
    LastTarget,
    /// Hour of the day (UTC) of the oracle price, 0..=23.
    HourUtc,
}

impl Slot {
    pub fn from_token(t: u32) -> Option<Option<Slot>> {
        if t < SLOT_MARK {
            return None; // literal
        }
        let kind = ((t >> 8) & 0xFF) as u8;
        let arg = (t & 0xFF) as u8;
        let n_ok = (1..=HISTORY as u8).contains(&arg);
        Some(match (kind, arg) {
            (1, 0) => Some(Slot::Price),
            (2, n) if n_ok => Some(Slot::PriceAgo(n)),
            (3, 0) => Some(Slot::BasePct),
            (4, 0) => Some(Slot::UsdcPct),
            (5, 0) => Some(Slot::NavUsd),
            (6, 0) => Some(Slot::EpochIndex),
            (7, n) if n_ok => Some(Slot::High(n)),
            (8, n) if n_ok => Some(Slot::Low(n)),
            (9, 0) => Some(Slot::LastTarget),
            (10, 0) => Some(Slot::HourUtc),
            _ => None, // unknown slot
        })
    }
    pub const fn token(self) -> u32 {
        let (kind, arg) = match self {
            Slot::Price => (1, 0),
            Slot::PriceAgo(n) => (2, n),
            Slot::BasePct => (3, 0),
            Slot::UsdcPct => (4, 0),
            Slot::NavUsd => (5, 0),
            Slot::EpochIndex => (6, 0),
            Slot::High(n) => (7, n),
            Slot::Low(n) => (8, n),
            Slot::LastTarget => (9, 0),
            Slot::HourUtc => (10, 0),
        };
        SLOT_MARK | (kind as u32) << 8 | arg as u32
    }
}

/// Most tokens any slot can render to: a u64 is ≤ 20 digits = 7 groups, plus "." and 4 groups of
/// up to 12 fraction digits.
pub const MAX_SLOT_TOKENS: usize = 12;

/// The numbers a prompt is built from. Prices in units of 10^-price_decimals USD, all rounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotValues {
    pub price: u64,
    pub price_decimals: u8,
    /// Previous snapshot prices, newest first; only `history_len` are valid.
    pub history: [u64; HISTORY],
    pub history_len: u8,
    pub base_pct: u64,
    pub usdc_pct: u64,
    pub nav_usd: u64,
    pub epoch_index: u64,
    pub last_target: u64,
    pub hour_utc: u64,
}

impl Default for SnapshotValues {
    fn default() -> Self {
        Self {
            price: 0,
            price_decimals: 2,
            history: [0; HISTORY],
            history_len: 0,
            base_pct: 0,
            usdc_pct: 0,
            nav_usd: 0,
            epoch_index: 0,
            last_target: 0,
            hour_utc: 0,
        }
    }
}

impl SnapshotValues {
    /// Price `n` snapshots back; the oldest known if there are fewer, the current if none.
    pub fn price_ago(&self, n: u8) -> u64 {
        let len = self.history_len as usize;
        if len == 0 {
            return self.price;
        }
        self.history[(n as usize).min(len) - 1]
    }
    /// The last `n` prices, this one included (as many as are known).
    fn window(&self, n: u8) -> impl Iterator<Item = u64> + '_ {
        let k = (n as usize - 1).min(self.history_len as usize);
        core::iter::once(self.price).chain(self.history[..k].iter().copied())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateError {
    UnknownSlot,
    TooLong,
}

/// Worst-case rendered length of a template (each slot counted at `MAX_SLOT_TOKENS`).
pub fn max_rendered_len(template: &[u32]) -> Result<usize, TemplateError> {
    let mut n = 0;
    for &t in template {
        n += match Slot::from_token(t) {
            None => 1,
            Some(Some(_)) => MAX_SLOT_TOKENS,
            Some(None) => return Err(TemplateError::UnknownSlot),
        };
    }
    Ok(n)
}

/// Render a template into prompt token ids.
pub fn render_prompt(template: &[u32], v: &SnapshotValues, digits: &[u32], dot_token: u32) -> Result<Vec<u32>, TemplateError> {
    let mut out = Vec::with_capacity(template.len() + 32);
    let d = v.price_decimals as u32;
    for &t in template {
        match Slot::from_token(t) {
            None => out.push(t),
            Some(None) => return Err(TemplateError::UnknownSlot),
            Some(Some(s)) => match s {
                Slot::Price => render_fixed(v.price, d, digits, dot_token, &mut out),
                Slot::PriceAgo(n) => render_fixed(v.price_ago(n), d, digits, dot_token, &mut out),
                Slot::High(n) => render_fixed(v.window(n).max().unwrap_or(v.price), d, digits, dot_token, &mut out),
                Slot::Low(n) => render_fixed(v.window(n).min().unwrap_or(v.price), d, digits, dot_token, &mut out),
                Slot::BasePct => render_uint(v.base_pct, digits, &mut out),
                Slot::UsdcPct => render_uint(v.usdc_pct, digits, &mut out),
                Slot::NavUsd => render_uint(v.nav_usd, digits, &mut out),
                Slot::EpochIndex => render_uint(v.epoch_index, digits, &mut out),
                Slot::LastTarget => render_uint(v.last_target, digits, &mut out),
                Slot::HourUtc => render_uint(v.hour_utc, digits, &mut out),
            },
        }
    }
    Ok(out)
}

/// Push `price` to the front of a newest-first history.
pub fn push_history(history: &mut [u64; HISTORY], len: &mut u8, price: u64) {
    history.copy_within(0..HISTORY - 1, 1);
    history[0] = price;
    *len = (*len + 1).min(HISTORY as u8);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake table: token id = 1_000_000 + index, so groups are visible in the output.
    fn table() -> Vec<u32> {
        (0..DIGIT_TABLE_LEN as u32).map(|i| 1_000_000 + i).collect()
    }
    const DOT: u32 = 999;
    const fn g3(v: u32) -> u32 {
        1_000_110 + v
    }
    const fn g2(v: u32) -> u32 {
        1_000_010 + v
    }

    #[test]
    fn prompt_renders_slots() {
        let t = table();
        let tpl = [5, Slot::Price.token(), 6, Slot::BasePct.token()];
        let v = SnapshotValues { price: 18_750, base_pct: 40, ..Default::default() };
        let out = render_prompt(&tpl, &v, &t, DOT).unwrap();
        assert_eq!(out, vec![5, g3(187), DOT, g2(50), 6, g2(40)]);
        assert_eq!(max_rendered_len(&tpl), Ok(2 + 2 * MAX_SLOT_TOKENS));
        assert_eq!(render_prompt(&[SLOT_MARK | 99 << 8], &v, &t, DOT), Err(TemplateError::UnknownSlot));
        assert_eq!(render_prompt(&[Slot::PriceAgo(1).token() + 30], &v, &t, DOT), Err(TemplateError::UnknownSlot));
        let mut o = vec![];
        render_fixed(u64::MAX, 12, &t, DOT, &mut o);
        assert!(o.len() <= MAX_SLOT_TOKENS);
    }

    #[test]
    fn slot_tokens_round_trip() {
        for s in [Slot::Price, Slot::PriceAgo(24), Slot::High(3), Slot::Low(1), Slot::LastTarget, Slot::HourUtc] {
            assert_eq!(Slot::from_token(s.token()), Some(Some(s)));
        }
        assert_eq!(Slot::from_token(Slot::PriceAgo(1).token() & !0xFF), Some(None)); // n = 0
        assert_eq!(Slot::from_token(42), None);
    }

    #[test]
    fn history_slots() {
        let t = table();
        let mut v = SnapshotValues { price: 300, price_decimals: 0, ..Default::default() };
        // No history: "ago" is the current price.
        assert_eq!(render_prompt(&[Slot::PriceAgo(3).token()], &v, &t, DOT).unwrap(), vec![g3(300)]);
        for p in [100, 500, 200] {
            push_history(&mut v.history, &mut v.history_len, p);
        }
        // history newest-first: 200, 500, 100
        let r = |s: Slot| render_prompt(&[s.token()], &v, &t, DOT).unwrap();
        assert_eq!(r(Slot::PriceAgo(1)), vec![g3(200)]);
        assert_eq!(r(Slot::PriceAgo(3)), vec![g3(100)]);
        assert_eq!(r(Slot::PriceAgo(9)), vec![g3(100)]); // fewer known: oldest
        assert_eq!(r(Slot::High(2)), vec![g3(300)]); // 300, 200
        assert_eq!(r(Slot::High(3)), vec![g3(500)]);
        assert_eq!(r(Slot::Low(4)), vec![g3(100)]);
        assert_eq!(r(Slot::Low(1)), vec![g3(300)]);
    }

    #[test]
    fn history_is_bounded() {
        let mut h = [0u64; HISTORY];
        let mut len = 0;
        for p in 1..=30 {
            push_history(&mut h, &mut len, p);
        }
        assert_eq!(len as usize, HISTORY);
        assert_eq!(h[0], 30);
        assert_eq!(h[HISTORY - 1], 30 - HISTORY as u64 + 1);
    }

    #[test]
    fn groups_and_fixed() {
        assert_eq!(digit_groups(&[1, 2, 3, 4, 5, 6, 7]), vec![(3, 123), (3, 456), (1, 7)]);
        let t = table();
        let mut out = vec![];
        render_fixed(18_705, 2, &t, DOT, &mut out); // 187.05
        assert_eq!(out, vec![g3(187), DOT, g2(5)]);
        out.clear();
        render_fixed(2_134, 8, &t, DOT, &mut out); // 0.00002134
        assert_eq!(out, vec![1_000_000, DOT, g3(0), g3(21), g2(34)]);
    }
}
