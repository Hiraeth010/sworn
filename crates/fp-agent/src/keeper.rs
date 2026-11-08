//! Keeper role: keep each agent account's decisions moving. Every step is permissionless.
//! Also: devnet-swap pool addresses and a Pyth price reader, used by the devnet tools.

use solana_sdk::{pubkey::Pubkey, signature::Keypair};

use crate::{ix, state, Action, Chain, Result};
use fp_core::math;
use proof_registry::status;

/// devnet-swap's program id (programs/devnet-swap): agent-vault's SWAP_PROGRAM in a devnet build.
pub const DEVNET_SWAP: Pubkey = solana_sdk::pubkey!("4Zzt3ekkjiy67ezc9hbbZH2U8iSN8cmb1dWVPemdNoDW");

/// devnet-swap's oracle-priced pool for a base token, and its token accounts.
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
                        done.push(Action::CloseDecision(idx));
                    }
                    status::FINAL => {
                        let cfg = state::agent_config(c)?;
                        if now > job.challenge_end + cfg.execute_secs as i64 {
                            c.send(vec![ix::close_decision(&self.agent, idx, &job.model)], &[&self.key])?;
                            done.push(Action::CloseDecision(idx));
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
