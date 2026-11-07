//! proven-vault: Layer 2 of the verifiable AI agent network.
//!
//! Anyone can create a vault: a base token (anything with a Pyth feed) against USDC, a strategy
//! written as a locked prompt template, risk limits, and fees. Each epoch:
//!   snapshot  → the program renders the prompt from on-chain state (Pyth + balances + history)
//!               into the template and posts it as a job in proof-registry (vault PDA = requester).
//!   (off-chain) the prover runs the committed model (greedy, integer model), proves the reply with
//!               FlashProve, and attests in proof-registry; anyone may challenge.
//!   settle    → once the job is final, the reply is parsed into a target weight (else HOLD).
//!   execute   → a keeper routes the trade through Jupiter; the program bounds size and price.
//! Deposits are USDC at NAV and closed while an epoch is open; withdrawals are in-kind and always open.
//! Fees are new shares: a management fee (creator + protocol, by time) and a creator performance
//! fee above a high-water mark (the protocol takes a cut), minted at deposits, withdrawals and snapshots.

use anchor_lang::prelude::*;
use anchor_lang::solana_program::{hash::hash, instruction::{AccountMeta, Instruction}, program::invoke_signed, pubkey};
use anchor_spl::token::{self, Burn, Mint, MintTo, Token, TokenAccount, Transfer};
use fp_core::{answer, math, render};
use proof_registry::{program::ProofRegistry, Job, Model};

pub mod pyth;
pub mod state;
use state::*;

declare_id!("C6xWgqzw4K1UMXR5CfhPTDb29Jn1qE7xK3zjPWjT3YVR");

pub const JUPITER_V6: Pubkey = pubkey!("JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4");
/// The program `execute` trades through: Jupiter v6, or, in a `--features devnet` build only, the
/// devnet-swap stand-in (Jupiter isn't deployed on devnet). The post-trade checks are the same.
#[cfg(not(feature = "devnet"))]
pub const SWAP_PROGRAM: Pubkey = JUPITER_V6;
#[cfg(feature = "devnet")]
pub const SWAP_PROGRAM: Pubkey = pubkey!("4Zzt3ekkjiy67ezc9hbbZH2U8iSN8cmb1dWVPemdNoDW");

#[program]
pub mod proven_vault {
    use super::*;

    // ---------------- protocol ----------------

    /// One-time setup of the protocol singleton. Run it in the same deploy as the program.
    pub fn init_protocol(ctx: Context<InitProtocol>, p: ProtocolParams) -> Result<()> {
        check_protocol(&p)?;
        let s = &mut ctx.accounts.protocol;
        s.admin = ctx.accounts.admin.key();
        s.usdc_mint = ctx.accounts.usdc_mint.key();
        s.model = ctx.accounts.model.key();
        s.digits = Pubkey::find_program_address(&[b"digits", s.model.as_ref()], &crate::ID).0;
        s.bump = ctx.bumps.protocol;
        set_protocol(s, &p);
        Ok(())
    }

    /// Change protocol settings. Existing vaults keep the fee rates they were created with.
    pub fn update_protocol(ctx: Context<AdminProtocol>, p: ProtocolParams, new_admin: Pubkey) -> Result<()> {
        check_protocol(&p)?;
        let s = &mut ctx.accounts.protocol;
        set_protocol(s, &p);
        s.admin = new_admin;
        Ok(())
    }

    pub fn create_digits(ctx: Context<CreateDigits>) -> Result<()> {
        ctx.accounts.digits.load_init()?.model = ctx.accounts.model.key();
        Ok(())
    }

    pub fn write_digits(ctx: Context<EditDigits>, offset: u16, tokens: Vec<u32>, dot_token: u32) -> Result<()> {
        let mut d = ctx.accounts.digits.load_mut()?;
        require!(d.frozen == 0, VaultError::Frozen);
        let end = offset as usize + tokens.len();
        require!(end <= render::DIGIT_TABLE_LEN, VaultError::BadTables);
        d.digits[offset as usize..end].copy_from_slice(&tokens);
        d.dot_token = dot_token;
        Ok(())
    }

    pub fn freeze_digits(ctx: Context<EditDigits>) -> Result<()> {
        let mut d = ctx.accounts.digits.load_mut()?;
        require!(d.dot_token != 0 && d.digits.iter().all(|&x| x != 0), VaultError::BadTables);
        d.frozen = 1;
        Ok(())
    }

    // ---------------- vault setup (creator) ----------------

    pub fn init_vault(ctx: Context<InitVault>, vault_id: u64, p: VaultParams) -> Result<()> {
        let pr = &ctx.accounts.protocol;
        require!(p.epoch_secs >= 600 && p.epoch_secs >= pr.min_epoch_secs, VaultError::BadParams);
        require!(p.timelock_secs >= 2 * p.epoch_secs, VaultError::BadParams);
        require!(p.max_move_bps <= 10_000 && p.max_slippage_bps <= pr.max_slippage_bps && p.max_conf_bps <= 1_000, VaultError::BadParams);
        require!(p.price_step >= 1 && p.price_decimals <= 12 && p.attest_secs >= 60 && p.execute_secs >= 60, VaultError::BadParams);
        require!(p.snapshot_window_secs >= 5 && p.snapshot_window_secs < p.epoch_secs, VaultError::BadParams);
        require!(p.min_first_deposit > DEAD_SHARES, VaultError::BadParams);
        require!(p.creator_mgmt_bps <= pr.max_creator_mgmt_bps && p.creator_perf_bps <= pr.max_creator_perf_bps, VaultError::FeeTooHigh);
        require_keys_neq!(ctx.accounts.base_mint.key(), ctx.accounts.usdc_mint.key(), VaultError::BadParams);
        {
            let d = ctx.accounts.digits.load()?;
            require!(d.frozen == 1 && d.model == ctx.accounts.model.key(), VaultError::BadTables);
        }

        let now = Clock::get()?.unix_timestamp;
        let v = &mut ctx.accounts.vault;
        v.creator = ctx.accounts.creator.key();
        v.vault_id = vault_id;
        v.name = p.name;
        v.model = ctx.accounts.model.key();
        v.digits = ctx.accounts.digits.key();
        v.share_mint = ctx.accounts.share_mint.key();
        v.usdc_mint = ctx.accounts.usdc_mint.key();
        v.base_mint = ctx.accounts.base_mint.key();
        v.base_decimals = ctx.accounts.base_mint.decimals;
        v.usdc_vault = ctx.accounts.usdc_vault.key();
        v.base_vault = ctx.accounts.base_vault.key();
        v.pyth_feed_id = p.pyth_feed_id;
        v.prover = pr.prover;
        v.genesis_ts = now;
        v.epoch_secs = p.epoch_secs;
        v.snapshot_window_secs = p.snapshot_window_secs;
        v.attest_secs = p.attest_secs;
        v.execute_secs = p.execute_secs;
        v.timelock_secs = p.timelock_secs;
        v.max_price_age_secs = p.max_price_age_secs;
        v.max_move_bps = p.max_move_bps;
        v.max_slippage_bps = p.max_slippage_bps;
        v.max_conf_bps = p.max_conf_bps;
        v.price_decimals = p.price_decimals;
        v.price_step = p.price_step;
        v.min_trade_micro = p.min_trade_micro;
        v.job_fee_lamports = pr.job_fee_lamports;
        v.min_first_deposit = p.min_first_deposit;
        v.max_nav_micro = p.max_nav_micro;
        v.dead_shares = ctx.accounts.dead_shares.key();
        v.creator_fees = ctx.accounts.creator_fees.key();
        v.protocol_fees = ctx.accounts.protocol_fees.key();
        v.creator_mgmt_bps = p.creator_mgmt_bps;
        v.creator_perf_bps = p.creator_perf_bps;
        v.protocol_mgmt_bps = pr.mgmt_bps;
        v.protocol_perf_cut_bps = pr.perf_cut_bps;
        v.last_fee_ts = now;
        v.next_epoch = 1;
        v.last_target = HOLD;
        v.bump = ctx.bumps.vault;
        v.mint_auth_bump = ctx.bumps.mint_auth;
        let key = v.key();
        let protocol = &mut ctx.accounts.protocol;
        protocol.vaults += 1;
        emit!(VaultCreated { vault: key, creator: v.creator, base_mint: v.base_mint });
        Ok(())
    }

    pub fn create_template(ctx: Context<CreateTemplate>, version: u16) -> Result<()> {
        let mut t = ctx.accounts.template.load_init()?;
        t.vault = ctx.accounts.vault.key();
        t.version = version;
        Ok(())
    }

    /// Write template tokens at `offset`, then set its length and reply limit.
    pub fn write_template(ctx: Context<EditTemplate>, offset: u16, tokens: Vec<u32>, len: u16, max_reply: u8) -> Result<()> {
        let mut t = ctx.accounts.template.load_mut()?;
        require!(t.frozen == 0, VaultError::Frozen);
        let end = offset as usize + tokens.len();
        require!(end <= fp_core::WINDOW && len as usize <= fp_core::WINDOW, VaultError::TemplateTooLong);
        t.tokens[offset as usize..end].copy_from_slice(&tokens);
        t.len = len;
        t.max_reply = max_reply;
        Ok(())
    }

    pub fn set_answers(ctx: Context<EditTemplate>, answers: Vec<AnswerArg>) -> Result<()> {
        let mut t = ctx.accounts.template.load_mut()?;
        require!(t.frozen == 0, VaultError::Frozen);
        require!(!answers.is_empty() && answers.len() <= MAX_ANSWERS, VaultError::BadTables);
        for (i, a) in answers.iter().enumerate() {
            require!(!a.tokens.is_empty() && a.tokens.len() <= answer::MAX_ANSWER_TOKENS, VaultError::BadTables);
            require!(a.target_pct <= 100, VaultError::BadTables);
            let mut toks = [0u32; answer::MAX_ANSWER_TOKENS];
            toks[..a.tokens.len()].copy_from_slice(&a.tokens);
            t.answers[i] = AnswerPod { tokens: toks, len: a.tokens.len() as u8, target_pct: a.target_pct, _pad: [0; 2] };
        }
        t.answers_len = answers.len() as u8;
        Ok(())
    }

    /// Freeze the template. The first frozen template becomes active immediately.
    pub fn freeze_template(ctx: Context<EditTemplate>) -> Result<()> {
        {
            let t = ctx.accounts.template.load()?;
            require!(t.frozen == 0, VaultError::Frozen);
            require!(t.len > 0, VaultError::BadTemplate);
            let worst = render::max_rendered_len(&t.tokens[..t.len as usize]).map_err(|_| error!(VaultError::BadTemplate))?;
            require!(worst + t.max_reply as usize <= fp_core::WINDOW, VaultError::TemplateTooLong);
            require!(t.max_reply >= 2 && t.max_reply as usize <= proof_registry::MAX_REPLY, VaultError::BadTemplate);
            require!(t.answers_len > 0, VaultError::BadTables);
            require!(t.answers[..t.answers_len as usize].iter().all(|a| a.len as usize + 1 <= t.max_reply as usize), VaultError::BadTables);
        }
        let h = {
            let ai = ctx.accounts.template.to_account_info();
            let data = ai.try_borrow_data()?;
            hash(&data[8 + 64..]).to_bytes()
        };
        let mut t = ctx.accounts.template.load_mut()?;
        t.hash = h;
        t.frozen = 1;
        let v = &mut ctx.accounts.vault;
        if v.template == Pubkey::default() {
            v.template = ctx.accounts.template.key();
        }
        emit!(TemplateFrozen { vault: v.key(), template: ctx.accounts.template.key(), hash: h });
        Ok(())
    }

    /// Propose a new frozen template. It applies only after the timelock, so depositors can exit first.
    pub fn propose_template(ctx: Context<EditTemplate>) -> Result<()> {
        require!(ctx.accounts.template.load()?.frozen == 1, VaultError::NotFrozen);
        let now = Clock::get()?.unix_timestamp;
        let v = &mut ctx.accounts.vault;
        v.pending_template = ctx.accounts.template.key();
        v.pending_apply_ts = now + v.timelock_secs as i64;
        emit!(TemplateProposed { vault: v.key(), template: v.pending_template, apply_ts: v.pending_apply_ts });
        Ok(())
    }

    pub fn apply_template(ctx: Context<ApplyTemplate>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let v = &mut ctx.accounts.vault;
        require!(v.pending_template != Pubkey::default(), VaultError::NothingPending);
        require!(now >= v.pending_apply_ts, VaultError::Timelocked);
        require!(!v.epoch_open, VaultError::EpochOpen);
        v.template = v.pending_template;
        v.pending_template = Pubkey::default();
        Ok(())
    }

    // ---------------- depositors ----------------

    pub fn deposit(ctx: Context<Deposit>, amount: u64) -> Result<()> {
        let v = &ctx.accounts.vault;
        require!(!v.epoch_open, VaultError::EpochOpen);
        require!(v.template != Pubkey::default(), VaultError::NotFrozen);
        require!(amount > 0, VaultError::ZeroAmount);
        let price = fresh_price(&ctx.accounts.price_update, v)?;
        let nav = math::nav_micro(ctx.accounts.usdc_vault.amount, ctx.accounts.base_vault.amount, v.base_decimals, price);
        if v.max_nav_micro > 0 {
            require!(nav.saturating_add(amount) <= v.max_nav_micro, VaultError::CapReached);
        }
        let now = Clock::get()?.unix_timestamp;
        let fees = FeeAccounts {
            share_mint: ctx.accounts.share_mint.to_account_info(),
            mint_auth: ctx.accounts.mint_auth.to_account_info(),
            creator_fees: ctx.accounts.creator_fees.to_account_info(),
            protocol_fees: ctx.accounts.protocol_fees.to_account_info(),
            token_program: ctx.accounts.token_program.to_account_info(),
        };
        let vk = ctx.accounts.vault.key();
        accrue_fees(&mut ctx.accounts.vault, &vk, &fees, now, ctx.accounts.share_mint.supply, Some(nav))?;
        ctx.accounts.share_mint.reload()?;
        let supply = ctx.accounts.share_mint.supply;
        let shares = math::shares_for_deposit(amount, supply, nav).ok_or(VaultError::Math)?;
        let v = &ctx.accounts.vault;
        // First deposit: a minimum size, and DEAD_SHARES of it locked forever.
        let (user_shares, dead) = if supply == 0 {
            require!(amount >= v.min_first_deposit, VaultError::FirstDepositTooSmall);
            (shares - DEAD_SHARES, DEAD_SHARES)
        } else {
            (shares, 0)
        };
        require!(user_shares > 0, VaultError::ZeroAmount);

        token::transfer(
            CpiContext::new(
                ctx.accounts.token_program.to_account_info(),
                Transfer {
                    from: ctx.accounts.user_usdc.to_account_info(),
                    to: ctx.accounts.usdc_vault.to_account_info(),
                    authority: ctx.accounts.user.to_account_info(),
                },
            ),
            amount,
        )?;
        mint_shares(&fees, &v.key(), v.mint_auth_bump, &ctx.accounts.user_shares.to_account_info(), user_shares)?;
        mint_shares(&fees, &v.key(), v.mint_auth_bump, &ctx.accounts.dead_shares.to_account_info(), dead)?;
        if supply == 0 {
            // Start the high-water mark at the first deposit's NAV per share.
            ctx.accounts.vault.hwm = math::nav_per_share(amount, shares);
        }
        Ok(())
    }

    /// In-kind: burn shares, receive the pro-rata base token and USDC. Always open.
    pub fn withdraw(ctx: Context<Withdraw>, shares: u64) -> Result<()> {
        require!(shares > 0, VaultError::ZeroAmount);
        let now = Clock::get()?.unix_timestamp;
        let fees = FeeAccounts {
            share_mint: ctx.accounts.share_mint.to_account_info(),
            mint_auth: ctx.accounts.mint_auth.to_account_info(),
            creator_fees: ctx.accounts.creator_fees.to_account_info(),
            protocol_fees: ctx.accounts.protocol_fees.to_account_info(),
            token_program: ctx.accounts.token_program.to_account_info(),
        };
        // Management fee only: withdrawals never need the oracle.
        let vk = ctx.accounts.vault.key();
        accrue_fees(&mut ctx.accounts.vault, &vk, &fees, now, ctx.accounts.share_mint.supply, None)?;
        ctx.accounts.share_mint.reload()?;
        let supply = ctx.accounts.share_mint.supply;
        let out_usdc = math::pro_rata(ctx.accounts.usdc_vault.amount, shares, supply);
        let out_base = math::pro_rata(ctx.accounts.base_vault.amount, shares, supply);

        token::burn(
            CpiContext::new(
                ctx.accounts.token_program.to_account_info(),
                Burn {
                    mint: ctx.accounts.share_mint.to_account_info(),
                    from: ctx.accounts.user_shares.to_account_info(),
                    authority: ctx.accounts.user.to_account_info(),
                },
            ),
            shares,
        )?;
        let v = &ctx.accounts.vault;
        let id = v.vault_id.to_le_bytes();
        let seeds: &[&[u8]] = &[b"vault", v.creator.as_ref(), &id, &[v.bump]];
        for (from, to, amt) in [
            (&ctx.accounts.usdc_vault, &ctx.accounts.user_usdc, out_usdc),
            (&ctx.accounts.base_vault, &ctx.accounts.user_base, out_base),
        ] {
            if amt > 0 {
                token::transfer(
                    CpiContext::new_with_signer(
                        ctx.accounts.token_program.to_account_info(),
                        Transfer { from: from.to_account_info(), to: to.to_account_info(), authority: v.to_account_info() },
                        &[seeds],
                    ),
                    amt,
                )?;
            }
        }
        Ok(())
    }

    // ---------------- epoch loop ----------------

    /// Fix this epoch's inputs, take fees, and post the job. Permissionless.
    pub fn snapshot(ctx: Context<Snapshot>, index: u64) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let v = &ctx.accounts.vault;
        require!(!v.epoch_open, VaultError::EpochOpen);
        // Only the current epoch may be snapshotted. If older indexes were allowed, a keeper who
        // skipped epochs could pick among their different prices to steer the decision.
        let current = ((now - v.genesis_ts) / v.epoch_secs as i64) as u64;
        require!(index == current && index >= v.next_epoch, VaultError::BadEpoch);
        let start = v.genesis_ts + index as i64 * v.epoch_secs as i64;

        let px = pyth::read_price(&ctx.accounts.price_update, &v.pyth_feed_id, v.max_conf_bps)?;
        require!(px.publish_time >= start && px.publish_time <= start + v.snapshot_window_secs as i64, VaultError::PriceOutsideWindow);
        let price_pico = math::pyth_to_pico(px.price, px.expo).ok_or(VaultError::BadOracle)?;
        let pd = v.price_decimals as u32;
        let price = math::round_price_units(price_pico, pd, v.price_step);
        // Everything rendered uses the rounded price, so nearby oracle updates give the same prompt.
        let rounded = math::units_to_pico(price, pd);
        let usdc = ctx.accounts.usdc_vault.amount;
        let base = ctx.accounts.base_vault.amount;
        let nav_micro = math::nav_micro(usdc, base, v.base_decimals, rounded);
        let base_pct = (math::base_weight_bps(usdc, base, v.base_decimals, rounded) + 50) / 100;

        let fees = FeeAccounts {
            share_mint: ctx.accounts.share_mint.to_account_info(),
            mint_auth: ctx.accounts.mint_auth.to_account_info(),
            creator_fees: ctx.accounts.creator_fees.to_account_info(),
            protocol_fees: ctx.accounts.protocol_fees.to_account_info(),
            token_program: ctx.accounts.token_program.to_account_info(),
        };
        let vk = ctx.accounts.vault.key();
        let fee_shares = accrue_fees(&mut ctx.accounts.vault, &vk, &fees, now, ctx.accounts.share_mint.supply, Some(nav_micro))?;

        let v = &ctx.accounts.vault;
        let values = render::SnapshotValues {
            price,
            price_decimals: v.price_decimals,
            history: v.history,
            history_len: v.history_len,
            base_pct,
            usdc_pct: 100 - base_pct.min(100),
            nav_usd: nav_micro / 1_000_000,
            epoch_index: index,
            last_target: if v.last_target == HOLD { base_pct } else { v.last_target as u64 },
            hour_utc: (px.publish_time.max(0) as u64 / 3600) % 24,
        };
        let (prompt, max_reply) = {
            let t = ctx.accounts.template.load()?;
            let d = ctx.accounts.digits.load()?;
            let p = render::render_prompt(&t.tokens[..t.len as usize], &values, &d.digits, d.dot_token)
                .map_err(|_| error!(VaultError::BadTemplate))?;
            (p, t.max_reply as u16)
        };
        require!(prompt.len() + max_reply as usize <= fp_core::WINDOW, VaultError::TemplateTooLong);
        let prompt_len = prompt.len() as u16;

        // Post the job with the vault PDA as requester.
        let id = v.vault_id.to_le_bytes();
        let seeds: &[&[u8]] = &[b"vault", v.creator.as_ref(), &id, &[v.bump]];
        proof_registry::cpi::post_job(
            CpiContext::new_with_signer(
                ctx.accounts.registry_program.to_account_info(),
                proof_registry::cpi::accounts::PostJob {
                    payer: ctx.accounts.payer.to_account_info(),
                    requester: ctx.accounts.vault.to_account_info(),
                    model: ctx.accounts.model.to_account_info(),
                    job: ctx.accounts.job.to_account_info(),
                    system_program: ctx.accounts.system_program.to_account_info(),
                },
                &[seeds],
            ),
            index,
            prompt,
            max_reply,
            v.attest_secs,
            // The protocol's current prover policy (Pubkey::default = any bonded prover), so proving
            // can be opened for every vault at once. Vault.prover is the value at creation, kept for reference.
            ctx.accounts.protocol.prover,
            v.job_fee_lamports,
        )?;

        let prev = if v.history_len == 0 { price } else { v.history[0] };
        let e = &mut ctx.accounts.epoch;
        e.vault = ctx.accounts.vault.key();
        e.index = index;
        e.job = ctx.accounts.job.key();
        e.template = ctx.accounts.template.key();
        e.state = epoch_state::SNAPSHOTTED;
        e.publish_time = px.publish_time;
        e.price = price;
        e.prev_price = prev;
        e.usdc = usdc;
        e.base = base;
        e.nav_usd = nav_micro / 1_000_000;
        e.base_pct = base_pct;
        e.prompt_len = prompt_len;
        e.target_pct = HOLD;
        e.fee_shares = fee_shares;
        e.bump = ctx.bumps.epoch;

        let v = &mut ctx.accounts.vault;
        v.epoch_open = true;
        v.open_epoch = index;
        v.next_epoch = index + 1;
        v.last_price = price;
        let vd: &mut Vault = v;
        render::push_history(&mut vd.history, &mut vd.history_len, price);
        emit!(Snapshotted { vault: v.key(), index, job: e.job, price, base_pct });
        Ok(())
    }

    /// Read the final job from proof-registry and turn the reply into an action. Permissionless.
    pub fn settle(ctx: Context<Settle>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let e = &mut ctx.accounts.epoch;
        require!(e.state == epoch_state::SNAPSHOTTED, VaultError::WrongState);
        let j = ctx.accounts.job.load()?;
        require_keys_eq!(j.requester, ctx.accounts.vault.key(), VaultError::WrongJob);
        require!(j.job_id == e.index, VaultError::WrongJob);

        let action = match j.status {
            proof_registry::status::FINAL => {
                e.proof_sha256 = j.proof_sha256;
                e.proof_uri = j.proof_uri;
                let t = ctx.accounts.template.load()?;
                answer::parse_reply(j.reply(), &ctx.accounts.model.end_tokens, &t.answer_specs())
            }
            proof_registry::status::REJECTED | proof_registry::status::EXPIRED | proof_registry::status::VOIDED => answer::Action::Hold,
            _ => return err!(VaultError::JobNotDone),
        };
        let v = &mut ctx.accounts.vault;
        match action {
            answer::Action::TargetPct(pct) => {
                e.state = epoch_state::SETTLED;
                e.target_pct = pct;
                e.settled_ts = now;
                e.execute_deadline = now + v.execute_secs as i64;
                v.last_target = pct;
            }
            answer::Action::Hold => {
                e.state = epoch_state::VOIDED;
                v.epoch_open = false;
            }
        }
        emit!(Settled { vault: v.key(), index: e.index, target_pct: e.target_pct });
        Ok(())
    }

    /// Trade toward the target through Jupiter. The keeper supplies the route (`route_data` +
    /// remaining accounts); the program fixes how much may be spent and how little may be received.
    pub fn execute<'info>(ctx: Context<'_, '_, 'info, 'info, Execute<'info>>, route_data: Vec<u8>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        require!(ctx.accounts.epoch.state == epoch_state::SETTLED, VaultError::WrongState);
        require!(now <= ctx.accounts.epoch.execute_deadline, VaultError::TooLate);
        let v = &ctx.accounts.vault;
        let price = fresh_price(&ctx.accounts.price_update, v)?;
        let usdc0 = ctx.accounts.usdc_vault.amount;
        let base0 = ctx.accounts.base_vault.amount;
        let supply0 = ctx.accounts.share_mint.supply;

        let plan = math::plan_trade(
            usdc0,
            base0,
            v.base_decimals,
            price,
            ctx.accounts.epoch.target_pct,
            v.max_move_bps as u64,
            v.max_slippage_bps as u64,
            v.min_trade_micro,
        );
        let Some(plan) = plan else {
            close_epoch(&mut ctx.accounts.vault, &mut ctx.accounts.epoch, epoch_state::EXECUTED);
            return Ok(());
        };

        // CPI into the swap program with the vault PDA as the swap authority.
        let vault_key = v.key();
        let metas: Vec<AccountMeta> = ctx
            .remaining_accounts
            .iter()
            .map(|a| AccountMeta { pubkey: *a.key, is_signer: a.is_signer || *a.key == vault_key, is_writable: a.is_writable })
            .collect();
        let mut infos = ctx.remaining_accounts.to_vec();
        infos.push(ctx.accounts.jupiter_program.to_account_info());
        let id = v.vault_id.to_le_bytes();
        let seeds: &[&[u8]] = &[b"vault", v.creator.as_ref(), &id, &[v.bump]];
        invoke_signed(&Instruction { program_id: SWAP_PROGRAM, accounts: metas, data: route_data }, &infos, &[seeds])?;

        // Check what actually happened.
        ctx.accounts.usdc_vault.reload()?;
        ctx.accounts.base_vault.reload()?;
        ctx.accounts.share_mint.reload()?;
        for ta in [&ctx.accounts.usdc_vault, &ctx.accounts.base_vault] {
            require_keys_eq!(ta.owner, vault_key, VaultError::RouteTampered);
            require!(ta.delegate.is_none() && ta.close_authority.is_none(), VaultError::RouteTampered);
        }
        require!(ctx.accounts.share_mint.supply == supply0, VaultError::RouteTampered);
        let (usdc1, base1) = (ctx.accounts.usdc_vault.amount, ctx.accounts.base_vault.amount);
        let (spent, received) = match plan.side {
            math::Side::BuyBase => (usdc0.saturating_sub(usdc1), base1.saturating_sub(base0)),
            math::Side::SellBase => (base0.saturating_sub(base1), usdc1.saturating_sub(usdc0)),
        };
        // The other side must not have gone down.
        match plan.side {
            math::Side::BuyBase => require!(base1 >= base0, VaultError::RouteTampered),
            math::Side::SellBase => require!(usdc1 >= usdc0, VaultError::RouteTampered),
        }
        require!(spent > 0 && spent <= plan.max_in, VaultError::TradeTooBig);
        let need = ((plan.min_out as u128 * spent as u128) / plan.max_in as u128) as u64;
        require!(received >= need, VaultError::Slippage);

        let e = &mut ctx.accounts.epoch;
        e.spent = spent;
        e.received = received;
        close_epoch(&mut ctx.accounts.vault, &mut ctx.accounts.epoch, epoch_state::EXECUTED);
        emit!(Executed { vault: vault_key, index: ctx.accounts.epoch.index, spent, received });
        Ok(())
    }

    /// Void an epoch that can no longer finish: settled but not executed in time, or stuck
    /// (e.g. an unresolved challenge) for a whole epoch. Permissionless.
    pub fn void_stale(ctx: Context<VoidStale>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let e = &ctx.accounts.epoch;
        let v = &ctx.accounts.vault;
        let stale = match e.state {
            epoch_state::SETTLED => now > e.execute_deadline,
            epoch_state::SNAPSHOTTED => now > e.publish_time + v.epoch_secs as i64,
            _ => false,
        };
        require!(stale, VaultError::NotStale);
        close_epoch(&mut ctx.accounts.vault, &mut ctx.accounts.epoch, epoch_state::VOIDED);
        Ok(())
    }

    /// Give back a finished epoch's job rent to whoever paid for the snapshot. Permissionless, but
    /// only once the epoch is executed or voided: the vault never reads the job again after that.
    pub fn close_job(ctx: Context<CloseEpochJob>) -> Result<()> {
        let e = &ctx.accounts.epoch;
        require!(e.state == epoch_state::EXECUTED || e.state == epoch_state::VOIDED, VaultError::EpochNotDone);
        let v = &ctx.accounts.vault;
        let id = v.vault_id.to_le_bytes();
        let seeds: &[&[u8]] = &[b"vault", v.creator.as_ref(), &id, &[v.bump]];
        proof_registry::cpi::close_job(CpiContext::new_with_signer(
            ctx.accounts.registry_program.to_account_info(),
            proof_registry::cpi::accounts::CloseJob {
                requester: ctx.accounts.vault.to_account_info(),
                job: ctx.accounts.job.to_account_info(),
                rent_to: ctx.accounts.rent_to.to_account_info(),
            },
            &[seeds],
        ))
    }
}

// ---------------- helpers ----------------

fn check_protocol(p: &ProtocolParams) -> Result<()> {
    require!(p.mgmt_bps <= 500 && p.perf_cut_bps <= 10_000, VaultError::BadParams);
    require!(p.max_creator_mgmt_bps <= 1_000 && p.max_creator_perf_bps <= 5_000, VaultError::BadParams);
    require!(p.max_slippage_bps <= 1_000 && p.min_epoch_secs >= 600, VaultError::BadParams);
    Ok(())
}

fn set_protocol(s: &mut Protocol, p: &ProtocolParams) {
    s.treasury = p.treasury;
    s.prover = p.prover;
    s.job_fee_lamports = p.job_fee_lamports;
    s.mgmt_bps = p.mgmt_bps;
    s.perf_cut_bps = p.perf_cut_bps;
    s.max_creator_mgmt_bps = p.max_creator_mgmt_bps;
    s.max_creator_perf_bps = p.max_creator_perf_bps;
    s.max_slippage_bps = p.max_slippage_bps;
    s.min_epoch_secs = p.min_epoch_secs;
}

fn close_epoch(v: &mut Vault, e: &mut Epoch, state: u8) {
    e.state = state;
    if v.open_epoch == e.index {
        v.epoch_open = false;
    }
}

/// A recent, fully verified, tight-confidence price in pico-USD.
fn fresh_price(ai: &AccountInfo, v: &Vault) -> Result<u64> {
    let px = pyth::read_price(ai, &v.pyth_feed_id, v.max_conf_bps)?;
    let now = Clock::get()?.unix_timestamp;
    require!(now - px.publish_time <= v.max_price_age_secs as i64, VaultError::StalePrice);
    math::pyth_to_pico(px.price, px.expo).ok_or_else(|| error!(VaultError::BadOracle))
}

struct FeeAccounts<'info> {
    share_mint: AccountInfo<'info>,
    mint_auth: AccountInfo<'info>,
    creator_fees: AccountInfo<'info>,
    protocol_fees: AccountInfo<'info>,
    token_program: AccountInfo<'info>,
}

fn mint_shares<'info>(f: &FeeAccounts<'info>, vault: &Pubkey, bump: u8, to: &AccountInfo<'info>, amount: u64) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    let seeds: &[&[u8]] = &[b"mint_auth", vault.as_ref(), &[bump]];
    token::mint_to(
        CpiContext::new_with_signer(
            f.token_program.clone(),
            MintTo { mint: f.share_mint.clone(), to: to.clone(), authority: f.mint_auth.clone() },
            &[seeds],
        ),
        amount,
    )
}

/// Take the management fee for the time since the last accrual and, given a NAV, the performance
/// fee above the high-water mark. Returns the shares minted.
fn accrue_fees<'info>(v: &mut Vault, key: &Pubkey, f: &FeeAccounts<'info>, now: i64, supply: u64, nav: Option<u64>) -> Result<u64> {
    let dt = now - v.last_fee_ts;
    v.last_fee_ts = now;
    if supply == 0 {
        return Ok(0);
    }
    let rate = v.creator_mgmt_bps as u64 + v.protocol_mgmt_bps as u64;
    let mgmt = math::mgmt_fee_shares(supply, rate, dt);
    let (mut to_creator, mut to_protocol) = math::split(mgmt, v.creator_mgmt_bps as u64, v.protocol_mgmt_bps as u64);
    if let Some(nav) = nav {
        let (perf, hwm) = math::perf_fee_shares(nav, supply + mgmt, v.hwm, v.creator_perf_bps as u64);
        v.hwm = hwm;
        let p = (perf as u128 * v.protocol_perf_cut_bps as u128 / 10_000) as u64;
        to_creator += perf - p;
        to_protocol += p;
    }
    mint_shares(f, key, v.mint_auth_bump, &f.creator_fees, to_creator)?;
    mint_shares(f, key, v.mint_auth_bump, &f.protocol_fees, to_protocol)?;
    Ok(to_creator + to_protocol)
}

// ---------------- accounts ----------------

#[derive(Accounts)]
pub struct InitProtocol<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(init, payer = admin, space = 8 + Protocol::INIT_SPACE, seeds = [b"protocol"], bump)]
    pub protocol: Account<'info, Protocol>,
    pub usdc_mint: Account<'info, Mint>,
    pub model: Account<'info, Model>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct AdminProtocol<'info> {
    pub admin: Signer<'info>,
    #[account(mut, seeds = [b"protocol"], bump = protocol.bump, has_one = admin)]
    pub protocol: Account<'info, Protocol>,
}

#[derive(Accounts)]
pub struct CreateDigits<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(seeds = [b"protocol"], bump = protocol.bump, has_one = admin)]
    pub protocol: Account<'info, Protocol>,
    pub model: Account<'info, Model>,
    #[account(init, payer = admin, space = 8 + core::mem::size_of::<ModelDigits>(), seeds = [b"digits", model.key().as_ref()], bump)]
    pub digits: AccountLoader<'info, ModelDigits>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct EditDigits<'info> {
    pub admin: Signer<'info>,
    #[account(seeds = [b"protocol"], bump = protocol.bump, has_one = admin)]
    pub protocol: Account<'info, Protocol>,
    #[account(mut)]
    pub digits: AccountLoader<'info, ModelDigits>,
}

#[derive(Accounts)]
#[instruction(vault_id: u64)]
pub struct InitVault<'info> {
    #[account(mut)]
    pub creator: Signer<'info>,
    #[account(mut, seeds = [b"protocol"], bump = protocol.bump, has_one = usdc_mint, has_one = treasury)]
    pub protocol: Box<Account<'info, Protocol>>,
    #[account(init, payer = creator, space = 8 + Vault::INIT_SPACE, seeds = [b"vault", creator.key().as_ref(), &vault_id.to_le_bytes()], bump)]
    pub vault: Box<Account<'info, Vault>>,
    /// The committed model the vault decides with (any active registry model that has a digit
    /// table), and that table.
    #[account(constraint = model.active @ VaultError::BadParams)]
    pub model: Box<Account<'info, Model>>,
    #[account(seeds = [b"digits", model.key().as_ref()], bump)]
    pub digits: AccountLoader<'info, ModelDigits>,
    pub usdc_mint: Box<Account<'info, Mint>>,
    pub base_mint: Box<Account<'info, Mint>>,
    /// CHECK: PDA that is the share mint's authority (kept apart from the vault PDA, which signs swaps).
    #[account(seeds = [b"mint_auth", vault.key().as_ref()], bump)]
    pub mint_auth: UncheckedAccount<'info>,
    #[account(init, payer = creator, seeds = [b"shares", vault.key().as_ref()], bump, mint::decimals = 6, mint::authority = mint_auth)]
    pub share_mint: Box<Account<'info, Mint>>,
    /// CHECK: PDA that owns the dead-shares account. No instruction ever signs for it.
    #[account(seeds = [b"dead_auth", vault.key().as_ref()], bump)]
    pub dead_auth: UncheckedAccount<'info>,
    #[account(init, payer = creator, seeds = [b"dead", vault.key().as_ref()], bump, token::mint = share_mint, token::authority = dead_auth)]
    pub dead_shares: Box<Account<'info, TokenAccount>>,
    #[account(init, payer = creator, seeds = [b"usdc", vault.key().as_ref()], bump, token::mint = usdc_mint, token::authority = vault)]
    pub usdc_vault: Box<Account<'info, TokenAccount>>,
    #[account(init, payer = creator, seeds = [b"base", vault.key().as_ref()], bump, token::mint = base_mint, token::authority = vault)]
    pub base_vault: Box<Account<'info, TokenAccount>>,
    #[account(init, payer = creator, seeds = [b"creator_fees", vault.key().as_ref()], bump, token::mint = share_mint, token::authority = creator)]
    pub creator_fees: Box<Account<'info, TokenAccount>>,
    /// CHECK: the protocol treasury wallet (has_one on protocol); owns the protocol fee account.
    pub treasury: UncheckedAccount<'info>,
    #[account(init, payer = creator, seeds = [b"protocol_fees", vault.key().as_ref()], bump, token::mint = share_mint, token::authority = treasury)]
    pub protocol_fees: Box<Account<'info, TokenAccount>>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

#[derive(Accounts)]
#[instruction(version: u16)]
pub struct CreateTemplate<'info> {
    #[account(mut)]
    pub creator: Signer<'info>,
    #[account(has_one = creator)]
    pub vault: Box<Account<'info, Vault>>,
    #[account(init, payer = creator, space = 8 + core::mem::size_of::<Template>(), seeds = [b"template", vault.key().as_ref(), &version.to_le_bytes()], bump)]
    pub template: AccountLoader<'info, Template>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct EditTemplate<'info> {
    pub creator: Signer<'info>,
    #[account(mut, has_one = creator)]
    pub vault: Box<Account<'info, Vault>>,
    #[account(mut, constraint = template.load()?.vault == vault.key() @ VaultError::BadTemplate)]
    pub template: AccountLoader<'info, Template>,
}

#[derive(Accounts)]
pub struct ApplyTemplate<'info> {
    #[account(mut)]
    pub vault: Box<Account<'info, Vault>>,
}

#[derive(Accounts)]
pub struct Deposit<'info> {
    pub user: Signer<'info>,
    #[account(mut, has_one = usdc_vault, has_one = base_vault, has_one = share_mint, has_one = dead_shares, has_one = creator_fees, has_one = protocol_fees)]
    pub vault: Box<Account<'info, Vault>>,
    #[account(mut)]
    pub dead_shares: Box<Account<'info, TokenAccount>>,
    /// CHECK: Pyth PriceUpdateV2, parsed and checked in pyth::read_price.
    pub price_update: UncheckedAccount<'info>,
    #[account(mut)]
    pub usdc_vault: Box<Account<'info, TokenAccount>>,
    pub base_vault: Box<Account<'info, TokenAccount>>,
    #[account(mut)]
    pub share_mint: Box<Account<'info, Mint>>,
    /// CHECK: share mint authority PDA.
    #[account(seeds = [b"mint_auth", vault.key().as_ref()], bump = vault.mint_auth_bump)]
    pub mint_auth: UncheckedAccount<'info>,
    #[account(mut)]
    pub creator_fees: Box<Account<'info, TokenAccount>>,
    #[account(mut)]
    pub protocol_fees: Box<Account<'info, TokenAccount>>,
    #[account(mut, token::mint = vault.usdc_mint, token::authority = user)]
    pub user_usdc: Box<Account<'info, TokenAccount>>,
    #[account(mut, token::mint = share_mint)]
    pub user_shares: Box<Account<'info, TokenAccount>>,
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct Withdraw<'info> {
    pub user: Signer<'info>,
    #[account(mut, has_one = usdc_vault, has_one = base_vault, has_one = share_mint, has_one = creator_fees, has_one = protocol_fees)]
    pub vault: Box<Account<'info, Vault>>,
    #[account(mut)]
    pub usdc_vault: Box<Account<'info, TokenAccount>>,
    #[account(mut)]
    pub base_vault: Box<Account<'info, TokenAccount>>,
    #[account(mut)]
    pub share_mint: Box<Account<'info, Mint>>,
    /// CHECK: share mint authority PDA.
    #[account(seeds = [b"mint_auth", vault.key().as_ref()], bump = vault.mint_auth_bump)]
    pub mint_auth: UncheckedAccount<'info>,
    #[account(mut)]
    pub creator_fees: Box<Account<'info, TokenAccount>>,
    #[account(mut)]
    pub protocol_fees: Box<Account<'info, TokenAccount>>,
    #[account(mut, token::mint = share_mint, token::authority = user)]
    pub user_shares: Box<Account<'info, TokenAccount>>,
    #[account(mut, token::mint = vault.usdc_mint)]
    pub user_usdc: Box<Account<'info, TokenAccount>>,
    #[account(mut, token::mint = vault.base_mint)]
    pub user_base: Box<Account<'info, TokenAccount>>,
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
#[instruction(index: u64)]
pub struct Snapshot<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(seeds = [b"protocol"], bump = protocol.bump)]
    pub protocol: Box<Account<'info, Protocol>>,
    #[account(mut, has_one = usdc_vault, has_one = base_vault, has_one = template, has_one = digits, has_one = model, has_one = share_mint, has_one = creator_fees, has_one = protocol_fees)]
    pub vault: Box<Account<'info, Vault>>,
    pub template: AccountLoader<'info, Template>,
    pub digits: AccountLoader<'info, ModelDigits>,
    pub model: Box<Account<'info, Model>>,
    /// CHECK: Pyth PriceUpdateV2, parsed and checked in pyth::read_price.
    pub price_update: UncheckedAccount<'info>,
    pub usdc_vault: Box<Account<'info, TokenAccount>>,
    pub base_vault: Box<Account<'info, TokenAccount>>,
    #[account(mut)]
    pub share_mint: Box<Account<'info, Mint>>,
    /// CHECK: share mint authority PDA.
    #[account(seeds = [b"mint_auth", vault.key().as_ref()], bump = vault.mint_auth_bump)]
    pub mint_auth: UncheckedAccount<'info>,
    #[account(mut)]
    pub creator_fees: Box<Account<'info, TokenAccount>>,
    #[account(mut)]
    pub protocol_fees: Box<Account<'info, TokenAccount>>,
    #[account(init, payer = payer, space = 8 + Epoch::INIT_SPACE, seeds = [b"epoch", vault.key().as_ref(), &index.to_le_bytes()], bump)]
    pub epoch: Box<Account<'info, Epoch>>,
    /// CHECK: created by proof-registry::post_job at ["job", vault, index] under the registry program.
    #[account(mut)]
    pub job: UncheckedAccount<'info>,
    pub registry_program: Program<'info, ProofRegistry>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct Settle<'info> {
    #[account(mut, has_one = model)]
    pub vault: Box<Account<'info, Vault>>,
    #[account(mut, has_one = vault, has_one = job, has_one = template)]
    pub epoch: Box<Account<'info, Epoch>>,
    pub job: AccountLoader<'info, Job>,
    pub template: AccountLoader<'info, Template>,
    pub model: Box<Account<'info, Model>>,
}

#[derive(Accounts)]
pub struct Execute<'info> {
    pub keeper: Signer<'info>,
    #[account(mut, has_one = usdc_vault, has_one = base_vault, has_one = share_mint)]
    pub vault: Box<Account<'info, Vault>>,
    #[account(mut, has_one = vault)]
    pub epoch: Box<Account<'info, Epoch>>,
    /// CHECK: Pyth PriceUpdateV2, parsed and checked in pyth::read_price.
    pub price_update: UncheckedAccount<'info>,
    #[account(mut)]
    pub usdc_vault: Box<Account<'info, TokenAccount>>,
    #[account(mut)]
    pub base_vault: Box<Account<'info, TokenAccount>>,
    pub share_mint: Box<Account<'info, Mint>>,
    /// CHECK: Jupiter v6 (or devnet-swap in a devnet build).
    #[account(address = SWAP_PROGRAM)]
    pub jupiter_program: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct CloseEpochJob<'info> {
    pub vault: Box<Account<'info, Vault>>,
    #[account(has_one = vault, has_one = job)]
    pub epoch: Box<Account<'info, Epoch>>,
    /// CHECK: the epoch's job; proof-registry checks its status, requester and payee.
    #[account(mut)]
    pub job: UncheckedAccount<'info>,
    /// CHECK: the job's fee payer (who paid its rent); checked by proof-registry.
    #[account(mut)]
    pub rent_to: UncheckedAccount<'info>,
    pub registry_program: Program<'info, ProofRegistry>,
}

#[derive(Accounts)]
pub struct VoidStale<'info> {
    #[account(mut)]
    pub vault: Box<Account<'info, Vault>>,
    #[account(mut, has_one = vault)]
    pub epoch: Box<Account<'info, Epoch>>,
}

// ---------------- events / errors ----------------

#[event]
pub struct VaultCreated {
    pub vault: Pubkey,
    pub creator: Pubkey,
    pub base_mint: Pubkey,
}

#[event]
pub struct TemplateFrozen {
    pub vault: Pubkey,
    pub template: Pubkey,
    pub hash: [u8; 32],
}

#[event]
pub struct TemplateProposed {
    pub vault: Pubkey,
    pub template: Pubkey,
    pub apply_ts: i64,
}

#[event]
pub struct Snapshotted {
    pub vault: Pubkey,
    pub index: u64,
    pub job: Pubkey,
    pub price: u64,
    pub base_pct: u64,
}

#[event]
pub struct Settled {
    pub vault: Pubkey,
    pub index: u64,
    pub target_pct: u8,
}

#[event]
pub struct Executed {
    pub vault: Pubkey,
    pub index: u64,
    pub spent: u64,
    pub received: u64,
}

#[error_code]
pub enum VaultError {
    #[msg("bad vault params")]
    BadParams,
    #[msg("template is frozen")]
    Frozen,
    #[msg("template is not frozen / no active template")]
    NotFrozen,
    #[msg("template invalid")]
    BadTemplate,
    #[msg("template plus reply exceed the window")]
    TemplateTooLong,
    #[msg("tables invalid")]
    BadTables,
    #[msg("no template swap pending")]
    NothingPending,
    #[msg("template swap is still timelocked")]
    Timelocked,
    #[msg("an epoch is open")]
    EpochOpen,
    #[msg("epoch index already used")]
    BadEpoch,
    #[msg("too early")]
    TooEarly,
    #[msg("too late")]
    TooLate,
    #[msg("oracle account invalid")]
    BadOracle,
    #[msg("oracle update not fully verified")]
    OracleNotFullyVerified,
    #[msg("wrong price feed")]
    WrongFeed,
    #[msg("oracle confidence too wide")]
    OracleConfidence,
    #[msg("oracle price outside the snapshot window")]
    PriceOutsideWindow,
    #[msg("oracle price is stale")]
    StalePrice,
    #[msg("epoch in wrong state")]
    WrongState,
    #[msg("job does not belong to this epoch")]
    WrongJob,
    #[msg("job is not final, rejected or expired yet")]
    JobNotDone,
    #[msg("route changed vault accounts it must not touch")]
    RouteTampered,
    #[msg("route spent more than allowed")]
    TradeTooBig,
    #[msg("route returned too little")]
    Slippage,
    #[msg("epoch is not stale")]
    NotStale,
    #[msg("amount is zero")]
    ZeroAmount,
    #[msg("math error")]
    Math,
    #[msg("first deposit below the minimum")]
    FirstDepositTooSmall,
    #[msg("epoch is not executed or voided yet")]
    EpochNotDone,
    #[msg("fee above the protocol maximum")]
    FeeTooHigh,
    #[msg("deposit would exceed the vault's cap")]
    CapReached,
}
