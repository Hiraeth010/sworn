//! Reading program accounts and deriving PDAs.

use anchor_lang::AccountDeserialize;
use solana_sdk::pubkey::Pubkey;

use crate::{Chain, Result};
use proof_registry::{Job, Model, Prover};
use proven_vault::state::{Epoch, Protocol, Template, Vault};

pub const REG: Pubkey = proof_registry::ID;
pub const VLT: Pubkey = proven_vault::ID;
pub const AGT: Pubkey = agent_vault::ID;

/// Who posts the jobs an agent role works on: a Sworn vault (one job per epoch) or an agent
/// account (one job per decision). Both use the registry's ["job", requester, index] seeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requester {
    Vault,
    Agent,
}

/// The index of the job the requester is working on now, if any.
pub fn current_job(c: &dyn Chain, requester: &Pubkey, kind: Requester) -> Result<Option<u64>> {
    Ok(match kind {
        Requester::Vault => latest_epoch_index(&vault(c, requester)?),
        Requester::Agent => {
            let a = agent(c, requester)?;
            if a.open {
                Some(a.open_index)
            } else if a.next_decision > 0 {
                Some(a.next_decision - 1)
            } else {
                None
            }
        }
    })
}

pub fn agent(c: &dyn Chain, k: &Pubkey) -> Result<agent_vault::Agent> {
    anchor(c, k)
}
pub fn decision(c: &dyn Chain, k: &Pubkey) -> Result<agent_vault::Decision> {
    anchor(c, k)
}
pub fn agent_config(c: &dyn Chain) -> Result<agent_vault::AgentConfig> {
    anchor(c, &pda(&[b"agent_config"], &AGT))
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
pub fn job_pda(vault: &Pubkey, index: u64) -> Pubkey {
    pda(&[b"job", vault.as_ref(), &index.to_le_bytes()], &REG)
}
pub fn challenge_pda(job: &Pubkey) -> Pubkey {
    pda(&[b"challenge", job.as_ref()], &REG)
}
pub fn verifier_set_pda() -> Pubkey {
    pda(&[b"verifiers"], &REG)
}
pub fn verifier_pda(authority: &Pubkey) -> Pubkey {
    pda(&[b"verifier", authority.as_ref()], &REG)
}
pub fn vote_pda(challenge: &Pubkey, voter: &Pubkey) -> Pubkey {
    pda(&[b"vote", challenge.as_ref(), voter.as_ref()], &REG)
}
pub fn epoch_pda(vault: &Pubkey, index: u64) -> Pubkey {
    pda(&[b"epoch", vault.as_ref(), &index.to_le_bytes()], &VLT)
}
pub fn protocol_pda() -> Pubkey {
    pda(&[b"protocol"], &VLT)
}
pub fn digits_pda(model: &Pubkey) -> Pubkey {
    pda(&[b"digits", model.as_ref()], &VLT)
}
pub fn mint_auth_pda(vault: &Pubkey) -> Pubkey {
    pda(&[b"mint_auth", vault.as_ref()], &VLT)
}
pub fn template_pda(vault: &Pubkey, version: u16) -> Pubkey {
    pda(&[b"template", vault.as_ref(), &version.to_le_bytes()], &VLT)
}

/// Pyth's sponsored push-feed account for a feed id (shard 0), where `snapshot` reads prices.
pub const PYTH_PUSH_ORACLE: Pubkey = solana_sdk::pubkey!("pythWSnswVUd12oZpeFP8e9CVaEqJg25g1Vtc2biRsT");
pub fn pyth_feed_account(feed_id: &[u8; 32]) -> Pubkey {
    pda(&[&0u16.to_le_bytes(), feed_id], &PYTH_PUSH_ORACLE)
}

fn anchor<T: AccountDeserialize>(c: &dyn Chain, k: &Pubkey) -> Result<T> {
    let a = c.account(k).ok_or_else(|| format!("account {k} not found"))?;
    T::try_deserialize(&mut &a.data[..]).map_err(|e| format!("decode {k}: {e}"))
}

pub fn vault(c: &dyn Chain, k: &Pubkey) -> Result<Vault> {
    anchor(c, k)
}
pub fn epoch(c: &dyn Chain, k: &Pubkey) -> Result<Epoch> {
    anchor(c, k)
}
pub fn protocol(c: &dyn Chain) -> Result<Protocol> {
    anchor(c, &protocol_pda())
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
pub fn verifier_set(c: &dyn Chain) -> Result<proof_registry::VerifierSet> {
    anchor(c, &verifier_set_pda())
}
pub fn verifier(c: &dyn Chain, authority: &Pubkey) -> Result<proof_registry::Verifier> {
    anchor(c, &verifier_pda(authority))
}

/// Zero-copy accounts: skip the 8-byte discriminator and read the struct as-is.
fn pod<T: bytemuck::Pod>(c: &dyn Chain, k: &Pubkey) -> Result<T> {
    let a = c.account(k).ok_or_else(|| format!("account {k} not found"))?;
    let n = std::mem::size_of::<T>();
    if a.data.len() < 8 + n {
        return Err(format!("{k}: short data"));
    }
    Ok(bytemuck::pod_read_unaligned::<T>(&a.data[8..8 + n]))
}
pub fn template(c: &dyn Chain, k: &Pubkey) -> Result<Template> {
    pod(c, k)
}

pub fn job(c: &dyn Chain, k: &Pubkey) -> Result<Job> {
    let a = c.account(k).ok_or_else(|| format!("job {k} not found"))?;
    let n = std::mem::size_of::<Job>();
    if a.data.len() < 8 + n {
        return Err(format!("job {k}: short data"));
    }
    Ok(bytemuck::pod_read_unaligned::<Job>(&a.data[8..8 + n]))
}

/// The epoch the vault is working on: the open one, else the last one snapshotted.
pub fn latest_epoch_index(v: &Vault) -> Option<u64> {
    if v.epoch_open {
        Some(v.open_epoch)
    } else if v.next_epoch > 1 {
        Some(v.next_epoch - 1)
    } else {
        None
    }
}

/// The request-file bytes a job's proof must verify against, and their sha256.
pub fn job_request(job: &Job, end_tokens: &[u32]) -> Result<(Vec<u8>, [u8; 32])> {
    let bytes = fp_core::request_bytes(&job.prompt[..job.prompt_len as usize], job.reply(), end_tokens)
        .map_err(|e| format!("request bytes: {e:?}"))?;
    Ok((bytes.clone(), crate::proof::sha256(&bytes)))
}
