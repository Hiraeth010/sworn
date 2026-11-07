use anchor_lang::prelude::*;
use fp_core::render::{DIGIT_TABLE_LEN, HISTORY};

pub const MAX_ANSWERS: usize = 16;

/// Epoch states.
pub mod epoch_state {
    /// Prompt fixed, job posted to proof-registry.
    pub const SNAPSHOTTED: u8 = 0;
    /// Job is final and parsed to a target; waiting for `execute`.
    pub const SETTLED: u8 = 1;
    pub const EXECUTED: u8 = 2;
    /// No trade this epoch (hold, rejected, expired, stale).
    pub const VOIDED: u8 = 3;
}

/// `Epoch.target_pct` / `Vault.last_target` when there is no target.
pub const HOLD: u8 = 255;

/// Shares minted to the dead account on the first deposit and never withdrawable. This makes the
/// classic "first depositor inflates the share price by donating" attack cost ~1e6× what it steals.
pub const DEAD_SHARES: u64 = 1_000_000;

/// Singleton: who runs the protocol, where its fees go, and the rules every vault starts from.
#[account]
#[derive(InitSpace)]
pub struct Protocol {
    pub admin: Pubkey,
    /// Owner of every vault's protocol fee-share account.
    pub treasury: Pubkey,
    /// The quote token every vault holds (USDC).
    pub usdc_mint: Pubkey,
    /// Default proof-registry Model (and its digit table). Creators may pick any active model.
    pub model: Pubkey,
    pub digits: Pubkey,
    /// Prover authority new vaults assign (Pubkey::default = any bonded prover).
    pub prover: Pubkey,
    /// Prover fee per epoch, escrowed by whoever calls `snapshot`.
    pub job_fee_lamports: u64,
    /// Protocol management fee (bps a year) and its cut of each creator performance fee (bps).
    pub mgmt_bps: u16,
    pub perf_cut_bps: u16,
    pub max_creator_mgmt_bps: u16,
    pub max_creator_perf_bps: u16,
    pub max_slippage_bps: u16,
    pub min_epoch_secs: u32,
    pub vaults: u64,
    pub bump: u8,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct ProtocolParams {
    pub treasury: Pubkey,
    pub prover: Pubkey,
    pub job_fee_lamports: u64,
    pub mgmt_bps: u16,
    pub perf_cut_bps: u16,
    pub max_creator_mgmt_bps: u16,
    pub max_creator_perf_bps: u16,
    pub max_slippage_bps: u16,
    pub min_epoch_secs: u32,
}

/// Token ids of "0".."9", "00".."99", "000".."999" and "." for one model. Shared by every vault.
#[account(zero_copy)]
#[repr(C)]
pub struct ModelDigits {
    pub model: Pubkey,
    pub digits: [u32; DIGIT_TABLE_LEN],
    pub dot_token: u32,
    pub frozen: u8,
    pub _pad: [u8; 3],
}

#[account]
#[derive(InitSpace)]
pub struct Vault {
    pub creator: Pubkey,
    pub vault_id: u64,
    /// UTF-8, zero-padded.
    pub name: [u8; 32],
    /// proof-registry `Model` account the vault's decisions must come from, and its digit table.
    pub model: Pubkey,
    pub digits: Pubkey,
    /// Active prompt template (Pubkey::default until the first freeze), and the timelocked next one.
    pub template: Pubkey,
    pub pending_template: Pubkey,
    pub pending_apply_ts: i64,

    pub share_mint: Pubkey,
    pub usdc_mint: Pubkey,
    pub base_mint: Pubkey,
    pub base_decimals: u8,
    pub usdc_vault: Pubkey,
    pub base_vault: Pubkey,
    pub pyth_feed_id: [u8; 32],
    /// Assigned prover authority in proof-registry (Pubkey::default = any bonded prover).
    pub prover: Pubkey,

    pub genesis_ts: i64,
    pub epoch_secs: u32,
    /// Oracle publish_time must fall in [epoch start, start + this].
    pub snapshot_window_secs: u32,
    pub attest_secs: u32,
    pub execute_secs: u32,
    pub timelock_secs: u32,
    pub max_price_age_secs: u32,
    pub max_move_bps: u16,
    pub max_slippage_bps: u16,
    pub max_conf_bps: u16,
    /// The prompt shows prices in units of 10^-price_decimals USD, rounded to `price_step` units.
    pub price_decimals: u8,
    pub price_step: u64,
    pub min_trade_micro: u64,
    pub job_fee_lamports: u64,
    pub min_first_deposit: u64,
    /// Deposits may not take NAV above this (micro-USD). 0 = no cap.
    pub max_nav_micro: u64,
    /// Share token account owned by a PDA that never signs: holds the permanently locked shares.
    pub dead_shares: Pubkey,

    /// Fees are paid in new shares, minted to these accounts (owned by the creator / the treasury).
    pub creator_fees: Pubkey,
    pub protocol_fees: Pubkey,
    pub creator_mgmt_bps: u16,
    pub creator_perf_bps: u16,
    pub protocol_mgmt_bps: u16,
    pub protocol_perf_cut_bps: u16,
    /// High-water mark: NAV per share (× NPS_SCALE) a performance fee was last charged at.
    pub hwm: u128,
    pub last_fee_ts: i64,

    pub epoch_open: bool,
    pub open_epoch: u64,
    pub next_epoch: u64,
    /// Last snapshot price (prompt units) and proven target (HOLD = none yet).
    pub last_price: u64,
    pub last_target: u8,
    /// Previous snapshot prices, newest first.
    pub history: [u64; HISTORY],
    pub history_len: u8,
    pub bump: u8,
    pub mint_auth_bump: u8,
}

#[account]
#[derive(InitSpace)]
pub struct Epoch {
    pub vault: Pubkey,
    pub index: u64,
    /// proof-registry Job PDA for this epoch, and the template it was rendered from.
    pub job: Pubkey,
    pub template: Pubkey,
    pub state: u8,
    pub publish_time: i64,
    /// Prices in the vault's prompt units.
    pub price: u64,
    pub prev_price: u64,
    pub usdc: u64,
    pub base: u64,
    pub nav_usd: u64,
    pub base_pct: u64,
    pub prompt_len: u16,
    pub target_pct: u8,
    pub settled_ts: i64,
    pub execute_deadline: i64,
    pub spent: u64,
    pub received: u64,
    /// Fee shares minted at this snapshot.
    pub fee_shares: u64,
    pub bump: u8,
    /// The proof the epoch was settled on (copied from the job at settle, so it outlives the job):
    /// sha256 of the proof file and where it is stored. Zero if the epoch never got a final job.
    pub proof_sha256: [u8; 32],
    pub proof_uri: [u8; 64],
}

#[zero_copy]
#[repr(C)]
pub struct AnswerPod {
    pub tokens: [u32; fp_core::answer::MAX_ANSWER_TOKENS],
    pub len: u8,
    pub target_pct: u8,
    pub _pad: [u8; 2],
}

/// Locked prompt template: literal token ids with slots (>= fp_core::render::SLOT_MARK) for
/// numbers, and the answers the program accepts.
#[account(zero_copy)]
#[repr(C)]
pub struct Template {
    pub vault: Pubkey,
    /// sha256 of everything after this field, set at freeze.
    pub hash: [u8; 32],
    pub version: u16,
    pub len: u16,
    pub frozen: u8,
    /// Most reply tokens the prover may attest (answer + end token).
    pub max_reply: u8,
    pub answers_len: u8,
    pub _pad: u8,
    pub tokens: [u32; fp_core::WINDOW],
    pub answers: [AnswerPod; MAX_ANSWERS],
}

impl Template {
    pub fn answer_specs(&self) -> Vec<fp_core::answer::AnswerSpec> {
        self.answers[..self.answers_len as usize]
            .iter()
            .map(|a| fp_core::answer::AnswerSpec { tokens: a.tokens, len: a.len, target_pct: a.target_pct })
            .collect()
    }
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct VaultParams {
    pub name: [u8; 32],
    pub pyth_feed_id: [u8; 32],
    pub epoch_secs: u32,
    pub snapshot_window_secs: u32,
    pub attest_secs: u32,
    pub execute_secs: u32,
    pub timelock_secs: u32,
    pub max_price_age_secs: u32,
    pub max_move_bps: u16,
    pub max_slippage_bps: u16,
    pub max_conf_bps: u16,
    pub price_decimals: u8,
    pub price_step: u64,
    pub min_trade_micro: u64,
    pub min_first_deposit: u64,
    pub max_nav_micro: u64,
    pub creator_mgmt_bps: u16,
    pub creator_perf_bps: u16,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct AnswerArg {
    pub tokens: Vec<u32>,
    pub target_pct: u8,
}
