use anchor_lang::prelude::*;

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

/// `Epoch.target_sol_pct` when the decision is to hold.
pub const HOLD: u8 = 255;

#[account]
#[derive(InitSpace)]
pub struct Vault {
    pub admin: Pubkey,
    pub vault_id: u64,
    /// proof-registry `Model` account the vault's decisions must come from.
    pub model: Pubkey,
    /// Active prompt template + tables (Pubkey::default until the first freeze).
    pub template: Pubkey,
    pub tables: Pubkey,
    /// Timelocked template swap.
    pub pending_template: Pubkey,
    pub pending_tables: Pubkey,
    pub pending_apply_ts: i64,

    pub share_mint: Pubkey,
    pub usdc_mint: Pubkey,
    pub usdc_vault: Pubkey,
    pub sol_vault: Pubkey,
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
    pub price_step_cents: u32,
    pub min_trade_micro: u64,
    /// Prover fee per epoch, escrowed in the registry job (paid by whoever calls `snapshot`).
    pub job_fee_lamports: u64,
    pub min_first_deposit: u64,
    /// Share token account owned by a PDA that never signs: holds the permanently locked shares.
    pub dead_shares: Pubkey,

    pub epoch_open: bool,
    pub open_epoch: u64,
    pub next_epoch: u64,
    pub last_price_cents: u64,
    pub bump: u8,
    pub mint_auth_bump: u8,
}

#[account]
#[derive(InitSpace)]
pub struct Epoch {
    pub vault: Pubkey,
    pub index: u64,
    /// proof-registry Job PDA for this epoch.
    pub job: Pubkey,
    pub tables: Pubkey,
    pub state: u8,
    pub publish_time: i64,
    pub price_cents: u64,
    pub prev_price_cents: u64,
    pub usdc: u64,
    pub lamports: u64,
    pub nav_usd: u64,
    pub sol_pct: u64,
    pub prompt_len: u16,
    pub target_sol_pct: u8,
    pub settled_ts: i64,
    pub execute_deadline: i64,
    pub spent: u64,
    pub received: u64,
    pub bump: u8,
}

/// Locked prompt template. Literal token ids, with slots (>= fp_core::render::SLOT_MARK) for numbers.
#[account(zero_copy)]
#[repr(C)]
pub struct Template {
    pub vault: Pubkey,
    /// sha256(template tokens ‖ tables data), set at freeze.
    pub hash: [u8; 32],
    pub version: u16,
    pub len: u16,
    pub frozen: u8,
    /// Most reply tokens the prover may attest (answer + end token).
    pub max_reply: u8,
    pub _pad: [u8; 2],
    pub tokens: [u32; fp_core::WINDOW],
}

#[zero_copy]
#[repr(C)]
pub struct AnswerPod {
    pub tokens: [u32; fp_core::answer::MAX_ANSWER_TOKENS],
    pub len: u8,
    pub target_sol_pct: u8,
    pub _pad: [u8; 2],
}

/// Token tables for rendering numbers and parsing answers. Frozen with its template.
#[account(zero_copy)]
#[repr(C)]
pub struct Tables {
    pub template: Pubkey,
    /// Token ids of "0".."9", "00".."99", "000".."999" (see fp_core::render::digit_index).
    pub digits: [u32; fp_core::render::DIGIT_TABLE_LEN],
    pub dot_token: u32,
    pub answers: [AnswerPod; MAX_ANSWERS],
    pub answers_len: u8,
    pub _pad: [u8; 3],
}

impl Tables {
    pub fn answer_specs(&self) -> Vec<fp_core::answer::AnswerSpec> {
        self.answers[..self.answers_len as usize]
            .iter()
            .map(|a| fp_core::answer::AnswerSpec { tokens: a.tokens, len: a.len, target_sol_pct: a.target_sol_pct })
            .collect()
    }
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct VaultParams {
    pub pyth_feed_id: [u8; 32],
    pub prover: Pubkey,
    pub epoch_secs: u32,
    pub snapshot_window_secs: u32,
    pub attest_secs: u32,
    pub execute_secs: u32,
    pub timelock_secs: u32,
    pub max_price_age_secs: u32,
    pub max_move_bps: u16,
    pub max_slippage_bps: u16,
    pub max_conf_bps: u16,
    pub price_step_cents: u32,
    pub min_trade_micro: u64,
    pub job_fee_lamports: u64,
    pub min_first_deposit: u64,
}

/// Shares minted to the dead account on the first deposit and never withdrawable. This makes the
/// classic "first depositor inflates the share price by donating" attack cost ~1e6× what it steals.
pub const DEAD_SHARES: u64 = 1_000_000;

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct AnswerArg {
    pub tokens: Vec<u32>,
    pub target_sol_pct: u8,
}
