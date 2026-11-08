//! Pure logic shared by the on-chain programs (`proof-registry`, `agent-vault`, `devnet-swap`)
//! and the off-chain agent.
//!
//! No Solana dependencies, so everything here is unit-tested natively and cross-checked against
//! FlashProve's own `integrations/spool.py` (see `tests/request_matches_spool.py`).

#![cfg_attr(not(test), no_std)]
extern crate alloc;

pub mod answer;
pub mod math;
pub mod request;

pub use request::{request_bytes, RequestError, FILL_TOKEN, REQUEST_BYTES, WINDOW};
