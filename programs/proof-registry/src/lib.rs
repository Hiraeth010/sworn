//! proof-registry: Layer 1 of the verifiable AI agent network.
//!
//! - Models: which committed models may be used (FlashProve commitment ID + pinned config files).
//! - Provers: bonded GPU operators.
//! - Jobs: a requester (e.g. a vault PDA) posts a prompt; a bonded prover attests a reply plus the
//!   hash and location of its FlashProve proof. The program computes the exact request-file hash
//!   that `cp_verify` must accept, so challengers need nothing but chain data and the proof.
//! - Disputes: anyone can challenge an attestation inside the window. Staked verifiers (anyone who
//!   stakes SOL) run `cp_verify` off-chain and vote, weighted by stake: a side wins at a
//!   supermajority of all stake (snapshotted when the challenge opens). The loser pays: a bad
//!   prover is slashed, a wrong challenger loses its bond, and a share of that goes to the voters
//!   who were right. Voters who were wrong lose part of their stake (burned).
//!
//! Not yet: fee escrow (x402/USDC), open job claiming, interactive bisection, Groth16 wrapping.

use anchor_lang::prelude::*;
use anchor_lang::solana_program::hash::hash;

declare_id!("2K6xEPgBmr9BpRHv1LPLZszDupHnytNzWqB7QKUBeBR4");

/// Slashed verifier stake goes here: lamports sent to the incinerator are removed from supply.
pub const INCINERATOR: Pubkey = anchor_lang::solana_program::pubkey!("1nc1nerator11111111111111111111111111111111");

/// Challenge outcomes.
pub mod outcome {
    pub const OPEN: u8 = 0;
    pub const VALID: u8 = 1;
    pub const INVALID: u8 = 2;
    pub const VOIDED: u8 = 3;
}

pub const MAX_COMMITTEE: usize = 5;
pub const MAX_REPLY: usize = 32;
pub const MAX_END_TOKENS: usize = 4;

/// Job status values.
pub mod status {
    pub const POSTED: u8 = 0;
    pub const ATTESTED: u8 = 1;
    pub const CHALLENGED: u8 = 2;
    pub const FINAL: u8 = 3;
    pub const REJECTED: u8 = 4;
    pub const EXPIRED: u8 = 5;
    /// The committee didn't settle a challenge in time. No slash; bond and fee are refunded.
    pub const VOIDED: u8 = 6;
}

/// Acceptance policy pinned by a model. Only exact match is accepted in the MVP.
pub const POLICY_EXACT: u8 = 0;

#[program]
pub mod proof_registry {
    use super::*;

    pub fn init_config(ctx: Context<InitConfig>, p: ConfigParams) -> Result<()> {
        p.validate()?;
        let c = &mut ctx.accounts.config;
        c.admin = ctx.accounts.admin.key();
        c.challenge_secs = p.challenge_secs;
        c.min_bond = p.min_bond;
        c.challenge_bond = p.challenge_bond;
        c.slash_bps = p.slash_bps;
        c.unbond_secs = p.unbond_secs;
        c.dispute_secs = p.dispute_secs;
        c.committee = [Pubkey::default(); MAX_COMMITTEE];
        c.bump = ctx.bumps.config;
        Ok(())
    }

    /// Create the staked verifier set. The admin sets only its parameters, never who votes.
    pub fn init_verifier_set(ctx: Context<InitVerifierSet>, p: VerifierParams) -> Result<()> {
        p.validate()?;
        let v = &mut ctx.accounts.verifier_set;
        v.bump = ctx.bumps.verifier_set;
        v.set(&p);
        Ok(())
    }

    pub fn update_verifier_set(ctx: Context<UpdateVerifierSet>, p: VerifierParams) -> Result<()> {
        p.validate()?;
        ctx.accounts.verifier_set.set(&p);
        Ok(())
    }

    /// Anyone becomes a verifier by staking at least `min_stake` lamports.
    pub fn register_verifier(ctx: Context<RegisterVerifier>, stake: u64) -> Result<()> {
        let set = &mut ctx.accounts.verifier_set;
        require!(stake >= set.min_stake, RegistryError::BondTooSmall);
        move_in(&ctx.accounts.authority, &ctx.accounts.verifier.to_account_info(), &ctx.accounts.system_program, stake)?;
        let v = &mut ctx.accounts.verifier;
        v.authority = ctx.accounts.authority.key();
        v.stake = stake;
        v.since = Clock::get()?.unix_timestamp;
        v.bump = ctx.bumps.verifier;
        set.total_stake = set.total_stake.checked_add(stake).ok_or(RegistryError::Overflow)?;
        set.count += 1;
        emit!(VerifierStaked { verifier: v.authority, stake: v.stake });
        Ok(())
    }

    pub fn add_verifier_stake(ctx: Context<VerifierSelf>, amount: u64) -> Result<()> {
        require!(ctx.accounts.verifier.unbond_at == 0, RegistryError::Unbonding);
        move_in(&ctx.accounts.authority, &ctx.accounts.verifier.to_account_info(), &ctx.accounts.system_program, amount)?;
        let v = &mut ctx.accounts.verifier;
        v.stake = v.stake.checked_add(amount).ok_or(RegistryError::Overflow)?;
        // New stake must not swing disputes that are already open: vote only on later ones.
        v.since = Clock::get()?.unix_timestamp;
        let set = &mut ctx.accounts.verifier_set;
        set.total_stake = set.total_stake.checked_add(amount).ok_or(RegistryError::Overflow)?;
        emit!(VerifierStaked { verifier: v.authority, stake: v.stake });
        Ok(())
    }

    /// Stop voting and start the unbonding wait. The stake leaves the total at once.
    pub fn unbond_verifier(ctx: Context<VerifierSelf>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let v = &mut ctx.accounts.verifier;
        require!(v.unbond_at == 0, RegistryError::Unbonding);
        v.unbond_at = now + ctx.accounts.config.unbond_secs as i64;
        let set = &mut ctx.accounts.verifier_set;
        set.total_stake = set.total_stake.saturating_sub(v.stake);
        set.count = set.count.saturating_sub(1);
        Ok(())
    }

    /// After the wait, and once every vote is settled: close the verifier, stake and rent back.
    pub fn withdraw_verifier(ctx: Context<WithdrawVerifier>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let v = &ctx.accounts.verifier;
        require!(v.unbond_at != 0 && now >= v.unbond_at, RegistryError::StillBonded);
        require!(v.open_votes == 0, RegistryError::OpenJobs);
        Ok(())
    }

    /// Register a committed model. Write-once. For a public-weights commitment anyone can rebuild
    /// `commitment_id` from the weights and the published seed (FlashProve examples/maverick).
    pub fn register_model(ctx: Context<RegisterModel>, a: ModelArgs) -> Result<()> {
        require!(a.window as usize == fp_core::WINDOW, RegistryError::UnsupportedWindow);
        require!(a.policy == POLICY_EXACT, RegistryError::UnsupportedPolicy);
        require!(a.end_tokens.iter().any(|&t| t != 0), RegistryError::NoEndToken);
        let m = &mut ctx.accounts.model;
        m.commitment_id = a.commitment_id;
        m.config_hash = a.config_hash;
        m.ivk_key_hash = a.ivk_key_hash;
        m.weights_manifest_hash = a.weights_manifest_hash;
        m.flashprove_version = a.flashprove_version;
        m.window = a.window;
        m.policy = a.policy;
        m.end_tokens = a.end_tokens;
        m.files_uri = a.files_uri;
        m.active = true;
        m.registered_by = ctx.accounts.admin.key();
        m.bump = ctx.bumps.model;
        Ok(())
    }

    pub fn set_model_active(ctx: Context<SetModelActive>, active: bool) -> Result<()> {
        ctx.accounts.model.active = active;
        Ok(())
    }

    pub fn register_prover(ctx: Context<RegisterProver>, bond: u64) -> Result<()> {
        require!(bond >= ctx.accounts.config.min_bond, RegistryError::BondTooSmall);
        let p = &mut ctx.accounts.prover;
        p.authority = ctx.accounts.authority.key();
        p.bump = ctx.bumps.prover;
        move_in(&ctx.accounts.authority, &ctx.accounts.prover.to_account_info(), &ctx.accounts.system_program, bond)?;
        ctx.accounts.prover.bond = bond;
        Ok(())
    }

    pub fn add_bond(ctx: Context<ProverSelf>, amount: u64) -> Result<()> {
        move_in(&ctx.accounts.authority, &ctx.accounts.prover.to_account_info(), &ctx.accounts.system_program, amount)?;
        let p = &mut ctx.accounts.prover;
        p.bond = p.bond.checked_add(amount).ok_or(RegistryError::Overflow)?;
        Ok(())
    }

    /// Start unbonding. The prover can't attest while unbonding.
    pub fn request_unbond(ctx: Context<ProverSelf>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        ctx.accounts.prover.unbond_at = now + ctx.accounts.config.unbond_secs as i64;
        Ok(())
    }

    pub fn withdraw_bond(ctx: Context<ProverSelf>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let p = &mut ctx.accounts.prover;
        require!(p.unbond_at != 0 && now >= p.unbond_at, RegistryError::StillBonded);
        require!(p.open_jobs == 0, RegistryError::OpenJobs);
        let amount = p.bond;
        p.bond = 0;
        p.unbond_at = 0;
        move_out(&p.to_account_info(), &ctx.accounts.authority.to_account_info(), amount)?;
        Ok(())
    }

    /// Post a job. `requester` signs (a wallet, or a program PDA through CPI) and owns the result.
    /// `assigned_prover` = default means any bonded prover may attest. `fee_lamports` is escrowed
    /// in the job from `payer`: paid to the prover when the job is final, refunded to `payer` when
    /// it is rejected, expired or voided.
    pub fn post_job(
        ctx: Context<PostJob>,
        job_id: u64,
        prompt: Vec<u32>,
        max_reply: u16,
        attest_secs: u32,
        assigned_prover: Pubkey,
        fee_lamports: u64,
    ) -> Result<()> {
        require!(ctx.accounts.model.active, RegistryError::ModelInactive);
        require!(!prompt.is_empty(), RegistryError::BadPrompt);
        require!(max_reply as usize >= 1 && max_reply as usize <= MAX_REPLY, RegistryError::BadReplyLimit);
        require!(prompt.len() + max_reply as usize <= fp_core::WINDOW, RegistryError::BadPrompt);
        let now = Clock::get()?.unix_timestamp;
        let mut j = ctx.accounts.job.load_init()?;
        j.requester = ctx.accounts.requester.key();
        j.model = ctx.accounts.model.key();
        j.assigned_prover = assigned_prover;
        j.job_id = job_id;
        j.created_ts = now;
        j.attest_deadline = now + attest_secs as i64;
        j.prompt_len = prompt.len() as u16;
        j.max_reply = max_reply;
        j.status = status::POSTED;
        j.bump = ctx.bumps.job;
        j.prompt[..prompt.len()].copy_from_slice(&prompt);
        j.fee_payer = ctx.accounts.payer.key();
        j.fee_lamports = fee_lamports;
        let requester = j.requester;
        let model = j.model;
        drop(j);
        move_in(&ctx.accounts.payer, &ctx.accounts.job.to_account_info(), &ctx.accounts.system_program, fee_lamports)?;
        emit!(JobPosted { job: ctx.accounts.job.key(), requester, model, job_id, fee_lamports });
        Ok(())
    }

    /// A bonded prover attests a reply. The program builds the 4,104-byte request file
    /// (prompt ‖ reply ‖ fill, r, e) and stores its sha256: the proof must verify against exactly it.
    pub fn attest(ctx: Context<Attest>, reply: Vec<u32>, proof_sha256: [u8; 32], proof_uri: [u8; 64]) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let cfg = &ctx.accounts.config;
        let prover = &mut ctx.accounts.prover;
        require!(prover.unbond_at == 0, RegistryError::Unbonding);
        require!(prover.bond >= cfg.min_bond, RegistryError::BondTooSmall);

        let mut j = ctx.accounts.job.load_mut()?;
        require!(j.status == status::POSTED, RegistryError::WrongStatus);
        require!(now <= j.attest_deadline, RegistryError::TooLate);
        require!(
            j.assigned_prover == Pubkey::default() || j.assigned_prover == prover.authority,
            RegistryError::NotAssigned
        );
        require!(!reply.is_empty() && reply.len() <= j.max_reply as usize, RegistryError::BadReplyLimit);

        let prompt = &j.prompt[..j.prompt_len as usize];
        let bytes = fp_core::request_bytes(prompt, &reply, &ctx.accounts.model.end_tokens)
            .map_err(|_| error!(RegistryError::BadReply))?;
        j.request_hash = hash(&bytes).to_bytes();
        j.reply = [0; MAX_REPLY];
        j.reply[..reply.len()].copy_from_slice(&reply);
        j.reply_len = reply.len() as u16;
        j.proof_sha256 = proof_sha256;
        j.proof_uri = proof_uri;
        j.prover = prover.authority;
        j.attested_ts = now;
        j.challenge_end = now + cfg.challenge_secs as i64;
        j.status = status::ATTESTED;
        prover.open_jobs += 1;
        emit!(Attested { job: ctx.accounts.job.key(), prover: prover.authority, request_hash: j.request_hash, proof_sha256 });
        Ok(())
    }

    /// Challenge an attestation inside its window, posting `challenge_bond` lamports.
    pub fn challenge(ctx: Context<OpenChallenge>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let mut j = ctx.accounts.job.load_mut()?;
        require!(j.status == status::ATTESTED, RegistryError::WrongStatus);
        require!(now < j.challenge_end, RegistryError::TooLate);
        j.status = status::CHALLENGED;
        let bond = ctx.accounts.config.challenge_bond;
        let ch = &mut ctx.accounts.challenge;
        ch.job = ctx.accounts.job.key();
        ch.challenger = ctx.accounts.challenger.key();
        ch.bond = bond;
        ch.opened_ts = now;
        ch.total_stake = ctx.accounts.verifier_set.total_stake;
        ch.bump = ctx.bumps.challenge;
        move_in(&ctx.accounts.challenger, &ctx.accounts.challenge.to_account_info(), &ctx.accounts.system_program, bond)?;
        emit!(Challenged { job: ctx.accounts.job.key(), challenger: ctx.accounts.challenger.key() });
        Ok(())
    }

    /// A staked verifier votes on a challenged attestation after running `cp_verify`.
    /// `valid` = the proof at `proof_uri` hashes to `proof_sha256` and `cp_verify` accepts it against
    /// `request_hash`'s file, the model's commitment ID and pinned config (see docs). Weighted by
    /// stake; only stake that was in place before the challenge opened counts.
    pub fn vote(ctx: Context<Vote>, valid: bool) -> Result<()> {
        let set_quorum = ctx.accounts.verifier_set.quorum_bps as u128;
        let reward_bps = ctx.accounts.verifier_set.reward_bps as u128;
        let v = &mut ctx.accounts.verifier;
        let ch = &mut ctx.accounts.challenge;
        require!(ch.outcome == outcome::OPEN, RegistryError::WrongStatus);
        require!(v.unbond_at == 0 && v.stake > 0, RegistryError::NotCommittee);
        require!(v.since < ch.opened_ts, RegistryError::NotCommittee);
        let r = &mut ctx.accounts.vote_record;
        r.challenge = ch.key();
        r.voter = v.authority;
        r.valid = valid;
        r.stake = v.stake;
        r.bump = ctx.bumps.vote_record;
        ch.records += 1;
        v.open_votes += 1;
        v.votes += 1;
        if valid {
            ch.votes_valid = ch.votes_valid.saturating_add(1);
            ch.stake_valid += v.stake;
        } else {
            ch.votes_invalid = ch.votes_invalid.saturating_add(1);
            ch.stake_invalid += v.stake;
        }

        let job_ai = ctx.accounts.job.to_account_info();
        let mut j = ctx.accounts.job.load_mut()?;
        require!(j.status == status::CHALLENGED, RegistryError::WrongStatus);
        require!(ctx.accounts.prover.authority == j.prover, RegistryError::WrongProver);
        require_keys_eq!(ctx.accounts.challenger.key(), ch.challenger, RegistryError::WrongChallenger);
        require_keys_eq!(ctx.accounts.prover_authority.key(), j.prover, RegistryError::WrongPayee);
        require_keys_eq!(ctx.accounts.fee_payer.key(), j.fee_payer, RegistryError::WrongPayee);

        let reached = |side: u64| ch.total_stake > 0 && (side as u128) * 10_000 >= set_quorum * ch.total_stake as u128;
        let prover = &mut ctx.accounts.prover;
        let cfg = &ctx.accounts.config;
        if reached(ch.stake_valid) {
            // Honest proof: the challenger's bond goes to the prover (less the voters' reward), the fee to the prover.
            ch.outcome = outcome::VALID;
            ch.resolved = true;
            ch.right_stake = ch.stake_valid;
            j.status = status::FINAL;
            prover.open_jobs -= 1;
            prover.jobs_done += 1;
            let b = ch.bond;
            let reward = ((b as u128 * reward_bps) / 10_000) as u64;
            ch.pot = reward; // stays in the challenge account for the voters
            move_out(&ch.to_account_info(), &prover.to_account_info(), b - reward)?;
            prover.bond = prover.bond.saturating_add(b - reward);
            release_fee(&job_ai, &ctx.accounts.prover_authority, &mut j)?;
            emit!(Resolved { job: ctx.accounts.job.key(), valid: true });
        } else if reached(ch.stake_invalid) {
            // Bad proof: slash the prover (the voters' reward kept aside, the rest to the challenger),
            // return the challenger's bond, refund the fee.
            ch.outcome = outcome::INVALID;
            ch.resolved = true;
            ch.right_stake = ch.stake_invalid;
            j.status = status::REJECTED;
            prover.open_jobs -= 1;
            let slash = ((prover.bond as u128 * cfg.slash_bps as u128) / 10_000) as u64;
            let reward = ((slash as u128 * reward_bps) / 10_000) as u64;
            prover.bond -= slash;
            prover.slashed_total = prover.slashed_total.saturating_add(slash);
            move_out(&prover.to_account_info(), &ctx.accounts.challenger, slash - reward)?;
            move_out(&prover.to_account_info(), &ch.to_account_info(), reward)?;
            ch.pot = reward;
            let b = ch.bond;
            move_out(&ch.to_account_info(), &ctx.accounts.challenger, b)?;
            release_fee(&job_ai, &ctx.accounts.fee_payer, &mut j)?;
            emit!(Resolved { job: ctx.accounts.job.key(), valid: false });
        }
        Ok(())
    }

    /// After a dispute ends, settle one vote: a voter on the winning side gets its stake-weighted
    /// share of the reward; a voter on the losing side loses `slash_bps` of its stake (burned).
    /// Voided disputes cost and pay nothing. Closes the vote record. Permissionless.
    pub fn settle_vote(ctx: Context<SettleVote>) -> Result<()> {
        let ch = &ctx.accounts.challenge;
        require!(ch.outcome != outcome::OPEN, RegistryError::WrongStatus);
        let r = &ctx.accounts.vote_record;
        let v = &mut ctx.accounts.verifier;
        let set = &mut ctx.accounts.verifier_set;
        v.open_votes = v.open_votes.saturating_sub(1);
        ctx.accounts.challenge.settled += 1;
        let ch = &ctx.accounts.challenge;
        if ch.outcome == outcome::VOIDED {
            return Ok(());
        }
        let right = (ch.outcome == outcome::VALID) == r.valid;
        if right {
            let share = if ch.right_stake == 0 { 0 } else { ((ch.pot as u128 * r.stake as u128) / ch.right_stake as u128) as u64 };
            move_out(&ctx.accounts.challenge.to_account_info(), &ctx.accounts.authority, share)?;
            emit!(VoteSettled { voter: r.voter, right: true, lamports: share });
        } else {
            let slash = ((v.stake as u128 * set.slash_bps as u128) / 10_000) as u64;
            v.stake -= slash;
            v.wrong_votes += 1;
            v.slashed_total = v.slashed_total.saturating_add(slash);
            if v.unbond_at == 0 {
                set.total_stake = set.total_stake.saturating_sub(slash);
            }
            move_out(&v.to_account_info(), &ctx.accounts.incinerator, slash)?;
            emit!(VoteSettled { voter: r.voter, right: false, lamports: slash });
        }
        Ok(())
    }

    /// The verifiers didn't reach a verdict within `dispute_secs` of the challenge. Nobody is
    /// slashed: the challenger's bond and the fee are refunded, the prover's job is released, and
    /// the job is VOIDED (a vault treats it as HOLD). Permissionless.
    pub fn timeout_challenge(ctx: Context<TimeoutChallenge>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let ch = &mut ctx.accounts.challenge;
        require!(!ch.resolved, RegistryError::WrongStatus);
        require!(now >= ch.opened_ts + ctx.accounts.config.dispute_secs as i64, RegistryError::TooEarly);
        require_keys_eq!(ctx.accounts.challenger.key(), ch.challenger, RegistryError::WrongChallenger);
        let job_ai = ctx.accounts.job.to_account_info();
        let mut j = ctx.accounts.job.load_mut()?;
        require!(j.status == status::CHALLENGED, RegistryError::WrongStatus);
        require!(ctx.accounts.prover.authority == j.prover, RegistryError::WrongProver);
        require_keys_eq!(ctx.accounts.fee_payer.key(), j.fee_payer, RegistryError::WrongPayee);
        ch.resolved = true;
        ch.outcome = outcome::VOIDED;
        j.status = status::VOIDED;
        ctx.accounts.prover.open_jobs -= 1;
        let b = ch.bond;
        move_out(&ch.to_account_info(), &ctx.accounts.challenger, b)?;
        release_fee(&job_ai, &ctx.accounts.fee_payer, &mut j)?;
        emit!(DisputeTimedOut { job: ctx.accounts.job.key() });
        Ok(())
    }

    /// Once a dispute is over and every vote is settled, close the challenge; its rent (and any
    /// rounding dust left from the reward) goes back to the challenger, who paid it.
    pub fn close_challenge(ctx: Context<CloseChallenge>) -> Result<()> {
        let ch = &ctx.accounts.challenge;
        require!(ch.outcome != outcome::OPEN, RegistryError::WrongStatus);
        require!(ch.settled == ch.records, RegistryError::NotClosable);
        Ok(())
    }

    /// After an unchallenged window, the attestation is final and the prover is paid.
    pub fn finalize(ctx: Context<Finalize>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let job_ai = ctx.accounts.job.to_account_info();
        let mut j = ctx.accounts.job.load_mut()?;
        require!(j.status == status::ATTESTED, RegistryError::WrongStatus);
        require!(now >= j.challenge_end, RegistryError::TooEarly);
        require!(ctx.accounts.prover.authority == j.prover, RegistryError::WrongProver);
        require_keys_eq!(ctx.accounts.prover_authority.key(), j.prover, RegistryError::WrongPayee);
        j.status = status::FINAL;
        release_fee(&job_ai, &ctx.accounts.prover_authority, &mut j)?;
        let p = &mut ctx.accounts.prover;
        p.open_jobs -= 1;
        p.jobs_done += 1;
        Ok(())
    }

    /// No attestation by the deadline: the fee goes back. TODO: penalise an assigned prover.
    pub fn expire(ctx: Context<Expire>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let job_ai = ctx.accounts.job.to_account_info();
        let mut j = ctx.accounts.job.load_mut()?;
        require!(j.status == status::POSTED, RegistryError::WrongStatus);
        require!(now > j.attest_deadline, RegistryError::TooEarly);
        require_keys_eq!(ctx.accounts.fee_payer.key(), j.fee_payer, RegistryError::WrongPayee);
        j.status = status::EXPIRED;
        release_fee(&job_ai, &ctx.accounts.fee_payer, &mut j)?;
        Ok(())
    }

    /// Close a finished job (final, rejected, expired or voided; its fee already paid out) and
    /// return its rent to whoever paid for it. Only the requester can close: it decides when it no
    /// longer needs the record, so nobody else can delete a result before the requester has read it.
    /// The job's events stay in the transaction history.
    pub fn close_job(ctx: Context<CloseJob>) -> Result<()> {
        let j = ctx.accounts.job.load()?;
        require!(
            matches!(j.status, status::FINAL | status::REJECTED | status::EXPIRED | status::VOIDED),
            RegistryError::WrongStatus
        );
        require!(j.fee_lamports == 0, RegistryError::WrongStatus);
        require_keys_eq!(ctx.accounts.requester.key(), j.requester, RegistryError::WrongRequester);
        require_keys_eq!(ctx.accounts.rent_to.key(), j.fee_payer, RegistryError::WrongPayee);
        emit!(JobClosed { job: ctx.accounts.job.key(), requester: j.requester, job_id: j.job_id });
        Ok(())
    }
}

// ---------- helpers ----------

fn move_in<'info>(from: &Signer<'info>, to: &AccountInfo<'info>, sys: &Program<'info, System>, amount: u64) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    anchor_lang::system_program::transfer(
        CpiContext::new(sys.to_account_info(), anchor_lang::system_program::Transfer { from: from.to_account_info(), to: to.clone() }),
        amount,
    )
}

/// Move lamports out of an account this program owns.
fn move_out(from: &AccountInfo, to: &AccountInfo, amount: u64) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    **from.try_borrow_mut_lamports()? = from.lamports().checked_sub(amount).ok_or(RegistryError::Overflow)?;
    **to.try_borrow_mut_lamports()? = to.lamports().checked_add(amount).ok_or(RegistryError::Overflow)?;
    Ok(())
}

/// Pay out a job's escrowed fee (once) and zero it.
fn release_fee(job: &AccountInfo, to: &AccountInfo, j: &mut Job) -> Result<()> {
    let fee = j.fee_lamports;
    j.fee_lamports = 0;
    move_out(job, to, fee)
}

// ---------- state ----------

#[account]
#[derive(InitSpace)]
pub struct Config {
    pub admin: Pubkey,
    pub committee: [Pubkey; MAX_COMMITTEE],
    pub committee_len: u8,
    pub threshold: u8,
    pub challenge_secs: u32,
    pub unbond_secs: u32,
    /// How long the committee has to settle a challenge before anyone can void it.
    pub dispute_secs: u32,
    pub min_bond: u64,
    pub challenge_bond: u64,
    pub slash_bps: u16,
    pub bump: u8,
}

#[account]
#[derive(InitSpace)]
pub struct Model {
    pub commitment_id: [u8; 32],
    /// sha256(policy.txt ‖ KL.bin ‖ layout.txt): the three config files verifiers must hold.
    pub config_hash: [u8; 32],
    /// sha256(ivk/key.bin).
    pub ivk_key_hash: [u8; 32],
    /// sha256 of the weights' checksum list (examples/maverick/weights.sha256).
    pub weights_manifest_hash: [u8; 32],
    /// FlashProve release, e.g. "0.16.0", zero-padded.
    pub flashprove_version: [u8; 16],
    pub window: u16,
    pub policy: u8,
    /// End-token ids from generation_config.json; 0 = unused slot.
    pub end_tokens: [u32; MAX_END_TOKENS],
    /// Arweave id of a tarball of the public files (config + ivk).
    pub files_uri: [u8; 64],
    pub active: bool,
    pub registered_by: Pubkey,
    pub bump: u8,
}

#[account]
#[derive(InitSpace)]
pub struct Prover {
    pub authority: Pubkey,
    pub bond: u64,
    pub open_jobs: u32,
    pub unbond_at: i64,
    pub jobs_done: u64,
    pub slashed_total: u64,
    pub bump: u8,
}

#[account(zero_copy)]
#[repr(C)]
pub struct Job {
    pub requester: Pubkey,
    pub model: Pubkey,
    /// Prover authority that attested.
    pub prover: Pubkey,
    pub assigned_prover: Pubkey,
    /// Who escrowed the fee, and gets it back if the job doesn't finish.
    pub fee_payer: Pubkey,
    pub request_hash: [u8; 32],
    pub proof_sha256: [u8; 32],
    pub proof_uri: [u8; 64],
    pub job_id: u64,
    /// Escrowed in this account's lamports until released.
    pub fee_lamports: u64,
    pub created_ts: i64,
    pub attest_deadline: i64,
    pub attested_ts: i64,
    pub challenge_end: i64,
    pub prompt_len: u16,
    pub max_reply: u16,
    pub reply_len: u16,
    pub status: u8,
    pub bump: u8,
    pub reply: [u32; MAX_REPLY],
    pub prompt: [u32; fp_core::WINDOW],
}

impl Job {
    pub fn reply(&self) -> &[u32] {
        &self.reply[..self.reply_len as usize]
    }
}

#[account]
#[derive(InitSpace)]
pub struct Challenge {
    pub job: Pubkey,
    pub challenger: Pubkey,
    pub bond: u64,
    pub opened_ts: i64,
    pub votes_valid: u8,
    pub votes_invalid: u8,
    pub voted: u8,
    pub resolved: bool,
    pub bump: u8,
    /// Staked-verifier voting: total stake when the challenge opened, stake per side, the outcome,
    /// the reward kept for the right side's voters, and that side's stake.
    pub total_stake: u64,
    pub stake_valid: u64,
    pub stake_invalid: u64,
    pub outcome: u8,
    pub pot: u64,
    pub right_stake: u64,
    /// Vote records made and settled; the challenge closes when they match.
    pub records: u16,
    pub settled: u16,
}

/// The staked verifiers' rules and their total stake.
#[account]
#[derive(InitSpace)]
pub struct VerifierSet {
    pub min_stake: u64,
    /// A side wins at this share of all stake (bps), e.g. 6667 = two thirds.
    pub quorum_bps: u16,
    /// Share of the losing side's forfeit paid to the right voters (bps).
    pub reward_bps: u16,
    /// Share of a wrong voter's stake that is burned (bps).
    pub slash_bps: u16,
    pub total_stake: u64,
    pub count: u32,
    pub bump: u8,
}

impl VerifierSet {
    fn set(&mut self, p: &VerifierParams) {
        self.min_stake = p.min_stake;
        self.quorum_bps = p.quorum_bps;
        self.reward_bps = p.reward_bps;
        self.slash_bps = p.slash_bps;
    }
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct VerifierParams {
    pub min_stake: u64,
    pub quorum_bps: u16,
    pub reward_bps: u16,
    pub slash_bps: u16,
}

impl VerifierParams {
    fn validate(&self) -> Result<()> {
        require!(self.min_stake > 0, RegistryError::BadParams);
        require!(self.quorum_bps > 5_000 && self.quorum_bps <= 10_000, RegistryError::BadParams);
        require!(self.reward_bps <= 10_000 && self.slash_bps <= 10_000, RegistryError::BadParams);
        Ok(())
    }
}

#[account]
#[derive(InitSpace)]
pub struct Verifier {
    pub authority: Pubkey,
    pub stake: u64,
    /// When it registered: only stake older than a challenge votes on it.
    pub since: i64,
    pub unbond_at: i64,
    pub open_votes: u32,
    pub votes: u64,
    pub wrong_votes: u64,
    pub slashed_total: u64,
    pub bump: u8,
}

#[account]
#[derive(InitSpace)]
pub struct VoteRecord {
    pub challenge: Pubkey,
    pub voter: Pubkey,
    pub valid: bool,
    pub stake: u64,
    pub bump: u8,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct ConfigParams {
    pub challenge_secs: u32,
    pub unbond_secs: u32,
    pub dispute_secs: u32,
    pub min_bond: u64,
    pub challenge_bond: u64,
    pub slash_bps: u16,
}

impl ConfigParams {
    fn validate(&self) -> Result<()> {
        require!(self.challenge_secs >= 60 && self.slash_bps <= 10_000 && self.min_bond > 0, RegistryError::BadParams);
        require!(self.dispute_secs >= 600, RegistryError::BadParams);
        Ok(())
    }
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct ModelArgs {
    pub commitment_id: [u8; 32],
    pub config_hash: [u8; 32],
    pub ivk_key_hash: [u8; 32],
    pub weights_manifest_hash: [u8; 32],
    pub flashprove_version: [u8; 16],
    pub window: u16,
    pub policy: u8,
    pub end_tokens: [u32; MAX_END_TOKENS],
    pub files_uri: [u8; 64],
}

// ---------- accounts ----------

#[derive(Accounts)]
pub struct InitConfig<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(init, payer = admin, space = 8 + Config::INIT_SPACE, seeds = [b"config"], bump)]
    pub config: Account<'info, Config>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct AdminOnly<'info> {
    pub admin: Signer<'info>,
    #[account(mut, seeds = [b"config"], bump = config.bump, has_one = admin)]
    pub config: Account<'info, Config>,
}

#[derive(Accounts)]
#[instruction(a: ModelArgs)]
pub struct RegisterModel<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(seeds = [b"config"], bump = config.bump, has_one = admin)]
    pub config: Account<'info, Config>,
    #[account(init, payer = admin, space = 8 + Model::INIT_SPACE, seeds = [b"model", a.commitment_id.as_ref()], bump)]
    pub model: Account<'info, Model>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct SetModelActive<'info> {
    pub admin: Signer<'info>,
    #[account(seeds = [b"config"], bump = config.bump, has_one = admin)]
    pub config: Account<'info, Config>,
    #[account(mut)]
    pub model: Account<'info, Model>,
}

#[derive(Accounts)]
pub struct RegisterProver<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,
    #[account(seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(init, payer = authority, space = 8 + Prover::INIT_SPACE, seeds = [b"prover", authority.key().as_ref()], bump)]
    pub prover: Account<'info, Prover>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct ProverSelf<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,
    #[account(seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(mut, seeds = [b"prover", authority.key().as_ref()], bump = prover.bump, has_one = authority)]
    pub prover: Account<'info, Prover>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
#[instruction(job_id: u64)]
pub struct PostJob<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    pub requester: Signer<'info>,
    pub model: Account<'info, Model>,
    #[account(
        init,
        payer = payer,
        space = 8 + core::mem::size_of::<Job>(),
        seeds = [b"job", requester.key().as_ref(), &job_id.to_le_bytes()],
        bump
    )]
    pub job: AccountLoader<'info, Job>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct CloseJob<'info> {
    pub requester: Signer<'info>,
    #[account(mut, close = rent_to)]
    pub job: AccountLoader<'info, Job>,
    /// CHECK: must equal job.fee_payer, who paid the job's rent.
    #[account(mut)]
    pub rent_to: AccountInfo<'info>,
}

#[derive(Accounts)]
pub struct Attest<'info> {
    pub authority: Signer<'info>,
    #[account(seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(mut, seeds = [b"prover", authority.key().as_ref()], bump = prover.bump, has_one = authority)]
    pub prover: Account<'info, Prover>,
    #[account(constraint = model.key() == job.load()?.model @ RegistryError::WrongModel)]
    pub model: Account<'info, Model>,
    #[account(mut)]
    pub job: AccountLoader<'info, Job>,
}

#[derive(Accounts)]
pub struct OpenChallenge<'info> {
    #[account(mut)]
    pub challenger: Signer<'info>,
    #[account(seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(seeds = [b"verifiers"], bump = verifier_set.bump)]
    pub verifier_set: Account<'info, VerifierSet>,
    #[account(mut)]
    pub job: AccountLoader<'info, Job>,
    #[account(init, payer = challenger, space = 8 + Challenge::INIT_SPACE, seeds = [b"challenge", job.key().as_ref()], bump)]
    pub challenge: Account<'info, Challenge>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct Vote<'info> {
    #[account(mut)]
    pub voter: Signer<'info>,
    #[account(seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(seeds = [b"verifiers"], bump = verifier_set.bump)]
    pub verifier_set: Account<'info, VerifierSet>,
    #[account(mut, seeds = [b"verifier", voter.key().as_ref()], bump = verifier.bump)]
    pub verifier: Account<'info, Verifier>,
    #[account(init, payer = voter, space = 8 + VoteRecord::INIT_SPACE, seeds = [b"vote", challenge.key().as_ref(), voter.key().as_ref()], bump)]
    pub vote_record: Account<'info, VoteRecord>,
    pub system_program: Program<'info, System>,
    #[account(mut)]
    pub job: AccountLoader<'info, Job>,
    #[account(mut, seeds = [b"challenge", job.key().as_ref()], bump = challenge.bump)]
    pub challenge: Account<'info, Challenge>,
    #[account(mut)]
    pub prover: Account<'info, Prover>,
    /// CHECK: must equal challenge.challenger (checked in the handler); receives lamports only.
    #[account(mut)]
    pub challenger: AccountInfo<'info>,
    /// CHECK: must equal job.prover; receives the fee if the proof is upheld.
    #[account(mut)]
    pub prover_authority: AccountInfo<'info>,
    /// CHECK: must equal job.fee_payer; receives the fee back if the proof is rejected.
    #[account(mut)]
    pub fee_payer: AccountInfo<'info>,
}

#[derive(Accounts)]
pub struct InitVerifierSet<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(seeds = [b"config"], bump = config.bump, has_one = admin)]
    pub config: Account<'info, Config>,
    #[account(init, payer = admin, space = 8 + VerifierSet::INIT_SPACE, seeds = [b"verifiers"], bump)]
    pub verifier_set: Account<'info, VerifierSet>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct UpdateVerifierSet<'info> {
    pub admin: Signer<'info>,
    #[account(seeds = [b"config"], bump = config.bump, has_one = admin)]
    pub config: Account<'info, Config>,
    #[account(mut, seeds = [b"verifiers"], bump = verifier_set.bump)]
    pub verifier_set: Account<'info, VerifierSet>,
}

#[derive(Accounts)]
pub struct RegisterVerifier<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,
    #[account(mut, seeds = [b"verifiers"], bump = verifier_set.bump)]
    pub verifier_set: Account<'info, VerifierSet>,
    #[account(init, payer = authority, space = 8 + Verifier::INIT_SPACE, seeds = [b"verifier", authority.key().as_ref()], bump)]
    pub verifier: Account<'info, Verifier>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct VerifierSelf<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,
    #[account(seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(mut, seeds = [b"verifiers"], bump = verifier_set.bump)]
    pub verifier_set: Account<'info, VerifierSet>,
    #[account(mut, seeds = [b"verifier", authority.key().as_ref()], bump = verifier.bump, has_one = authority)]
    pub verifier: Account<'info, Verifier>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct WithdrawVerifier<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,
    #[account(mut, close = authority, seeds = [b"verifier", authority.key().as_ref()], bump = verifier.bump, has_one = authority)]
    pub verifier: Account<'info, Verifier>,
}

#[derive(Accounts)]
pub struct SettleVote<'info> {
    #[account(mut, seeds = [b"verifiers"], bump = verifier_set.bump)]
    pub verifier_set: Account<'info, VerifierSet>,
    #[account(mut)]
    pub challenge: Account<'info, Challenge>,
    #[account(mut, close = authority, has_one = challenge, constraint = vote_record.voter == authority.key() @ RegistryError::WrongPayee)]
    pub vote_record: Account<'info, VoteRecord>,
    #[account(mut, seeds = [b"verifier", authority.key().as_ref()], bump = verifier.bump)]
    pub verifier: Account<'info, Verifier>,
    /// CHECK: the voter (vote_record.voter): receives its reward and the record's rent.
    #[account(mut)]
    pub authority: AccountInfo<'info>,
    /// CHECK: the incinerator; burned stake goes here.
    #[account(mut, address = INCINERATOR)]
    pub incinerator: AccountInfo<'info>,
}

#[derive(Accounts)]
pub struct CloseChallenge<'info> {
    #[account(mut, close = challenger, has_one = challenger)]
    pub challenge: Account<'info, Challenge>,
    /// CHECK: the challenger (has_one); gets the rent back.
    #[account(mut)]
    pub challenger: AccountInfo<'info>,
}

#[derive(Accounts)]
pub struct TimeoutChallenge<'info> {
    #[account(seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, Config>,
    #[account(mut)]
    pub job: AccountLoader<'info, Job>,
    #[account(mut, seeds = [b"challenge", job.key().as_ref()], bump = challenge.bump)]
    pub challenge: Account<'info, Challenge>,
    #[account(mut)]
    pub prover: Account<'info, Prover>,
    /// CHECK: must equal challenge.challenger; gets the bond back.
    #[account(mut)]
    pub challenger: AccountInfo<'info>,
    /// CHECK: must equal job.fee_payer; gets the fee back.
    #[account(mut)]
    pub fee_payer: AccountInfo<'info>,
}

#[derive(Accounts)]
pub struct Finalize<'info> {
    #[account(mut)]
    pub job: AccountLoader<'info, Job>,
    #[account(mut)]
    pub prover: Account<'info, Prover>,
    /// CHECK: must equal job.prover; receives the fee.
    #[account(mut)]
    pub prover_authority: AccountInfo<'info>,
}

#[derive(Accounts)]
pub struct Expire<'info> {
    #[account(mut)]
    pub job: AccountLoader<'info, Job>,
    /// CHECK: must equal job.fee_payer; gets the fee back.
    #[account(mut)]
    pub fee_payer: AccountInfo<'info>,
}

// ---------- events / errors ----------

#[event]
pub struct JobClosed {
    pub job: Pubkey,
    pub requester: Pubkey,
    pub job_id: u64,
}

#[event]
pub struct JobPosted {
    pub job: Pubkey,
    pub requester: Pubkey,
    pub model: Pubkey,
    pub job_id: u64,
    pub fee_lamports: u64,
}

#[event]
pub struct DisputeTimedOut {
    pub job: Pubkey,
}

#[event]
pub struct Attested {
    pub job: Pubkey,
    pub prover: Pubkey,
    pub request_hash: [u8; 32],
    pub proof_sha256: [u8; 32],
}

#[event]
pub struct Challenged {
    pub job: Pubkey,
    pub challenger: Pubkey,
}

#[event]
pub struct Resolved {
    pub job: Pubkey,
    pub valid: bool,
}

#[event]
pub struct VerifierStaked {
    pub verifier: Pubkey,
    pub stake: u64,
}

#[event]
pub struct VoteSettled {
    pub voter: Pubkey,
    pub right: bool,
    pub lamports: u64,
}

#[error_code]
pub enum RegistryError {
    #[msg("bad config params")]
    BadParams,
    #[msg("committee size or threshold invalid")]
    BadCommittee,
    #[msg("only a 1,024-token window is supported")]
    UnsupportedWindow,
    #[msg("only the exact-match policy is supported")]
    UnsupportedPolicy,
    #[msg("model needs at least one end token")]
    NoEndToken,
    #[msg("model is not active")]
    ModelInactive,
    #[msg("bond below minimum")]
    BondTooSmall,
    #[msg("prover is unbonding")]
    Unbonding,
    #[msg("bond still locked")]
    StillBonded,
    #[msg("prover has open jobs")]
    OpenJobs,
    #[msg("prompt empty or too long for the window")]
    BadPrompt,
    #[msg("reply length out of range")]
    BadReplyLimit,
    #[msg("reply must end with exactly one end token")]
    BadReply,
    #[msg("job is not in the right status")]
    WrongStatus,
    #[msg("too late")]
    TooLate,
    #[msg("too early")]
    TooEarly,
    #[msg("job is assigned to another prover")]
    NotAssigned,
    #[msg("model does not match the job")]
    WrongModel,
    #[msg("prover does not match the job")]
    WrongProver,
    #[msg("challenger does not match")]
    WrongChallenger,
    #[msg("signer is not an active verifier that staked before this challenge")]
    NotCommittee,
    #[msg("member already voted")]
    AlreadyVoted,
    #[msg("arithmetic overflow")]
    Overflow,
    #[msg("payout account does not match the job")]
    WrongPayee,
    #[msg("signer is not the job's requester")]
    WrongRequester,
    #[msg("challenge still has unsettled votes")]
    NotClosable,
}
