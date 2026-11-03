//! Minimal reader for Pyth pull-oracle `PriceUpdateV2` accounts (no SDK dependency).
//!
//! Layout (borsh): 8-byte discriminator, write_authority: Pubkey, verification_level
//! (enum: 0 = Partial { num_signatures: u8 }, 1 = Full), PriceFeedMessage { feed_id: [u8;32],
//! price: i64, conf: u64, exponent: i32, publish_time: i64, prev_publish_time: i64, ema_price: i64,
//! ema_conf: u64 }, posted_slot: u64.

use anchor_lang::prelude::*;
use anchor_lang::solana_program::pubkey;

use crate::VaultError;

pub const PYTH_RECEIVER: Pubkey = pubkey!("rec5EKMGg6MxZYaMdyBfgwp4d5rB9T1VQH5pJv5LtFJ");
/// sha256("account:PriceUpdateV2")[..8]
const DISCRIMINATOR: [u8; 8] = [0x22, 0xf1, 0x23, 0x63, 0x9d, 0x7e, 0xf4, 0xcd];

pub struct Price {
    pub price: i64,
    pub conf: u64,
    pub expo: i32,
    pub publish_time: i64,
}

fn le<const N: usize>(d: &[u8], at: usize) -> Result<[u8; N]> {
    d.get(at..at + N)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| error!(VaultError::BadOracle))
}

/// Read a fully verified price for `feed_id`, rejecting wide confidence intervals.
pub fn read_price(ai: &AccountInfo, feed_id: &[u8; 32], max_conf_bps: u16) -> Result<Price> {
    require_keys_eq!(*ai.owner, PYTH_RECEIVER, VaultError::BadOracle);
    let d = ai.try_borrow_data()?;
    require!(d.len() >= 8 + 32 + 1 && d[..8] == DISCRIMINATOR, VaultError::BadOracle);
    // Only Full verification (all guardian signatures) is accepted.
    require!(d[40] == 1, VaultError::OracleNotFullyVerified);
    let m = 41;
    let id: [u8; 32] = le(&d, m)?;
    require!(&id == feed_id, VaultError::WrongFeed);
    let p = Price {
        price: i64::from_le_bytes(le(&d, m + 32)?),
        conf: u64::from_le_bytes(le(&d, m + 40)?),
        expo: i32::from_le_bytes(le(&d, m + 48)?),
        publish_time: i64::from_le_bytes(le(&d, m + 52)?),
    };
    require!(p.price > 0, VaultError::BadOracle);
    require!(
        (p.conf as u128) * 10_000 <= (p.price as u128) * max_conf_bps as u128,
        VaultError::OracleConfidence
    );
    Ok(p)
}
