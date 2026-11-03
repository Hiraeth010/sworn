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
}

/// Read a Pyth PriceUpdateV2 account: (micro-USD price, publish_time).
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
    let micro = math::pyth_to_micro(price, expo).ok_or("bad price")?;
    Ok((micro, publish))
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
        Ok(done)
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
                        c.send(vec![ix::settle(&self.vault, &v, idx, &e.tables)], &[&self.key])?;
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
                let (price, _) = read_price(c, &self.price)?;
                let (usdc, sol) = (token_amount(c, &v.usdc_vault)?, token_amount(c, &v.sol_vault)?);
                let plan = math::plan_trade(usdc, sol, price, e.target_sol_pct, v.max_move_bps as u64, v.max_slippage_bps as u64, v.min_trade_micro);
                let (route, data, extra) = match plan {
                    Some(p) => exec.route(c, &self.vault, &v, &p)?,
                    None => (vec![], vec![], vec![]), // nothing to trade: execute closes the epoch
                };
                let mut signers: Vec<&Keypair> = vec![&self.key];
                signers.extend(extra.iter());
                c.send(vec![ix::execute(&me, &self.vault, &v, idx, &self.price, route, data)], &signers)?;
                Ok(Some(Action::Execute(idx)))
            }
            _ => Ok(None),
        }
    }
}
