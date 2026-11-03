//! Reading program accounts and deriving PDAs.

use anchor_lang::AccountDeserialize;
use solana_sdk::pubkey::Pubkey;

use crate::{Chain, Result};
use proof_registry::{Job, Model, Prover};
use proven_vault::state::{Epoch, Vault};

pub const REG: Pubkey = proof_registry::ID;
pub const VLT: Pubkey = proven_vault::ID;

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
pub fn epoch_pda(vault: &Pubkey, index: u64) -> Pubkey {
    pda(&[b"epoch", vault.as_ref(), &index.to_le_bytes()], &VLT)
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
