//! Rendering snapshot numbers as token ids, so the program can build the prompt on-chain.
//!
//! Assumption to confirm in step 0 (B-tokenizer check): the Llama 4 pre-tokenizer splits a run of
//! digits into left-aligned groups of up to 3 (`\p{N}{1,3}`), and every 1-, 2- and 3-digit string
//! (leading zeros included, e.g. "05", "007") is a single token. Then rendering a number = looking
//! up its digit groups in a table of 1,110 token ids, which the vault stores in its `Tables` account.
//! `tests/request_matches_spool.py --tokenizer` checks this against the real tokenizer.

use alloc::vec::Vec;

/// 10 one-digit + 100 two-digit + 1,000 three-digit strings.
pub const DIGIT_TABLE_LEN: usize = 1110;

/// Index into the digit table for a group of `len` digits (1..=3) with value `val`.
pub fn digit_index(len: usize, val: u32) -> usize {
    match len {
        1 => val as usize,
        2 => 10 + val as usize,
        3 => 110 + val as usize,
        _ => unreachable!("digit groups are 1 to 3 long"),
    }
}

/// The decimal string of `n` as its digit groups: left-aligned groups of 3 (as `\p{N}{1,3}` splits).
/// Returns (len, value) pairs. 1234567 → (3,123) (3,456) (1,7).
pub fn digit_groups(digits: &[u8]) -> Vec<(usize, u32)> {
    digits
        .chunks(3)
        .map(|c| (c.len(), c.iter().fold(0u32, |acc, d| acc * 10 + *d as u32)))
        .collect()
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

/// Template tokens at or above this value are slots, not literal tokens (Llama 4's vocabulary is
/// about 202k, far below it). The low 16 bits name the slot.
pub const SLOT_MARK: u32 = 0xFFFF_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum Slot {
    /// Rounded SOL price, 2 decimals ("187.50").
    SolPrice = 1,
    /// Previous epoch's rounded SOL price.
    PrevSolPrice = 2,
    /// SOL weight, whole percent.
    SolPct = 3,
    /// USDC weight, whole percent.
    UsdcPct = 4,
    /// NAV, whole dollars.
    NavUsd = 5,
    EpochIndex = 6,
}

impl Slot {
    pub fn from_token(t: u32) -> Option<Option<Slot>> {
        if t < SLOT_MARK {
            return None; // literal
        }
        Some(match (t & 0xFFFF) as u16 {
            1 => Some(Slot::SolPrice),
            2 => Some(Slot::PrevSolPrice),
            3 => Some(Slot::SolPct),
            4 => Some(Slot::UsdcPct),
            5 => Some(Slot::NavUsd),
            6 => Some(Slot::EpochIndex),
            _ => None, // unknown slot
        })
    }
    pub const fn token(self) -> u32 {
        SLOT_MARK | self as u32
    }
}

/// Most tokens any slot can render to: a u64 is ≤ 20 digits = 7 groups, plus "." and 1 group.
pub const MAX_SLOT_TOKENS: usize = 9;

/// The numbers a prompt is built from. All already rounded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SnapshotValues {
    pub price_cents: u64,
    pub prev_price_cents: u64,
    pub sol_pct: u64,
    pub usdc_pct: u64,
    pub nav_usd: u64,
    pub epoch_index: u64,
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
pub fn render_prompt(
    template: &[u32],
    v: &SnapshotValues,
    digits: &[u32],
    dot_token: u32,
) -> Result<Vec<u32>, TemplateError> {
    let mut out = Vec::with_capacity(template.len() + 32);
    for &t in template {
        match Slot::from_token(t) {
            None => out.push(t),
            Some(None) => return Err(TemplateError::UnknownSlot),
            Some(Some(s)) => match s {
                Slot::SolPrice => render_fixed(v.price_cents, 2, digits, dot_token, &mut out),
                Slot::PrevSolPrice => render_fixed(v.prev_price_cents, 2, digits, dot_token, &mut out),
                Slot::SolPct => render_uint(v.sol_pct, digits, &mut out),
                Slot::UsdcPct => render_uint(v.usdc_pct, digits, &mut out),
                Slot::NavUsd => render_uint(v.nav_usd, digits, &mut out),
                Slot::EpochIndex => render_uint(v.epoch_index, digits, &mut out),
            },
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_renders_slots() {
        let t = table();
        let tpl = [5, Slot::SolPrice.token(), 6, Slot::SolPct.token()];
        let v = SnapshotValues { price_cents: 18_750, sol_pct: 40, ..Default::default() };
        let out = render_prompt(&tpl, &v, &t, DOT).unwrap();
        assert_eq!(out, vec![5, 1_000_000 + 110 + 187, DOT, 1_000_000 + 10 + 50, 6, 1_000_000 + 10 + 40]);
        assert_eq!(max_rendered_len(&tpl), Ok(2 + 2 * MAX_SLOT_TOKENS));
        assert_eq!(render_prompt(&[SLOT_MARK | 99], &v, &t, DOT), Err(TemplateError::UnknownSlot));
        // The longest u64 fits in MAX_SLOT_TOKENS.
        let mut o = vec![];
        render_fixed(u64::MAX, 2, &t, DOT, &mut o);
        assert!(o.len() <= MAX_SLOT_TOKENS);
    }

    /// A fake table: token id = 1_000_000 + index, so groups are visible in the output.
    fn table() -> Vec<u32> {
        (0..DIGIT_TABLE_LEN as u32).map(|i| 1_000_000 + i).collect()
    }
    const DOT: u32 = 999;

    #[test]
    fn groups_are_left_aligned() {
        assert_eq!(digit_groups(&[1, 2, 3, 4, 5, 6, 7]), vec![(3, 123), (3, 456), (1, 7)]);
        assert_eq!(digit_groups(&[0, 5]), vec![(2, 5)]);
    }

    #[test]
    fn uint_and_fixed() {
        let t = table();
        let mut out = vec![];
        render_uint(1234, &t, &mut out);
        assert_eq!(out, vec![1_000_000 + 110 + 123, 1_000_000 + 4]);

        out.clear();
        render_fixed(18_705, 2, &t, DOT, &mut out); // 187.05
        assert_eq!(out, vec![1_000_000 + 110 + 187, DOT, 1_000_000 + 10 + 5]); // "05" is a 2-digit entry

        out.clear();
        render_uint(0, &t, &mut out);
        assert_eq!(out, vec![1_000_000]);
    }
}
