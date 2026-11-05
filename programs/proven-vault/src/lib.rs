//! proven-vault: Layer 2 of the verifiable AI agent network.
//!
//! One SOL/USDC vault. Each epoch:
//!   snapshot  → the program renders the prompt from on-chain state (Pyth + balances) into a locked
//!               template and posts it as a job in proof-registry (vault PDA = requester).
//!   (off-chain) the prover runs the committed model (greedy, integer model), proves the reply with
//!               FlashProve, and attests in proof-registry; anyone may challenge.
//!   settle    → once the job is final, the reply is parsed into a target SOL weight (else HOLD).
//!   execute   → a keeper routes the trade through Jupiter; the program bounds size and price.
//! Deposits are USDC at NAV and closed while an epoch is open; withdrawals are in-kind and always open.

use anchor_lang::prelude::*;
use anchor_lang::solana_program::{hash::hashv, instruction::{AccountMeta, Instruction}, program::invoke_signed, pubkey};
use anchor_spl::token::{self, spl_token, Burn, Mint, MintTo, Token, TokenAccount, Transfer};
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

    // ---------------- setup ----------------

    pub fn init_vault(ctx: Context<InitVault>, vault_id: u64, p: VaultParams) -> Result<()> {
        require!(p.epoch_secs >= 600, VaultError::BadParams);
        require!(p.timelock_secs >= 2 * p.epoch_secs, VaultError::BadParams);
        require!(p.max_move_bps <= 10_000 && p.max_slippage_bps <= 1_000 && p.max_conf_bps <= 1_000, VaultError::BadParams);
        require!(p.price_step_cents >= 1 && p.attest_secs >= 60 && p.execute_secs >= 60, VaultError::BadParams);
        require!(p.snapshot_window_secs >= 5 && p.snapshot_window_secs < p.epoch_secs, VaultError::BadParams);
        require!(p.min_first_deposit > DEAD_SHARES, VaultError::BadParams);
        let v = &mut ctx.accounts.vault;
        v.admin = ctx.accounts.admin.key();
        v.vault_id = vault_id;
        v.model = ctx.accounts.model.key();
        v.share_mint = ctx.accounts.share_mint.key();
        v.usdc_mint = ctx.accounts.usdc_mint.key();
        v.usdc_vault = ctx.accounts.usdc_vault.key();
        v.sol_vault = ctx.accounts.sol_vault.key();
        v.pyth_feed_id = p.pyth_feed_id;
        v.prover = p.prover;
        v.genesis_ts = Clock::get()?.unix_timestamp;
        v.epoch_secs = p.epoch_secs;
        v.snapshot_window_secs = p.snapshot_window_secs;
        v.attest_secs = p.attest_secs;
        v.execute_secs = p.execute_secs;
        v.timelock_secs = p.timelock_secs;
        v.max_price_age_secs = p.max_price_age_secs;
        v.max_move_bps = p.max_move_bps;
        v.max_slippage_bps = p.max_slippage_bps;
        v.max_conf_bps = p.max_conf_bps;
        v.price_step_cents = p.price_step_cents;
        v.min_trade_micro = p.min_trade_micro;
        v.job_fee_lamports = p.job_fee_lamports;
        v.min_first_deposit = p.min_first_deposit;
        v.dead_shares = ctx.accounts.dead_shares.key();
        v.next_epoch = 1;
        v.bump = ctx.bumps.vault;
        v.mint_auth_bump = ctx.bumps.mint_auth;
        Ok(())
    }

    pub fn create_template(ctx: Context<CreateTemplate>, version: u16) -> Result<()> {
        let mut t = ctx.accounts.template.load_init()?;
        t.vault = ctx.accounts.vault.key();
        t.version = version;
        let mut tb = ctx.accounts.tables.load_init()?;
        tb.template = ctx.accounts.template.key();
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

    pub fn write_digits(ctx: Context<EditTemplate>, offset: u16, tokens: Vec<u32>) -> Result<()> {
        require!(ctx.accounts.template.load()?.frozen == 0, VaultError::Frozen);
        let mut tb = ctx.accounts.tables.load_mut()?;
        let end = offset as usize + tokens.len();
        require!(end <= render::DIGIT_TABLE_LEN, VaultError::BadTables);
        tb.digits[offset as usize..end].copy_from_slice(&tokens);
        Ok(())
    }

    pub fn set_answers(ctx: Context<EditTemplate>, dot_token: u32, answers: Vec<AnswerArg>) -> Result<()> {
        require!(ctx.accounts.template.load()?.frozen == 0, VaultError::Frozen);
        require!(!answers.is_empty() && answers.len() <= MAX_ANSWERS, VaultError::BadTables);
        let mut tb = ctx.accounts.tables.load_mut()?;
        tb.dot_token = dot_token;
        for (i, a) in answers.iter().enumerate() {
            require!(!a.tokens.is_empty() && a.tokens.len() <= answer::MAX_ANSWER_TOKENS, VaultError::BadTables);
            require!(a.target_sol_pct <= 100, VaultError::BadTables);
            let mut toks = [0u32; answer::MAX_ANSWER_TOKENS];
            toks[..a.tokens.len()].copy_from_slice(&a.tokens);
            tb.answers[i] = AnswerPod { tokens: toks, len: a.tokens.len() as u8, target_sol_pct: a.target_sol_pct, _pad: [0; 2] };
        }
        tb.answers_len = answers.len() as u8;
        Ok(())
    }

    /// Freeze template + tables. The first frozen template becomes active immediately.
    pub fn freeze_template(ctx: Context<EditTemplate>) -> Result<()> {
        let hash = {
            let t = ctx.accounts.template.load()?;
            let tb = ctx.accounts.tables.load()?;
            require!(t.frozen == 0, VaultError::Frozen);
            require!(t.len > 0, VaultError::BadTemplate);
            let toks = &t.tokens[..t.len as usize];
            let worst = render::max_rendered_len(toks).map_err(|_| error!(VaultError::BadTemplate))?;
            require!(worst + t.max_reply as usize <= fp_core::WINDOW, VaultError::TemplateTooLong);
            require!(t.max_reply >= 2 && t.max_reply as usize <= proof_registry::MAX_REPLY, VaultError::BadTemplate);
            require!(tb.answers_len > 0 && tb.dot_token != 0, VaultError::BadTables);
            require!(tb.digits.iter().all(|&d| d != 0), VaultError::BadTables);
            require!(
                tb.answers[..tb.answers_len as usize].iter().all(|a| a.len as usize + 1 <= t.max_reply as usize),
                VaultError::BadTables
            );
            let tok_bytes: Vec<u8> = toks.iter().flat_map(|x| x.to_le_bytes()).collect();
            drop(tb);
            let tables_ai = ctx.accounts.tables.to_account_info();
            let data = tables_ai.try_borrow_data()?;
            hashv(&[&tok_bytes, &data[8..]]).to_bytes()
        };
        let mut t = ctx.accounts.template.load_mut()?;
        t.hash = hash;
        t.frozen = 1;
        let v = &mut ctx.accounts.vault;
        if v.template == Pubkey::default() {
            v.template = ctx.accounts.template.key();
            v.tables = ctx.accounts.tables.key();
        }
        emit!(TemplateFrozen { vault: v.key(), template: ctx.accounts.template.key(), hash });
        Ok(())
    }

    /// Propose a new frozen template. It applies only after the timelock, so depositors can exit first.
    pub fn propose_template(ctx: Context<EditTemplate>) -> Result<()> {
        require!(ctx.accounts.template.load()?.frozen == 1, VaultError::NotFrozen);
        let now = Clock::get()?.unix_timestamp;
        let v = &mut ctx.accounts.vault;
        v.pending_template = ctx.accounts.template.key();
        v.pending_tables = ctx.accounts.tables.key();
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
        v.tables = v.pending_tables;
        v.pending_template = Pubkey::default();
        v.pending_tables = Pubkey::default();
        Ok(())
    }

    // ---------------- depositors ----------------

    pub fn deposit(ctx: Context<Deposit>, amount: u64) -> Result<()> {
        let v = &ctx.accounts.vault;
        require!(!v.epoch_open, VaultError::EpochOpen);
        require!(v.template != Pubkey::default(), VaultError::NotFrozen);
        let price = fresh_price(&ctx.accounts.price_update, v)?;
        let nav = math::nav_micro(ctx.accounts.usdc_vault.amount, ctx.accounts.sol_vault.amount, price);
        let supply = ctx.accounts.share_mint.supply;
        let shares = math::shares_for_deposit(amount, supply, nav).ok_or(VaultError::Math)?;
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
        let vk = v.key();
        let seeds: &[&[u8]] = &[b"mint_auth", vk.as_ref(), &[v.mint_auth_bump]];
        for (to, amt) in [(ctx.accounts.user_shares.to_account_info(), user_shares), (ctx.accounts.dead_shares.to_account_info(), dead)] {
            if amt == 0 {
                continue;
            }
            token::mint_to(
                CpiContext::new_with_signer(
                    ctx.accounts.token_program.to_account_info(),
                    MintTo { mint: ctx.accounts.share_mint.to_account_info(), to, authority: ctx.accounts.mint_auth.to_account_info() },
                    &[seeds],
                ),
                amt,
            )?;
        }
        Ok(())
    }

    /// In-kind: burn shares, receive the pro-rata SOL (as wSOL) and USDC. Always open.
    pub fn withdraw(ctx: Context<Withdraw>, shares: u64) -> Result<()> {
        require!(shares > 0, VaultError::ZeroAmount);
        let supply = ctx.accounts.share_mint.supply;
        let out_usdc = math::pro_rata(ctx.accounts.usdc_vault.amount, shares, supply);
        let out_sol = math::pro_rata(ctx.accounts.sol_vault.amount, shares, supply);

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
        let seeds: &[&[u8]] = &[b"vault", v.admin.as_ref(), &id, &[v.bump]];
        for (from, to, amt) in [
            (&ctx.accounts.usdc_vault, &ctx.accounts.user_usdc, out_usdc),
            (&ctx.accounts.sol_vault, &ctx.accounts.user_wsol, out_sol),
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

    /// Fix this epoch's inputs and post the job. Permissionless.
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
        require!(
            px.publish_time >= start && px.publish_time <= start + v.snapshot_window_secs as i64,
            VaultError::PriceOutsideWindow
        );
        let price_micro = math::pyth_to_micro(px.price, px.expo).ok_or(VaultError::BadOracle)?;
        let price_cents = math::round_price_cents(price_micro, v.price_step_cents as u64);
        // Everything rendered uses the rounded price, so nearby oracle updates give the same prompt.
        let rounded_micro = price_cents * 10_000;
        let usdc = ctx.accounts.usdc_vault.amount;
        let lamports = ctx.accounts.sol_vault.amount;
        let nav_usd = math::nav_micro(usdc, lamports, rounded_micro) / 1_000_000;
        let sol_pct = (math::sol_weight_bps(usdc, lamports, rounded_micro) + 50) / 100;
        let prev = if v.last_price_cents == 0 { price_cents } else { v.last_price_cents };
        let values = render::SnapshotValues {
            price_cents,
            prev_price_cents: prev,
            sol_pct,
            usdc_pct: 100 - sol_pct.min(100),
            nav_usd,
            epoch_index: index,
        };

        let (prompt, max_reply) = {
            let t = ctx.accounts.template.load()?;
            let tb = ctx.accounts.tables.load()?;
            let p = render::render_prompt(&t.tokens[..t.len as usize], &values, &tb.digits, tb.dot_token)
                .map_err(|_| error!(VaultError::BadTemplate))?;
            (p, t.max_reply as u16)
        };
        require!(prompt.len() + max_reply as usize <= fp_core::WINDOW, VaultError::TemplateTooLong);
        let prompt_len = prompt.len() as u16;

        // Post the job with the vault PDA as requester.
        let id = v.vault_id.to_le_bytes();
        let seeds: &[&[u8]] = &[b"vault", v.admin.as_ref(), &id, &[v.bump]];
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
            v.prover,
            v.job_fee_lamports,
        )?;

        let e = &mut ctx.accounts.epoch;
        e.vault = ctx.accounts.vault.key();
        e.index = index;
        e.job = ctx.accounts.job.key();
        e.tables = ctx.accounts.tables.key();
        e.state = epoch_state::SNAPSHOTTED;
        e.publish_time = px.publish_time;
        e.price_cents = price_cents;
        e.prev_price_cents = prev;
        e.usdc = usdc;
        e.lamports = lamports;
        e.nav_usd = nav_usd;
        e.sol_pct = sol_pct;
        e.prompt_len = prompt_len;
        e.target_sol_pct = HOLD;
        e.bump = ctx.bumps.epoch;

        let v = &mut ctx.accounts.vault;
        v.epoch_open = true;
        v.open_epoch = index;
        v.next_epoch = index + 1;
        v.last_price_cents = price_cents;
        emit!(Snapshotted { vault: v.key(), index, job: e.job, price_cents, sol_pct });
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
                let tb = ctx.accounts.tables.load()?;
                answer::parse_reply(j.reply(), &ctx.accounts.model.end_tokens, &tb.answer_specs())
            }
            proof_registry::status::REJECTED | proof_registry::status::EXPIRED | proof_registry::status::VOIDED => {
                answer::Action::Hold
            }
            _ => return err!(VaultError::JobNotDone),
        };
        let v = &mut ctx.accounts.vault;
        match action {
            answer::Action::TargetSolPct(pct) => {
                e.state = epoch_state::SETTLED;
                e.target_sol_pct = pct;
                e.settled_ts = now;
                e.execute_deadline = now + v.execute_secs as i64;
            }
            answer::Action::Hold => {
                e.state = epoch_state::VOIDED;
                v.epoch_open = false;
            }
        }
        emit!(Settled { vault: v.key(), index: e.index, target_sol_pct: e.target_sol_pct });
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
        let sol0 = ctx.accounts.sol_vault.amount;
        let supply0 = ctx.accounts.share_mint.supply;

        let plan = math::plan_trade(
            usdc0,
            sol0,
            price,
            ctx.accounts.epoch.target_sol_pct,
            v.max_move_bps as u64,
            v.max_slippage_bps as u64,
            v.min_trade_micro,
        );
        let Some(plan) = plan else {
            close_epoch(&mut ctx.accounts.vault, &mut ctx.accounts.epoch, epoch_state::EXECUTED);
            return Ok(());
        };

        // CPI into Jupiter with the vault PDA as the swap authority.
        let vault_key = v.key();
        let metas: Vec<AccountMeta> = ctx
            .remaining_accounts
            .iter()
            .map(|a| AccountMeta {
                pubkey: *a.key,
                is_signer: a.is_signer || *a.key == vault_key,
                is_writable: a.is_writable,
            })
            .collect();
        let mut infos = ctx.remaining_accounts.to_vec();
        infos.push(ctx.accounts.jupiter_program.to_account_info());
        let id = v.vault_id.to_le_bytes();
        let seeds: &[&[u8]] = &[b"vault", v.admin.as_ref(), &id, &[v.bump]];
        invoke_signed(&Instruction { program_id: SWAP_PROGRAM, accounts: metas, data: route_data }, &infos, &[seeds])?;

        // Check what actually happened.
        ctx.accounts.usdc_vault.reload()?;
        ctx.accounts.sol_vault.reload()?;
        ctx.accounts.share_mint.reload()?;
        for ta in [&ctx.accounts.usdc_vault, &ctx.accounts.sol_vault] {
            require_keys_eq!(ta.owner, vault_key, VaultError::RouteTampered);
            require!(ta.delegate.is_none() && ta.close_authority.is_none(), VaultError::RouteTampered);
        }
        require!(ctx.accounts.share_mint.supply == supply0, VaultError::RouteTampered);
        let (usdc1, sol1) = (ctx.accounts.usdc_vault.amount, ctx.accounts.sol_vault.amount);
        let (spent, received) = match plan.side {
            math::Side::BuySol => (usdc0.saturating_sub(usdc1), sol1.saturating_sub(sol0)),
            math::Side::SellSol => (sol0.saturating_sub(sol1), usdc1.saturating_sub(usdc0)),
        };
        // The other side must not have gone down.
        match plan.side {
            math::Side::BuySol => require!(sol1 >= sol0, VaultError::RouteTampered),
            math::Side::SellSol => require!(usdc1 >= usdc0, VaultError::RouteTampered),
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

    /// Give back a finished epoch's job rent (~0.03 SOL) to whoever paid for the snapshot.
    /// Permissionless, but only once the epoch is executed or voided: the vault never reads the job
    /// again after that. The epoch account keeps the decision; the job's events stay in history.
    pub fn close_job(ctx: Context<CloseEpochJob>) -> Result<()> {
        let e = &ctx.accounts.epoch;
        require!(e.state == epoch_state::EXECUTED || e.state == epoch_state::VOIDED, VaultError::EpochNotDone);
        let v = &ctx.accounts.vault;
        let id = v.vault_id.to_le_bytes();
        let seeds: &[&[u8]] = &[b"vault", v.admin.as_ref(), &id, &[v.bump]];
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

fn close_epoch(v: &mut Vault, e: &mut Epoch, state: u8) {
    e.state = state;
    if v.open_epoch == e.index {
        v.epoch_open = false;
    }
}

/// A recent, fully verified, tight-confidence price in micro-USD.
fn fresh_price(ai: &AccountInfo, v: &Vault) -> Result<u64> {
    let px = pyth::read_price(ai, &v.pyth_feed_id, v.max_conf_bps)?;
    let now = Clock::get()?.unix_timestamp;
    require!(now - px.publish_time <= v.max_price_age_secs as i64, VaultError::StalePrice);
    math::pyth_to_micro(px.price, px.expo).ok_or_else(|| error!(VaultError::BadOracle))
}

// ---------------- accounts ----------------

#[derive(Accounts)]
#[instruction(vault_id: u64)]
pub struct InitVault<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(init, payer = admin, space = 8 + Vault::INIT_SPACE, seeds = [b"vault", admin.key().as_ref(), &vault_id.to_le_bytes()], bump)]
    pub vault: Box<Account<'info, Vault>>,
    pub model: Box<Account<'info, Model>>,
    pub usdc_mint: Box<Account<'info, Mint>>,
    #[account(address = spl_token::native_mint::ID)]
    pub wsol_mint: Box<Account<'info, Mint>>,
    /// CHECK: PDA that is the share mint's authority (kept apart from the vault PDA, which signs swaps).
    #[account(seeds = [b"mint_auth", vault.key().as_ref()], bump)]
    pub mint_auth: UncheckedAccount<'info>,
    #[account(init, payer = admin, seeds = [b"shares", vault.key().as_ref()], bump, mint::decimals = 6, mint::authority = mint_auth)]
    pub share_mint: Box<Account<'info, Mint>>,
    /// CHECK: PDA that owns the dead-shares account. No instruction ever signs for it.
    #[account(seeds = [b"dead_auth", vault.key().as_ref()], bump)]
    pub dead_auth: UncheckedAccount<'info>,
    #[account(init, payer = admin, seeds = [b"dead", vault.key().as_ref()], bump, token::mint = share_mint, token::authority = dead_auth)]
    pub dead_shares: Box<Account<'info, TokenAccount>>,
    #[account(init, payer = admin, seeds = [b"usdc", vault.key().as_ref()], bump, token::mint = usdc_mint, token::authority = vault)]
    pub usdc_vault: Box<Account<'info, TokenAccount>>,
    #[account(init, payer = admin, seeds = [b"wsol", vault.key().as_ref()], bump, token::mint = wsol_mint, token::authority = vault)]
    pub sol_vault: Box<Account<'info, TokenAccount>>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

#[derive(Accounts)]
#[instruction(version: u16)]
pub struct CreateTemplate<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(has_one = admin)]
    pub vault: Account<'info, Vault>,
    #[account(init, payer = admin, space = 8 + core::mem::size_of::<Template>(), seeds = [b"template", vault.key().as_ref(), &version.to_le_bytes()], bump)]
    pub template: AccountLoader<'info, Template>,
    #[account(init, payer = admin, space = 8 + core::mem::size_of::<Tables>(), seeds = [b"tables", template.key().as_ref()], bump)]
    pub tables: AccountLoader<'info, Tables>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct EditTemplate<'info> {
    pub admin: Signer<'info>,
    #[account(mut, has_one = admin)]
    pub vault: Account<'info, Vault>,
    #[account(mut, constraint = template.load()?.vault == vault.key() @ VaultError::BadTemplate)]
    pub template: AccountLoader<'info, Template>,
    #[account(mut, seeds = [b"tables", template.key().as_ref()], bump)]
    pub tables: AccountLoader<'info, Tables>,
}

#[derive(Accounts)]
pub struct ApplyTemplate<'info> {
    #[account(mut)]
    pub vault: Account<'info, Vault>,
}

#[derive(Accounts)]
pub struct Deposit<'info> {
    pub user: Signer<'info>,
    #[account(has_one = usdc_vault, has_one = sol_vault, has_one = share_mint, has_one = dead_shares)]
    pub vault: Box<Account<'info, Vault>>,
    #[account(mut)]
    pub dead_shares: Box<Account<'info, TokenAccount>>,
    /// CHECK: Pyth PriceUpdateV2, parsed and checked in pyth::read_price.
    pub price_update: UncheckedAccount<'info>,
    #[account(mut)]
    pub usdc_vault: Box<Account<'info, TokenAccount>>,
    pub sol_vault: Box<Account<'info, TokenAccount>>,
    #[account(mut)]
    pub share_mint: Box<Account<'info, Mint>>,
    /// CHECK: share mint authority PDA.
    #[account(seeds = [b"mint_auth", vault.key().as_ref()], bump = vault.mint_auth_bump)]
    pub mint_auth: UncheckedAccount<'info>,
    #[account(mut, token::mint = vault.usdc_mint, token::authority = user)]
    pub user_usdc: Box<Account<'info, TokenAccount>>,
    #[account(mut, token::mint = share_mint)]
    pub user_shares: Box<Account<'info, TokenAccount>>,
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct Withdraw<'info> {
    pub user: Signer<'info>,
    #[account(has_one = usdc_vault, has_one = sol_vault, has_one = share_mint)]
    pub vault: Box<Account<'info, Vault>>,
    #[account(mut)]
    pub usdc_vault: Box<Account<'info, TokenAccount>>,
    #[account(mut)]
    pub sol_vault: Box<Account<'info, TokenAccount>>,
    #[account(mut)]
    pub share_mint: Box<Account<'info, Mint>>,
    #[account(mut, token::mint = share_mint, token::authority = user)]
    pub user_shares: Box<Account<'info, TokenAccount>>,
    #[account(mut, token::mint = vault.usdc_mint)]
    pub user_usdc: Box<Account<'info, TokenAccount>>,
    #[account(mut, token::mint = spl_token::native_mint::ID)]
    pub user_wsol: Box<Account<'info, TokenAccount>>,
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
#[instruction(index: u64)]
pub struct Snapshot<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(mut, has_one = usdc_vault, has_one = sol_vault, has_one = template, has_one = tables, has_one = model)]
    pub vault: Box<Account<'info, Vault>>,
    pub template: AccountLoader<'info, Template>,
    pub tables: AccountLoader<'info, Tables>,
    pub model: Box<Account<'info, Model>>,
    /// CHECK: Pyth PriceUpdateV2, parsed and checked in pyth::read_price.
    pub price_update: UncheckedAccount<'info>,
    pub usdc_vault: Box<Account<'info, TokenAccount>>,
    pub sol_vault: Box<Account<'info, TokenAccount>>,
    #[account(init, payer = payer, space = 8 + Epoch::INIT_SPACE, seeds = [b"epoch", vault.key().as_ref(), &index.to_le_bytes()], bump)]
    pub epoch: Box<Account<'info, Epoch>>,
    /// CHECK: created by proof-registry::post_job at ["job", vault, index] under the registry program.
    #[account(mut)]
    pub job: UncheckedAccount<'info>,
    pub registry_program: Program<'info, ProofRegistry>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct Settle<'info> {
    #[account(mut, has_one = model)]
    pub vault: Box<Account<'info, Vault>>,
    #[account(mut, has_one = vault, has_one = job, has_one = tables)]
    pub epoch: Box<Account<'info, Epoch>>,
    pub job: AccountLoader<'info, Job>,
    pub tables: AccountLoader<'info, Tables>,
    pub model: Box<Account<'info, Model>>,
}

#[derive(Accounts)]
pub struct Execute<'info> {
    pub keeper: Signer<'info>,
    #[account(mut, has_one = usdc_vault, has_one = sol_vault, has_one = share_mint)]
    pub vault: Box<Account<'info, Vault>>,
    #[account(mut, has_one = vault)]
    pub epoch: Box<Account<'info, Epoch>>,
    /// CHECK: Pyth PriceUpdateV2, parsed and checked in pyth::read_price.
    pub price_update: UncheckedAccount<'info>,
    #[account(mut)]
    pub usdc_vault: Box<Account<'info, TokenAccount>>,
    #[account(mut)]
    pub sol_vault: Box<Account<'info, TokenAccount>>,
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
    pub vault: Account<'info, Vault>,
    #[account(mut, has_one = vault)]
    pub epoch: Account<'info, Epoch>,
}

// ---------------- events / errors ----------------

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
    pub price_cents: u64,
    pub sol_pct: u64,
}

#[event]
pub struct Settled {
    pub vault: Pubkey,
    pub index: u64,
    pub target_sol_pct: u8,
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
}
