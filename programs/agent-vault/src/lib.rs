//! agent-vault: an AI agent's own funds, traded only on FlashProve-proven model replies.
//!
//! An operator (the agent's key) creates an agent account with a fixed list of tokens it may hold
//! and a fixed table of allowed replies, each mapped to an action ("BUY BONK" → spend 25% of the
//! USDC on BONK). For each decision the agent writes ITS OWN prompt (any data it likes: posts, new
//! pools, wallet flows), and the program posts it to proof-registry as a job, logging the full
//! prompt on-chain. A bonded prover answers with the committed model and proves the reply. The
//! agent's funds move only through `execute_decision`, which needs that final, proven job and does
//! exactly the action its reply names. A proven decision the operator doesn't execute in time is
//! recorded as skipped, in public.
//!
//! What this shows: every trade from the account was the committed model's reply to a published
//! prompt. What it doesn't: that the prompt's inputs are true (the agent wrote them), or that the
//! trade price was good (the operator sets min_out on their own money). v1 takes no outside deposits.

use anchor_lang::prelude::*;
use anchor_lang::solana_program::{hash::hash, instruction::{AccountMeta, Instruction}, program::invoke_signed, pubkey, system_instruction};
use anchor_spl::token::{self, Mint, Token, TokenAccount, Transfer};
use proof_registry::{program::ProofRegistry, Job, Model};

declare_id!("5hMc1QehTPwbBZ8MDnS8KMr62j7MQGSYjw16nFmmkZ5u");

pub const JUPITER_V6: Pubkey = pubkey!("JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4");
#[cfg(not(feature = "devnet"))]
pub const SWAP_PROGRAM: Pubkey = JUPITER_V6;
#[cfg(feature = "devnet")]
pub const SWAP_PROGRAM: Pubkey = pubkey!("4Zzt3ekkjiy67ezc9hbbZH2U8iSN8cmb1dWVPemdNoDW");

pub const MAX_MINTS: usize = 8;
pub const MAX_ANSWERS: usize = 32;
pub const ANSWER_TOKENS: usize = 4;
pub const WINDOW: usize = 1024;

pub mod kind {
    pub const HOLD: u8 = 0;
    /// Spend `pct`% of the USDC on the slot's token.
    pub const BUY: u8 = 1;
    /// Sell `pct`% of the slot's token for USDC.
    pub const SELL: u8 = 2;
}

pub mod decision_state {
    pub const REQUESTED: u8 = 0;
    pub const EXECUTED: u8 = 1;
    /// Proven reply was HOLD, an unknown reply, or a trade too small to make.
    pub const HELD: u8 = 2;
    /// No final proof (rejected, expired, or the dispute timed out).
    pub const VOIDED: u8 = 3;
    /// Proven reply named a trade, but the operator didn't execute it in time.
    pub const SKIPPED: u8 = 4;
}

pub const NO_ANSWER: u8 = 255;

#[program]
pub mod agent_vault {
    use super::*;

    pub fn init_config(ctx: Context<InitConfig>, p: ConfigParams) -> Result<()> {
        check_config(&p)?;
        let c = &mut ctx.accounts.config;
        c.admin = ctx.accounts.admin.key();
        c.model = ctx.accounts.model.key();
        c.usdc_mint = ctx.accounts.usdc_mint.key();
        c.bump = ctx.bumps.config;
        set_config(c, &p);
        Ok(())
    }

    pub fn update_config(ctx: Context<AdminConfig>, p: ConfigParams, new_admin: Pubkey) -> Result<()> {
        check_config(&p)?;
        let c = &mut ctx.accounts.config;
        set_config(c, &p);
        c.admin = new_admin;
        Ok(())
    }

    /// Create an agent account with its allowed replies (fixed for its life) and its USDC hold.
    pub fn create_agent(ctx: Context<CreateAgent>, id: u64, name: [u8; 32], max_reply: u8, answers: Vec<AnswerArg>) -> Result<()> {
        require!(!answers.is_empty() && answers.len() <= MAX_ANSWERS, AgentError::BadAnswers);
        let longest = answers.iter().map(|a| a.tokens.len()).max().unwrap_or(0);
        require!(max_reply as usize >= longest + 1 && max_reply as usize <= proof_registry::MAX_REPLY, AgentError::BadAnswers);
        let a = &mut ctx.accounts.agent;
        for (i, x) in answers.iter().enumerate() {
            require!(!x.tokens.is_empty() && x.tokens.len() <= ANSWER_TOKENS, AgentError::BadAnswers);
            require!(x.slot < MAX_MINTS as u8, AgentError::BadAnswers);
            match x.kind {
                kind::HOLD => require!(x.pct == 0, AgentError::BadAnswers),
                kind::BUY | kind::SELL => require!((1..=100).contains(&x.pct), AgentError::BadAnswers),
                _ => return err!(AgentError::BadAnswers),
            }
            require!(answers[..i].iter().all(|y| y.tokens != x.tokens), AgentError::BadAnswers);
            let mut t = [0u32; ANSWER_TOKENS];
            t[..x.tokens.len()].copy_from_slice(&x.tokens);
            a.answers[i] = AgentAnswer { tokens: t, len: x.tokens.len() as u8, kind: x.kind, slot: x.slot, pct: x.pct };
        }
        a.answers_len = answers.len() as u8;
        a.operator = ctx.accounts.operator.key();
        a.id = id;
        a.name = name;
        a.usdc_mint = ctx.accounts.usdc_mint.key();
        a.usdc_hold = ctx.accounts.usdc_hold.key();
        a.prompt = ctx.accounts.prompt.key();
        a.max_reply = max_reply;
        a.model = ctx.accounts.model.key();
        a.created_ts = Clock::get()?.unix_timestamp;
        a.bump = ctx.bumps.agent;
        ctx.accounts.prompt.load_init()?.agent = a.key();
        let key = a.key();
        ctx.accounts.config.agents += 1;
        emit!(AgentCreated { agent: key, operator: ctx.accounts.operator.key() });
        Ok(())
    }

    /// Add a token the agent may trade, as the next slot. Only before the first decision, so a
    /// reply's meaning never changes.
    pub fn add_mint(ctx: Context<AddMint>) -> Result<()> {
        let a = &mut ctx.accounts.agent;
        require!(a.next_decision == 0, AgentError::Locked);
        require!((a.n_mints as usize) < MAX_MINTS, AgentError::TooManyMints);
        require_keys_neq!(ctx.accounts.mint.key(), a.usdc_mint, AgentError::BadMint);
        let n = a.n_mints as usize;
        require!(a.mints[..n].iter().all(|m| *m != ctx.accounts.mint.key()), AgentError::BadMint);
        a.mints[n] = ctx.accounts.mint.key();
        a.holds[n] = ctx.accounts.hold.key();
        a.n_mints += 1;
        Ok(())
    }

    /// Operator takes funds out of one of the agent's holds (not while a decision is open).
    pub fn withdraw(ctx: Context<Withdraw>, amount: u64) -> Result<()> {
        let a = &ctx.accounts.agent;
        require!(!a.open, AgentError::DecisionOpen);
        require!(a.is_hold(&ctx.accounts.hold.key()), AgentError::NotAHold);
        let id = a.id.to_le_bytes();
        let seeds: &[&[u8]] = &[b"agent", a.operator.as_ref(), &id, &[a.bump]];
        token::transfer(
            CpiContext::new_with_signer(
                ctx.accounts.token_program.to_account_info(),
                Transfer { from: ctx.accounts.hold.to_account_info(), to: ctx.accounts.to.to_account_info(), authority: ctx.accounts.agent.to_account_info() },
                &[seeds],
            ),
            amount,
        )?;
        emit!(Withdrawn { agent: ctx.accounts.agent.key(), hold: ctx.accounts.hold.key(), amount });
        Ok(())
    }

    /// Stage the next prompt (token ids, in chunks: a transaction carries ~250 tokens).
    pub fn write_prompt(ctx: Context<WritePrompt>, offset: u16, tokens: Vec<u32>, len: u16) -> Result<()> {
        require!(!ctx.accounts.agent.open, AgentError::DecisionOpen);
        let mut b = ctx.accounts.prompt.load_mut()?;
        let end = offset as usize + tokens.len();
        require!(end <= WINDOW && len as usize <= WINDOW, AgentError::PromptTooLong);
        b.tokens[offset as usize..end].copy_from_slice(&tokens);
        b.len = len;
        Ok(())
    }

    /// Post the staged prompt as a proof-registry job (the agent PDA is the requester) and open a
    /// decision. The full prompt goes into the transaction log.
    pub fn request_decision(ctx: Context<RequestDecision>) -> Result<()> {
        let a = &ctx.accounts.agent;
        require!(!a.open, AgentError::DecisionOpen);
        let cfg = &ctx.accounts.config;
        let prompt: Vec<u32> = {
            let b = ctx.accounts.prompt.load()?;
            require!(b.len > 0 && b.len as usize + a.max_reply as usize <= WINDOW, AgentError::PromptTooLong);
            b.tokens[..b.len as usize].to_vec()
        };
        let index = a.next_decision;
        let id = a.id.to_le_bytes();
        let seeds: &[&[u8]] = &[b"agent", a.operator.as_ref(), &id, &[a.bump]];
        proof_registry::cpi::post_job(
            CpiContext::new_with_signer(
                ctx.accounts.registry_program.to_account_info(),
                proof_registry::cpi::accounts::PostJob {
                    payer: ctx.accounts.operator.to_account_info(),
                    requester: ctx.accounts.agent.to_account_info(),
                    model: ctx.accounts.model.to_account_info(),
                    job: ctx.accounts.job.to_account_info(),
                    system_program: ctx.accounts.system_program.to_account_info(),
                },
                &[seeds],
            ),
            index,
            prompt.clone(),
            a.max_reply as u16,
            cfg.attest_secs,
            cfg.prover,
            cfg.job_fee_lamports,
        )?;
        if cfg.decision_fee_lamports > 0 {
            anchor_lang::solana_program::program::invoke(
                &system_instruction::transfer(&ctx.accounts.operator.key(), &ctx.accounts.treasury.key(), cfg.decision_fee_lamports),
                &[ctx.accounts.operator.to_account_info(), ctx.accounts.treasury.to_account_info(), ctx.accounts.system_program.to_account_info()],
            )?;
        }
        let bytes: Vec<u8> = prompt.iter().flat_map(|t| t.to_le_bytes()).collect();
        let d = &mut ctx.accounts.decision;
        d.agent = ctx.accounts.agent.key();
        d.index = index;
        d.job = ctx.accounts.job.key();
        d.state = decision_state::REQUESTED;
        d.requested_ts = Clock::get()?.unix_timestamp;
        d.prompt_len = prompt.len() as u16;
        d.prompt_hash = hash(&bytes).to_bytes();
        d.answer = NO_ANSWER;
        d.bump = ctx.bumps.decision;
        let (agent_key, job_key, prompt_hash) = (d.agent, d.job, d.prompt_hash);
        let a = &mut ctx.accounts.agent;
        a.open = true;
        a.open_index = index;
        a.next_decision = index + 1;
        emit!(DecisionRequested { agent: agent_key, index, job: job_key, prompt_hash, prompt });
        Ok(())
    }

    /// Do what the proven reply says. `min_out` and the swap route are the operator's (their own
    /// money); the program fixes the side, the token and the amount, and checks what moved.
    pub fn execute_decision<'info>(ctx: Context<'_, '_, 'info, 'info, ExecuteDecision<'info>>, min_out: u64, route_data: Vec<u8>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let cfg_execute = ctx.accounts.config.execute_secs as i64;
        let agent_key = ctx.accounts.agent.key();
        let (answer, proof_sha, proof_uri) = {
            let j = ctx.accounts.job.load()?;
            require_keys_eq!(j.requester, agent_key, AgentError::WrongJob);
            require!(j.job_id == ctx.accounts.decision.index, AgentError::WrongJob);
            require!(j.status == proof_registry::status::FINAL, AgentError::NotFinal);
            require!(now <= j.challenge_end + cfg_execute, AgentError::TooLate);
            let a = &ctx.accounts.agent;
            let answers = a.answers[..a.answers_len as usize].iter().map(|x| &x.tokens[..x.len as usize]);
            (fp_core::answer::match_answer(j.reply(), &ctx.accounts.model.end_tokens, answers), j.proof_sha256, j.proof_uri)
        };
        require!(ctx.accounts.decision.state == decision_state::REQUESTED, AgentError::WrongState);
        {
            let d = &mut ctx.accounts.decision;
            d.proof_sha256 = proof_sha;
            d.proof_uri = proof_uri;
            d.executed_ts = now;
        }
        let a = &ctx.accounts.agent;
        let Some(i) = answer else {
            return finish(&mut ctx.accounts.agent, &mut ctx.accounts.decision, decision_state::HELD, NO_ANSWER, None);
        };
        let ans = a.answers[i];
        if ans.kind == kind::HOLD || ans.slot >= a.n_mints {
            return finish(&mut ctx.accounts.agent, &mut ctx.accounts.decision, decision_state::HELD, i as u8, Some(ans));
        }
        let slot_hold = a.holds[ans.slot as usize];
        let (src_key, dst_key) = if ans.kind == kind::BUY { (a.usdc_hold, slot_hold) } else { (slot_hold, a.usdc_hold) };
        require_keys_eq!(ctx.accounts.source.key(), src_key, AgentError::NotAHold);
        require_keys_eq!(ctx.accounts.dest.key(), dst_key, AgentError::NotAHold);
        // The route may touch no other hold of this agent.
        for acc in ctx.remaining_accounts.iter() {
            if a.is_hold(acc.key) && *acc.key != src_key && *acc.key != dst_key {
                return err!(AgentError::RouteTampered);
            }
        }
        let src0 = ctx.accounts.source.amount;
        let dst0 = ctx.accounts.dest.amount;
        let amount_in = ((src0 as u128 * ans.pct as u128) / 100) as u64;
        if amount_in == 0 {
            return finish(&mut ctx.accounts.agent, &mut ctx.accounts.decision, decision_state::HELD, i as u8, Some(ans));
        }

        let metas: Vec<AccountMeta> = ctx
            .remaining_accounts
            .iter()
            .map(|x| AccountMeta { pubkey: *x.key, is_signer: x.is_signer || *x.key == agent_key, is_writable: x.is_writable })
            .collect();
        let mut infos = ctx.remaining_accounts.to_vec();
        infos.push(ctx.accounts.swap_program.to_account_info());
        let id = a.id.to_le_bytes();
        let seeds: &[&[u8]] = &[b"agent", a.operator.as_ref(), &id, &[a.bump]];
        invoke_signed(&Instruction { program_id: SWAP_PROGRAM, accounts: metas, data: route_data }, &infos, &[seeds])?;

        ctx.accounts.source.reload()?;
        ctx.accounts.dest.reload()?;
        for ta in [&ctx.accounts.source, &ctx.accounts.dest] {
            require_keys_eq!(ta.owner, agent_key, AgentError::RouteTampered);
            require!(ta.delegate.is_none() && ta.close_authority.is_none(), AgentError::RouteTampered);
        }
        let spent = src0.saturating_sub(ctx.accounts.source.amount);
        let received = ctx.accounts.dest.amount.saturating_sub(dst0);
        require!(ctx.accounts.dest.amount >= dst0, AgentError::RouteTampered);
        require!(spent > 0 && spent <= amount_in, AgentError::TradeTooBig);
        require!(received >= min_out, AgentError::Slippage);
        {
            let d = &mut ctx.accounts.decision;
            d.spent = spent;
            d.received = received;
        }
        ctx.accounts.agent.executed += 1;
        emit!(DecisionExecuted { agent: agent_key, index: ctx.accounts.decision.index, answer: i as u8, spent, received });
        finish(&mut ctx.accounts.agent, &mut ctx.accounts.decision, decision_state::EXECUTED, i as u8, Some(ans))
    }

    /// Close an open decision that can't execute: no final proof, or the operator let the execute
    /// window pass (then the proven reply is still recorded, as SKIPPED). Permissionless.
    pub fn close_decision(ctx: Context<CloseDecision>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        require!(ctx.accounts.decision.state == decision_state::REQUESTED, AgentError::WrongState);
        let agent_key = ctx.accounts.agent.key();
        let j = ctx.accounts.job.load()?;
        require_keys_eq!(j.requester, agent_key, AgentError::WrongJob);
        require!(j.job_id == ctx.accounts.decision.index, AgentError::WrongJob);
        let (state, answer) = match j.status {
            proof_registry::status::REJECTED | proof_registry::status::EXPIRED | proof_registry::status::VOIDED => (decision_state::VOIDED, None),
            proof_registry::status::FINAL if now > j.challenge_end + ctx.accounts.config.execute_secs as i64 => {
                let a = &ctx.accounts.agent;
                let answers = a.answers[..a.answers_len as usize].iter().map(|x| &x.tokens[..x.len as usize]);
                let m = fp_core::answer::match_answer(j.reply(), &ctx.accounts.model.end_tokens, answers);
                let traded = m.map(|i| a.answers[i].kind != kind::HOLD).unwrap_or(false);
                (if traded { decision_state::SKIPPED } else { decision_state::HELD }, m)
            }
            _ => return err!(AgentError::NotClosable),
        };
        {
            let d = &mut ctx.accounts.decision;
            d.proof_sha256 = j.proof_sha256;
            d.proof_uri = j.proof_uri;
        }
        drop(j);
        let ans = answer.map(|i| ctx.accounts.agent.answers[i]);
        finish(&mut ctx.accounts.agent, &mut ctx.accounts.decision, state, answer.map(|i| i as u8).unwrap_or(NO_ANSWER), ans)
    }

    /// Return a finished decision's job rent to whoever paid it. Permissionless.
    /// One-time upgrade of an agent created before agents chose their model: grows the account by
    /// the `model` field and sets it to the config's default model. Anyone may pay for it.
    pub fn migrate_agent(ctx: Context<MigrateAgent>) -> Result<()> {
        let ai = ctx.accounts.agent.to_account_info();
        require_keys_eq!(*ai.owner, crate::ID, AgentError::WrongState);
        let new_len = 8 + Agent::INIT_SPACE;
        let old_len = new_len - 32;
        require!(ai.data_len() == old_len, AgentError::WrongState);
        require!(ai.try_borrow_data()?[..8] == *Agent::DISCRIMINATOR, AgentError::WrongState);
        let need = Rent::get()?.minimum_balance(new_len).saturating_sub(ai.lamports());
        if need > 0 {
            anchor_lang::system_program::transfer(
                CpiContext::new(ctx.accounts.system_program.to_account_info(), anchor_lang::system_program::Transfer { from: ctx.accounts.payer.to_account_info(), to: ai.clone() }),
                need,
            )?;
        }
        ai.realloc(new_len, false)?;
        // `model` is the last field, so it sits exactly where the old account ended.
        ai.try_borrow_mut_data()?[old_len..new_len].copy_from_slice(ctx.accounts.config.model.as_ref());
        Ok(())
    }

    pub fn close_job(ctx: Context<CloseJob>) -> Result<()> {
        require!(ctx.accounts.decision.state != decision_state::REQUESTED, AgentError::WrongState);
        let a = &ctx.accounts.agent;
        let id = a.id.to_le_bytes();
        let seeds: &[&[u8]] = &[b"agent", a.operator.as_ref(), &id, &[a.bump]];
        proof_registry::cpi::close_job(CpiContext::new_with_signer(
            ctx.accounts.registry_program.to_account_info(),
            proof_registry::cpi::accounts::CloseJob {
                requester: ctx.accounts.agent.to_account_info(),
                job: ctx.accounts.job.to_account_info(),
                rent_to: ctx.accounts.rent_to.to_account_info(),
            },
            &[seeds],
        ))
    }
}

fn finish(a: &mut Agent, d: &mut Decision, state: u8, answer: u8, ans: Option<AgentAnswer>) -> Result<()> {
    d.state = state;
    d.answer = answer;
    if let Some(x) = ans {
        d.kind = x.kind;
        d.slot = x.slot;
        d.pct = x.pct;
    }
    if a.open && a.open_index == d.index {
        a.open = false;
    }
    Ok(())
}

fn check_config(p: &ConfigParams) -> Result<()> {
    require!(p.attest_secs >= 60 && p.execute_secs >= 60, AgentError::BadParams);
    Ok(())
}

fn set_config(c: &mut AgentConfig, p: &ConfigParams) {
    c.treasury = p.treasury;
    c.prover = p.prover;
    c.job_fee_lamports = p.job_fee_lamports;
    c.decision_fee_lamports = p.decision_fee_lamports;
    c.attest_secs = p.attest_secs;
    c.execute_secs = p.execute_secs;
}

// ---------------- state ----------------

#[account]
#[derive(InitSpace)]
pub struct AgentConfig {
    pub admin: Pubkey,
    /// Receives the per-decision protocol fee.
    pub treasury: Pubkey,
    /// Default model (agents created before per-agent models are migrated to it), and the prover
    /// assigned to jobs (Pubkey::default = any bonded prover).
    pub model: Pubkey,
    pub prover: Pubkey,
    pub usdc_mint: Pubkey,
    /// Escrowed for the prover in each job, and paid to the treasury per decision.
    pub job_fee_lamports: u64,
    pub decision_fee_lamports: u64,
    pub attest_secs: u32,
    /// After the challenge window ends, how long the operator has to execute.
    pub execute_secs: u32,
    pub agents: u64,
    pub bump: u8,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct ConfigParams {
    pub treasury: Pubkey,
    pub prover: Pubkey,
    pub job_fee_lamports: u64,
    pub decision_fee_lamports: u64,
    pub attest_secs: u32,
    pub execute_secs: u32,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Default, InitSpace)]
pub struct AgentAnswer {
    pub tokens: [u32; ANSWER_TOKENS],
    pub len: u8,
    pub kind: u8,
    pub slot: u8,
    pub pct: u8,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct AnswerArg {
    pub tokens: Vec<u32>,
    pub kind: u8,
    pub slot: u8,
    pub pct: u8,
}

#[account]
#[derive(InitSpace)]
pub struct Agent {
    pub operator: Pubkey,
    pub id: u64,
    /// UTF-8, zero-padded.
    pub name: [u8; 32],
    pub usdc_mint: Pubkey,
    pub usdc_hold: Pubkey,
    pub prompt: Pubkey,
    pub mints: [Pubkey; MAX_MINTS],
    pub holds: [Pubkey; MAX_MINTS],
    pub n_mints: u8,
    pub answers: [AgentAnswer; MAX_ANSWERS],
    pub answers_len: u8,
    pub max_reply: u8,
    pub next_decision: u64,
    pub open: bool,
    pub open_index: u64,
    pub executed: u64,
    pub created_ts: i64,
    pub bump: u8,
    /// proof-registry Model every decision of this agent is proved against (chosen at creation).
    pub model: Pubkey,
}

impl Agent {
    pub fn is_hold(&self, k: &Pubkey) -> bool {
        *k == self.usdc_hold || self.holds[..self.n_mints as usize].contains(k)
    }
}

/// Staging area for the next prompt, reused for every decision.
#[account(zero_copy)]
#[repr(C)]
pub struct PromptBuffer {
    pub agent: Pubkey,
    pub len: u16,
    pub _pad: [u8; 2],
    pub tokens: [u32; WINDOW],
}

#[account]
#[derive(InitSpace)]
pub struct Decision {
    pub agent: Pubkey,
    pub index: u64,
    pub job: Pubkey,
    pub state: u8,
    pub requested_ts: i64,
    pub prompt_len: u16,
    /// sha256 of the prompt's token ids (u32 LE); the prompt itself is in the request's log.
    pub prompt_hash: [u8; 32],
    /// Index of the matched allowed reply (NO_ANSWER if none), and the action it named.
    pub answer: u8,
    pub kind: u8,
    pub slot: u8,
    pub pct: u8,
    pub spent: u64,
    pub received: u64,
    pub executed_ts: i64,
    pub proof_sha256: [u8; 32],
    pub proof_uri: [u8; 64],
    pub bump: u8,
}

// ---------------- accounts ----------------

#[derive(Accounts)]
pub struct InitConfig<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(init, payer = admin, space = 8 + AgentConfig::INIT_SPACE, seeds = [b"agent_config"], bump)]
    pub config: Account<'info, AgentConfig>,
    pub model: Account<'info, Model>,
    pub usdc_mint: Account<'info, Mint>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct AdminConfig<'info> {
    pub admin: Signer<'info>,
    #[account(mut, seeds = [b"agent_config"], bump = config.bump, has_one = admin)]
    pub config: Account<'info, AgentConfig>,
}

#[derive(Accounts)]
#[instruction(id: u64)]
pub struct CreateAgent<'info> {
    #[account(mut)]
    pub operator: Signer<'info>,
    #[account(mut, seeds = [b"agent_config"], bump = config.bump, has_one = usdc_mint)]
    pub config: Box<Account<'info, AgentConfig>>,
    #[account(init, payer = operator, space = 8 + Agent::INIT_SPACE, seeds = [b"agent", operator.key().as_ref(), &id.to_le_bytes()], bump)]
    pub agent: Box<Account<'info, Agent>>,
    pub usdc_mint: Box<Account<'info, Mint>>,
    #[account(init, payer = operator, seeds = [b"hold", agent.key().as_ref(), usdc_mint.key().as_ref()], bump, token::mint = usdc_mint, token::authority = agent)]
    pub usdc_hold: Box<Account<'info, TokenAccount>>,
    #[account(init, payer = operator, space = 8 + core::mem::size_of::<PromptBuffer>(), seeds = [b"prompt", agent.key().as_ref()], bump)]
    pub prompt: AccountLoader<'info, PromptBuffer>,
    /// The committed model this agent decides with: any active model in the proof registry.
    #[account(constraint = model.active @ AgentError::ModelInactive)]
    pub model: Box<Account<'info, Model>>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

#[derive(Accounts)]
pub struct MigrateAgent<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(seeds = [b"agent_config"], bump = config.bump)]
    pub config: Box<Account<'info, AgentConfig>>,
    /// CHECK: an agent-vault Agent in the old layout; checked by owner, discriminator and length.
    #[account(mut)]
    pub agent: UncheckedAccount<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct AddMint<'info> {
    #[account(mut)]
    pub operator: Signer<'info>,
    #[account(mut, has_one = operator)]
    pub agent: Box<Account<'info, Agent>>,
    pub mint: Box<Account<'info, Mint>>,
    #[account(init, payer = operator, seeds = [b"hold", agent.key().as_ref(), mint.key().as_ref()], bump, token::mint = mint, token::authority = agent)]
    pub hold: Box<Account<'info, TokenAccount>>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

#[derive(Accounts)]
pub struct Withdraw<'info> {
    pub operator: Signer<'info>,
    #[account(has_one = operator)]
    pub agent: Box<Account<'info, Agent>>,
    #[account(mut)]
    pub hold: Box<Account<'info, TokenAccount>>,
    #[account(mut)]
    pub to: Box<Account<'info, TokenAccount>>,
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct WritePrompt<'info> {
    pub operator: Signer<'info>,
    #[account(has_one = operator, has_one = prompt)]
    pub agent: Box<Account<'info, Agent>>,
    #[account(mut)]
    pub prompt: AccountLoader<'info, PromptBuffer>,
}

#[derive(Accounts)]
pub struct RequestDecision<'info> {
    #[account(mut)]
    pub operator: Signer<'info>,
    #[account(seeds = [b"agent_config"], bump = config.bump, has_one = treasury)]
    pub config: Box<Account<'info, AgentConfig>>,
    #[account(mut, has_one = operator, has_one = prompt, has_one = model)]
    pub agent: Box<Account<'info, Agent>>,
    pub prompt: AccountLoader<'info, PromptBuffer>,
    #[account(init, payer = operator, space = 8 + Decision::INIT_SPACE, seeds = [b"decision", agent.key().as_ref(), &agent.next_decision.to_le_bytes()], bump)]
    pub decision: Box<Account<'info, Decision>>,
    pub model: Box<Account<'info, Model>>,
    /// CHECK: created by proof-registry::post_job at ["job", agent, index].
    #[account(mut)]
    pub job: UncheckedAccount<'info>,
    /// CHECK: the config's treasury (has_one); receives the decision fee.
    #[account(mut)]
    pub treasury: UncheckedAccount<'info>,
    pub registry_program: Program<'info, ProofRegistry>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct ExecuteDecision<'info> {
    pub operator: Signer<'info>,
    #[account(seeds = [b"agent_config"], bump = config.bump)]
    pub config: Box<Account<'info, AgentConfig>>,
    #[account(mut, has_one = operator, has_one = model)]
    pub agent: Box<Account<'info, Agent>>,
    #[account(mut, has_one = agent, has_one = job)]
    pub decision: Box<Account<'info, Decision>>,
    pub job: AccountLoader<'info, Job>,
    pub model: Box<Account<'info, Model>>,
    #[account(mut)]
    pub source: Box<Account<'info, TokenAccount>>,
    #[account(mut)]
    pub dest: Box<Account<'info, TokenAccount>>,
    /// CHECK: Jupiter v6 (or devnet-swap in a devnet build).
    #[account(address = SWAP_PROGRAM)]
    pub swap_program: UncheckedAccount<'info>,
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct CloseDecision<'info> {
    #[account(seeds = [b"agent_config"], bump = config.bump)]
    pub config: Box<Account<'info, AgentConfig>>,
    #[account(mut, has_one = model)]
    pub agent: Box<Account<'info, Agent>>,
    #[account(mut, has_one = agent, has_one = job)]
    pub decision: Box<Account<'info, Decision>>,
    pub job: AccountLoader<'info, Job>,
    pub model: Box<Account<'info, Model>>,
}

#[derive(Accounts)]
pub struct CloseJob<'info> {
    pub agent: Box<Account<'info, Agent>>,
    #[account(has_one = agent, has_one = job)]
    pub decision: Box<Account<'info, Decision>>,
    /// CHECK: the decision's job; proof-registry checks status, requester and payee.
    #[account(mut)]
    pub job: UncheckedAccount<'info>,
    /// CHECK: the job's fee payer; checked by proof-registry.
    #[account(mut)]
    pub rent_to: UncheckedAccount<'info>,
    pub registry_program: Program<'info, ProofRegistry>,
}

// ---------------- events / errors ----------------

#[event]
pub struct AgentCreated {
    pub agent: Pubkey,
    pub operator: Pubkey,
}

#[event]
pub struct DecisionRequested {
    pub agent: Pubkey,
    pub index: u64,
    pub job: Pubkey,
    pub prompt_hash: [u8; 32],
    /// The full prompt, as token ids: anyone can decode it and read what the agent saw.
    pub prompt: Vec<u32>,
}

#[event]
pub struct DecisionExecuted {
    pub agent: Pubkey,
    pub index: u64,
    pub answer: u8,
    pub spent: u64,
    pub received: u64,
}

#[event]
pub struct Withdrawn {
    pub agent: Pubkey,
    pub hold: Pubkey,
    pub amount: u64,
}

#[error_code]
pub enum AgentError {
    #[msg("bad config params")]
    BadParams,
    #[msg("allowed replies invalid (1-32, 1-4 tokens each, distinct, valid action)")]
    BadAnswers,
    #[msg("tokens are locked after the first decision")]
    Locked,
    #[msg("at most 8 tokens")]
    TooManyMints,
    #[msg("bad token mint")]
    BadMint,
    #[msg("a decision is open")]
    DecisionOpen,
    #[msg("not one of this agent's token accounts")]
    NotAHold,
    #[msg("prompt empty or too long for the window")]
    PromptTooLong,
    #[msg("job does not belong to this decision")]
    WrongJob,
    #[msg("job is not final")]
    NotFinal,
    #[msg("too late to execute; close the decision instead")]
    TooLate,
    #[msg("decision in wrong state")]
    WrongState,
    #[msg("route touched accounts it must not")]
    RouteTampered,
    #[msg("route spent more than the decision allows")]
    TradeTooBig,
    #[msg("received less than min_out")]
    Slippage,
    #[msg("decision can't be closed yet")]
    NotClosable,
    #[msg("model is not an active model in the proof registry")]
    ModelInactive,
}
