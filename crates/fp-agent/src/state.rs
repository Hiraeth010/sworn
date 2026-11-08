//! Reading program accounts and deriving PDAs.

use anchor_lang::AccountDeserialize;
use solana_sdk::pubkey::Pubkey;

use crate::{Chain, Result};
use proof_registry::{Job, Model, Prover};

pub const REG: Pubkey = proof_registry::ID;
pub const AGT: Pubkey = agent_vault::ID;

/// The index of the job an agent account is working on now (one job per decision, under the
/// registry's ["job", agent, index] seeds): the open decision, else the last one made.
pub fn current_job(c: &dyn Chain, agent_key: &Pubkey) -> Result<Option<u64>> {
    let a = agent(c, agent_key)?;
    Ok(if a.open {
        Some(a.open_index)
    } else if a.next_decision > 0 {
        Some(a.next_decision - 1)
    } else {
        None
    })
}

pub fn agent(c: &dyn Chain, k: &Pubkey) -> Result<agent_vault::Agent> {
    anchor(c, k)
}
pub fn decision(c: &dyn Chain, k: &Pubkey) -> Result<agent_vault::Decision> {
    anchor(c, k)
}
pub fn agent_config(c: &dyn Chain) -> Result<agent_vault::AgentConfig> {
    anchor(c, &agent_config_pda())
}
pub fn agent_config_pda() -> Pubkey {
    pda(&[b"agent_config"], &AGT)
}
pub fn decision_pda(agent: &Pubkey, index: u64) -> Pubkey {
    pda(&[b"decision", agent.as_ref(), &index.to_le_bytes()], &AGT)
}

pub fn pda(seeds: &[&[u8]], program: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(seeds, program).0
}
pub fn config_pda() -> Pubkey {
    pda(&[b"config"], &REG)
}
pub fn prover_pda(authority: &Pubkey) -> Pubkey {
    pda(&[b"prover", authority.as_ref()], &REG)
}
pub fn job_pda(requester: &Pubkey, index: u64) -> Pubkey {
    pda(&[b"job", requester.as_ref(), &index.to_le_bytes()], &REG)
}
pub fn challenge_pda(job: &Pubkey) -> Pubkey {
    pda(&[b"challenge", job.as_ref()], &REG)
}

/// Pyth's sponsored push-feed account for a feed id (shard 0).
pub const PYTH_PUSH_ORACLE: Pubkey = solana_sdk::pubkey!("pythWSnswVUd12oZpeFP8e9CVaEqJg25g1Vtc2biRsT");
pub fn pyth_feed_account(feed_id: &[u8; 32]) -> Pubkey {
    pda(&[&0u16.to_le_bytes(), feed_id], &PYTH_PUSH_ORACLE)
}

fn anchor<T: AccountDeserialize>(c: &dyn Chain, k: &Pubkey) -> Result<T> {
    let a = c.account(k).ok_or_else(|| format!("account {k} not found"))?;
    T::try_deserialize(&mut &a.data[..]).map_err(|e| format!("decode {k}: {e}"))
}

pub fn model(c: &dyn Chain, k: &Pubkey) -> Result<Model> {
    anchor(c, k)
}
pub fn prover(c: &dyn Chain, k: &Pubkey) -> Result<Prover> {
    anchor(c, k)
}
pub fn challenge(c: &dyn Chain, k: &Pubkey) -> Result<proof_registry::Challenge> {
    anchor(c, k)
}
pub fn registry_config(c: &dyn Chain) -> Result<proof_registry::Config> {
    anchor(c, &config_pda())
}

/// Jobs are zero-copy: skip the 8-byte discriminator and read the struct as-is.
pub fn job(c: &dyn Chain, k: &Pubkey) -> Result<Job> {
    let a = c.account(k).ok_or_else(|| format!("job {k} not found"))?;
    let n = std::mem::size_of::<Job>();
    if a.data.len() < 8 + n {
        return Err(format!("job {k}: short data"));
    }
    Ok(bytemuck::pod_read_unaligned::<Job>(&a.data[8..8 + n]))
}

/// The request-file bytes a job's proof must verify against, and their sha256.
pub fn job_request(job: &Job, end_tokens: &[u32]) -> Result<(Vec<u8>, [u8; 32])> {
    let bytes = fp_core::request_bytes(&job.prompt[..job.prompt_len as usize], job.reply(), end_tokens)
        .map_err(|e| format!("request bytes: {e:?}"))?;
    Ok((bytes.clone(), crate::proof::sha256(&bytes)))
}
