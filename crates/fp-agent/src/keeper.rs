//! Keeper role: drive the epoch loop. Every step is permissionless; the keeper also pays each
//! epoch's job fee and rent (it calls `snapshot`).

use solana_sdk::{instruction::AccountMeta, pubkey::Pubkey, signature::Keypair, signer::Signer};

use crate::{ix, state, Action, Chain, Result};
use fp_core::math;
use proof_registry::status;
use proven_vault::state::{epoch_state, Vault};

/// Builds the swap route for `execute`: remaining accounts, route data, extra signers.
pub trait Executor {
    fn route(&mut self, c: &dyn Chain, vault_key: &Pubkey, v: &Vault, plan: &math::TradePlan) -> Result<(Vec<AccountMeta>, Vec<u8>, Vec<Keypair>)>;
    /// The program the vault build trades through (its `SWAP_PROGRAM`).
    fn swap_program(&self) -> Pubkey {
        proven_vault::JUPITER_V6
    }
}

/// devnet-swap's program id (programs/devnet-swap), the vault's SWAP_PROGRAM in a devnet build.
pub const DEVNET_SWAP: Pubkey = solana_sdk::pubkey!("4Zzt3ekkjiy67ezc9hbbZH2U8iSN8cmb1dWVPemdNoDW");

/// Routes through devnet-swap's oracle-priced pool for the vault's base token: spend the plan's
/// max_in, ask for its min_out.
pub struct DevnetSwap;

impl DevnetSwap {
    pub fn pool(usdc_mint: &Pubkey, base_mint: &Pubkey) -> Pubkey {
        Pubkey::find_program_address(&[b"pool2", usdc_mint.as_ref(), base_mint.as_ref()], &DEVNET_SWAP).0
    }
    pub fn pool_accounts(pool: &Pubkey) -> (Pubkey, Pubkey) {
        let usdc = Pubkey::find_program_address(&[b"usdc", pool.as_ref()], &DEVNET_SWAP).0;
        let base = Pubkey::find_program_address(&[b"wsol", pool.as_ref()], &DEVNET_SWAP).0;
        (usdc, base)
    }
}

impl Executor for DevnetSwap {
    fn route(&mut self, c: &dyn Chain, vault_key: &Pubkey, v: &Vault, plan: &math::TradePlan) -> Result<(Vec<AccountMeta>, Vec<u8>, Vec<Keypair>)> {
        let pool = Self::pool(&v.usdc_mint, &v.base_mint);
        let pa = c.account(&pool).ok_or_else(|| format!("no devnet-swap pool for {}", v.base_mint))?;
        let p = <devnet_swap::Pool as anchor_lang::AccountDeserialize>::try_deserialize(&mut &pa.data[..]).map_err(|e| e.to_string())?;
        let (pool_usdc, pool_base) = Self::pool_accounts(&pool);
        let (user_in, user_out, pool_in, pool_out) = match plan.side {
            math::Side::BuyBase => (v.usdc_vault, v.base_vault, pool_usdc, pool_base),
            math::Side::SellBase => (v.base_vault, v.usdc_vault, pool_base, pool_usdc),
        };
        let metas = vec![
            AccountMeta::new_readonly(*vault_key, false), // not a tx signer: the vault program signs for its PDA in the CPI
            AccountMeta::new(user_in, false),
            AccountMeta::new(user_out, false),
            AccountMeta::new_readonly(pool, false),
            AccountMeta::new(pool_in, false),
            AccountMeta::new(pool_out, false),
            AccountMeta::new_readonly(p.price_update, false),
            AccountMeta::new_readonly(spl_token::ID, false),
        ];
        // Anchor instruction: sha256("global:swap")[..8] ++ amount_in ++ min_out
        let mut data = anchor_lang::solana_program::hash::hash(b"global:swap").to_bytes()[..8].to_vec();
        data.extend_from_slice(&plan.max_in.to_le_bytes());
        data.extend_from_slice(&plan.min_out.to_le_bytes());
        Ok((metas, data, vec![]))
    }
    fn swap_program(&self) -> Pubkey {
        DEVNET_SWAP
    }
}

/// Read a Pyth PriceUpdateV2 account: (pico-USD price, publish_time).
pub fn read_price(c: &dyn Chain, key: &Pubkey) -> Result<(u64, i64)> {
    let a = c.account(key).ok_or("price account not found")?;
    let d = &a.data;
    if d.len() < 41 + 60 || d[40] != 1 {
        return Err("price account: unexpected layout or not fully verified".into());
    }
    let m = 41;
    let i64_at = |o: usize| i64::from_le_bytes(d[o..o + 8].try_into().unwrap());
    let price = i64_at(m + 32);
    let expo = i32::from_le_bytes(d[m + 48..m + 52].try_into().unwrap());
    let publish = i64_at(m + 52);
    let pico = math::pyth_to_pico(price, expo).ok_or("bad price")?;
    Ok((pico, publish))
}

fn token_amount(c: &dyn Chain, k: &Pubkey) -> Result<u64> {
    use solana_sdk::program_pack::Pack;
    let a = c.account(k).ok_or_else(|| format!("token account {k} not found"))?;
    Ok(spl_token::state::Account::unpack(&a.data).map_err(|e| e.to_string())?.amount)
}

pub struct Keeper {
    pub key: Keypair,
    pub vault: Pubkey,
    pub price: Pubkey,
    pub executor: Option<Box<dyn Executor>>,
    /// First epoch index that may still have a job to close (0 = scan from the start).
    pub reclaim_from: u64,
}

impl Keeper {
    /// Do every step that is due now (at most a few), returning what was done.
    pub fn tick(&mut self, c: &mut dyn Chain) -> Result<Vec<Action>> {
        let mut done = vec![];
        for _ in 0..4 {
            match self.step(c)? {
                Some(a) => done.push(a),
                None => break,
            }
        }
        // Reclaiming is housekeeping: a failure there is logged, never hides the epoch steps above.
        for _ in 0..4 {
            match self.reclaim(c) {
                Ok(Some(a)) => done.push(a),
                Ok(None) => break,
                Err(e) => {
                    eprintln!("keeper: reclaim: {}", e.lines().next().unwrap_or(""));
                    break;
                }
            }
        }
        Ok(done)
    }

    /// Close the job of the oldest finished epoch that still has one, so its rent (~0.03 SOL)
    /// comes back to whoever paid for the snapshot. A job left unfinished by a voided epoch is
    /// finalized or expired first; one under challenge waits for the verifiers' vote.
    pub fn reclaim(&mut self, c: &mut dyn Chain) -> Result<Option<Action>> {
        let v = state::vault(c, &self.vault)?;
        let now = c.now();
        while self.reclaim_from.max(1) < v.next_epoch {
            let idx = self.reclaim_from.max(1);
            if v.epoch_open && idx == v.open_epoch {
                return Ok(None);
            }
            let job_key = state::job_pda(&self.vault, idx);
            let epoch_key = state::epoch_pda(&self.vault, idx);
            if c.account(&epoch_key).is_none() || c.account(&job_key).is_none() {
                self.reclaim_from = idx + 1; // epoch skipped, or job already closed
                continue;
            }
            let Ok(e) = state::epoch(c, &epoch_key) else {
                self.reclaim_from = idx + 1; // an epoch in an older account layout: leave it
                continue;
            };
            if e.state != epoch_state::EXECUTED && e.state != epoch_state::VOIDED {
                return Ok(None);
            }
            let job = state::job(c, &job_key)?;
            return match job.status {
                status::FINAL | status::REJECTED | status::EXPIRED | status::VOIDED => {
                    c.send(vec![ix::close_job(&self.vault, idx, &job.fee_payer)], &[&self.key])?;
                    self.reclaim_from = idx + 1;
                    Ok(Some(Action::CloseJob(idx)))
                }
                status::ATTESTED if now >= job.challenge_end => {
                    c.send(vec![ix::finalize(&job_key, &job.prover)], &[&self.key])?;
                    Ok(Some(Action::Finalize(idx)))
                }
                status::POSTED if now > job.attest_deadline => {
                    c.send(vec![ix::expire(&job_key, &job.fee_payer)], &[&self.key])?;
                    Ok(Some(Action::Expire(idx)))
                }
                _ => Ok(None), // still in its window or under challenge
            };
        }
        Ok(None)
    }

    fn step(&mut self, c: &mut dyn Chain) -> Result<Option<Action>> {
        let v = state::vault(c, &self.vault)?;
        let now = c.now();
        let me = self.key.pubkey();

        if !v.epoch_open {
            if v.template == Pubkey::default() {
                return Ok(None);
            }
            let current = ((now - v.genesis_ts) / v.epoch_secs as i64) as u64;
            if current < v.next_epoch {
                return Ok(None);
            }
            let start = v.genesis_ts + current as i64 * v.epoch_secs as i64;
            let (_, publish) = read_price(c, &self.price)?;
            if publish < start || publish > start + v.snapshot_window_secs as i64 {
                return Ok(None); // no usable oracle update for this epoch (yet, or any more)
            }
            c.send(vec![ix::snapshot(&me, &self.vault, &v, &self.price, current)], &[&self.key])?;
            return Ok(Some(Action::Snapshot(current)));
        }

        let idx = v.open_epoch;
        let e = state::epoch(c, &state::epoch_pda(&self.vault, idx))?;
        let job_key = state::job_pda(&self.vault, idx);
        match e.state {
            epoch_state::SNAPSHOTTED => {
                let job = state::job(c, &job_key)?;
                match job.status {
                    status::ATTESTED if now >= job.challenge_end => {
                        c.send(vec![ix::finalize(&job_key, &job.prover)], &[&self.key])?;
                        Ok(Some(Action::Finalize(idx)))
                    }
                    status::POSTED if now > job.attest_deadline => {
                        c.send(vec![ix::expire(&job_key, &job.fee_payer)], &[&self.key])?;
                        Ok(Some(Action::Expire(idx)))
                    }
                    status::FINAL | status::REJECTED | status::EXPIRED | status::VOIDED => {
                        c.send(vec![ix::settle(&self.vault, &v, idx, &e.template)], &[&self.key])?;
                        Ok(Some(Action::Settle(idx)))
                    }
                    _ if now > e.publish_time + v.epoch_secs as i64 => {
                        c.send(vec![ix::void_stale(&self.vault, idx)], &[&self.key])?;
                        Ok(Some(Action::VoidStale(idx)))
                    }
                    _ => Ok(None),
                }
            }
            epoch_state::SETTLED => {
                if now > e.execute_deadline {
                    c.send(vec![ix::void_stale(&self.vault, idx)], &[&self.key])?;
                    return Ok(Some(Action::VoidStale(idx)));
                }
                let Some(exec) = self.executor.as_mut() else { return Ok(None) };
                let swap_program = exec.swap_program();
                let (price, _) = read_price(c, &self.price)?;
                let (usdc, base) = (token_amount(c, &v.usdc_vault)?, token_amount(c, &v.base_vault)?);
                let plan = math::plan_trade(usdc, base, v.base_decimals, price, e.target_pct, v.max_move_bps as u64, v.max_slippage_bps as u64, v.min_trade_micro);
                let (route, data, extra) = match plan {
                    Some(p) => exec.route(c, &self.vault, &v, &p)?,
                    None => (vec![], vec![], vec![]), // nothing to trade: execute closes the epoch
                };
                let mut signers: Vec<&Keypair> = vec![&self.key];
                signers.extend(extra.iter());
                c.send(vec![ix::execute(&me, &self.vault, &v, idx, &self.price, &swap_program, route, data)], &signers)?;
                Ok(Some(Action::Execute(idx)))
            }
            _ => Ok(None),
        }
    }
}

/// Keeps an agent account's decisions moving (all permissionless): finalize or expire its job,
/// close a decision that can no longer execute, and return finished jobs' rent to their payer.
/// Executing a trade is the agent's own job (it picks the route and its slippage limit).
pub struct AgentKeeper {
    pub key: Keypair,
    pub agent: Pubkey,
    pub reclaim_from: u64,
}

impl AgentKeeper {
    pub fn tick(&mut self, c: &mut dyn Chain) -> Result<Vec<Action>> {
        let mut done = vec![];
        let a = state::agent(c, &self.agent)?;
        let now = c.now();
        if a.open {
            let idx = a.open_index;
            let job_key = state::job_pda(&self.agent, idx);
            if let Ok(job) = state::job(c, &job_key) {
                match job.status {
                    status::ATTESTED if now >= job.challenge_end => {
                        c.send(vec![ix::finalize(&job_key, &job.prover)], &[&self.key])?;
                        done.push(Action::Finalize(idx));
                    }
                    status::POSTED if now > job.attest_deadline => {
                        c.send(vec![ix::expire(&job_key, &job.fee_payer)], &[&self.key])?;
                        done.push(Action::Expire(idx));
                    }
                    status::REJECTED | status::EXPIRED | status::VOIDED => {
                        c.send(vec![ix::close_decision(&self.agent, idx, &job.model)], &[&self.key])?;
                        done.push(Action::VoidStale(idx));
                    }
                    status::FINAL => {
                        let cfg = state::agent_config(c)?;
                        if now > job.challenge_end + cfg.execute_secs as i64 {
                            c.send(vec![ix::close_decision(&self.agent, idx, &job.model)], &[&self.key])?;
                            done.push(Action::VoidStale(idx));
                        }
                    }
                    _ => {}
                }
            }
        }
        // Reclaim job rent for finished decisions.
        let a = state::agent(c, &self.agent)?;
        while self.reclaim_from < a.next_decision {
            let idx = self.reclaim_from;
            if a.open && idx == a.open_index {
                break;
            }
            let job_key = state::job_pda(&self.agent, idx);
            let Ok(job) = state::job(c, &job_key) else {
                self.reclaim_from += 1;
                continue;
            };
            let Ok(d) = state::decision(c, &state::decision_pda(&self.agent, idx)) else {
                self.reclaim_from += 1;
                continue;
            };
            if d.state == agent_vault::decision_state::REQUESTED || !matches!(job.status, status::FINAL | status::REJECTED | status::EXPIRED | status::VOIDED) {
                break;
            }
            if let Err(e) = c.send(vec![ix::close_agent_job(&self.agent, idx, &job.fee_payer)], &[&self.key]) {
                eprintln!("agent keeper: reclaim {idx}: {}", e.lines().next().unwrap_or(""));
                break;
            }
            done.push(Action::CloseJob(idx));
            self.reclaim_from += 1;
        }
        Ok(done)
    }
}
