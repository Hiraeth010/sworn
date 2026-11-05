//! Instruction builders for both programs.

use anchor_lang::{InstructionData, ToAccountMetas};
use solana_sdk::{
    instruction::{AccountMeta, Instruction},
    pubkey::Pubkey,
    system_program,
};

use crate::state::*;
use proven_vault::state::Vault;

pub fn snapshot(payer: &Pubkey, vault_key: &Pubkey, v: &Vault, price: &Pubkey, index: u64) -> Instruction {
    Instruction {
        program_id: VLT,
        accounts: proven_vault::accounts::Snapshot {
            payer: *payer,
            protocol: protocol_pda(),
            vault: *vault_key,
            template: v.template,
            digits: v.digits,
            model: v.model,
            price_update: *price,
            usdc_vault: v.usdc_vault,
            base_vault: v.base_vault,
            share_mint: v.share_mint,
            mint_auth: mint_auth_pda(vault_key),
            creator_fees: v.creator_fees,
            protocol_fees: v.protocol_fees,
            epoch: epoch_pda(vault_key, index),
            job: job_pda(vault_key, index),
            registry_program: REG,
            token_program: spl_token::ID,
            system_program: system_program::ID,
        }
        .to_account_metas(None),
        data: proven_vault::instruction::Snapshot { index }.data(),
    }
}

/// `template`: the one the epoch was rendered from (`Epoch::template`).
pub fn settle(vault_key: &Pubkey, v: &Vault, index: u64, template: &Pubkey) -> Instruction {
    Instruction {
        program_id: VLT,
        accounts: proven_vault::accounts::Settle {
            vault: *vault_key,
            epoch: epoch_pda(vault_key, index),
            job: job_pda(vault_key, index),
            template: *template,
            model: v.model,
        }
        .to_account_metas(None),
        data: proven_vault::instruction::Settle {}.data(),
    }
}

/// Close a finished epoch's job; the rent goes to the job's fee payer.
pub fn close_job(vault_key: &Pubkey, index: u64, rent_to: &Pubkey) -> Instruction {
    let job = job_pda(vault_key, index);
    Instruction {
        program_id: VLT,
        accounts: proven_vault::accounts::CloseEpochJob {
            vault: *vault_key,
            epoch: epoch_pda(vault_key, index),
            job,
            rent_to: *rent_to,
            registry_program: REG,
        }
        .to_account_metas(None),
        data: proven_vault::instruction::CloseJob {}.data(),
    }
}

pub fn void_stale(vault_key: &Pubkey, index: u64) -> Instruction {
    Instruction {
        program_id: VLT,
        accounts: proven_vault::accounts::VoidStale { vault: *vault_key, epoch: epoch_pda(vault_key, index) }.to_account_metas(None),
        data: proven_vault::instruction::VoidStale {}.data(),
    }
}

/// `execute` with the swap route's accounts appended as remaining accounts.
/// `swap_program` is the program the vault build calls: Jupiter, or devnet-swap for a devnet build.
pub fn execute(keeper: &Pubkey, vault_key: &Pubkey, v: &Vault, index: u64, price: &Pubkey, swap_program: &Pubkey, route: Vec<AccountMeta>, route_data: Vec<u8>) -> Instruction {
    let mut accounts = proven_vault::accounts::Execute {
        keeper: *keeper,
        vault: *vault_key,
        epoch: epoch_pda(vault_key, index),
        price_update: *price,
        usdc_vault: v.usdc_vault,
        base_vault: v.base_vault,
        share_mint: v.share_mint,
        jupiter_program: *swap_program,
        token_program: spl_token::ID,
    }
    .to_account_metas(None);
    accounts.extend(route);
    Instruction { program_id: VLT, accounts, data: proven_vault::instruction::Execute { route_data }.data() }
}

pub fn attest(authority: &Pubkey, job: &Pubkey, model: &Pubkey, reply: Vec<u32>, proof_sha256: [u8; 32], proof_uri: [u8; 64]) -> Instruction {
    Instruction {
        program_id: REG,
        accounts: proof_registry::accounts::Attest {
            authority: *authority,
            config: config_pda(),
            prover: prover_pda(authority),
            model: *model,
            job: *job,
        }
        .to_account_metas(None),
        data: proof_registry::instruction::Attest { reply, proof_sha256, proof_uri }.data(),
    }
}

pub fn finalize(job: &Pubkey, prover_authority: &Pubkey) -> Instruction {
    Instruction {
        program_id: REG,
        accounts: proof_registry::accounts::Finalize { job: *job, prover: prover_pda(prover_authority), prover_authority: *prover_authority }
            .to_account_metas(None),
        data: proof_registry::instruction::Finalize {}.data(),
    }
}

pub fn expire(job: &Pubkey, fee_payer: &Pubkey) -> Instruction {
    Instruction {
        program_id: REG,
        accounts: proof_registry::accounts::Expire { job: *job, fee_payer: *fee_payer }.to_account_metas(None),
        data: proof_registry::instruction::Expire {}.data(),
    }
}

pub fn challenge(challenger: &Pubkey, job: &Pubkey) -> Instruction {
    Instruction {
        program_id: REG,
        accounts: proof_registry::accounts::OpenChallenge {
            challenger: *challenger,
            config: config_pda(),
            verifier_set: verifier_set_pda(),
            job: *job,
            challenge: challenge_pda(job),
            system_program: system_program::ID,
        }
        .to_account_metas(None),
        data: proof_registry::instruction::Challenge {}.data(),
    }
}

/// A staked verifier's vote on a challenged job.
pub fn vote(voter: &Pubkey, job: &Pubkey, prover_authority: &Pubkey, challenger: &Pubkey, fee_payer: &Pubkey, valid: bool) -> Instruction {
    let challenge = challenge_pda(job);
    Instruction {
        program_id: REG,
        accounts: proof_registry::accounts::Vote {
            voter: *voter,
            config: config_pda(),
            verifier_set: verifier_set_pda(),
            verifier: verifier_pda(voter),
            vote_record: vote_pda(&challenge, voter),
            system_program: system_program::ID,
            job: *job,
            challenge: challenge_pda(job),
            prover: prover_pda(prover_authority),
            challenger: *challenger,
            prover_authority: *prover_authority,
            fee_payer: *fee_payer,
        }
        .to_account_metas(None),
        data: proof_registry::instruction::Vote { valid }.data(),
    }
}

/// Stake `lamports` and become a verifier.
pub fn register_verifier(authority: &Pubkey, lamports: u64) -> Instruction {
    Instruction {
        program_id: REG,
        accounts: proof_registry::accounts::RegisterVerifier {
            authority: *authority,
            verifier_set: verifier_set_pda(),
            verifier: verifier_pda(authority),
            system_program: system_program::ID,
        }
        .to_account_metas(None),
        data: proof_registry::instruction::RegisterVerifier { stake: lamports }.data(),
    }
}

fn verifier_self(authority: &Pubkey) -> Vec<solana_sdk::instruction::AccountMeta> {
    proof_registry::accounts::VerifierSelf {
        authority: *authority,
        config: config_pda(),
        verifier_set: verifier_set_pda(),
        verifier: verifier_pda(authority),
        system_program: system_program::ID,
    }
    .to_account_metas(None)
}

pub fn add_verifier_stake(authority: &Pubkey, lamports: u64) -> Instruction {
    Instruction { program_id: REG, accounts: verifier_self(authority), data: proof_registry::instruction::AddVerifierStake { amount: lamports }.data() }
}

pub fn unbond_verifier(authority: &Pubkey) -> Instruction {
    Instruction { program_id: REG, accounts: verifier_self(authority), data: proof_registry::instruction::UnbondVerifier {}.data() }
}

pub fn withdraw_verifier(authority: &Pubkey) -> Instruction {
    Instruction {
        program_id: REG,
        accounts: proof_registry::accounts::WithdrawVerifier { authority: *authority, verifier: verifier_pda(authority) }.to_account_metas(None),
        data: proof_registry::instruction::WithdrawVerifier {}.data(),
    }
}

/// Settle `voter`'s vote on a finished dispute (anyone may send it).
pub fn settle_vote(challenge: &Pubkey, voter: &Pubkey) -> Instruction {
    Instruction {
        program_id: REG,
        accounts: proof_registry::accounts::SettleVote {
            verifier_set: verifier_set_pda(),
            challenge: *challenge,
            vote_record: vote_pda(challenge, voter),
            verifier: verifier_pda(voter),
            authority: *voter,
            incinerator: proof_registry::INCINERATOR,
        }
        .to_account_metas(None),
        data: proof_registry::instruction::SettleVote {}.data(),
    }
}

pub fn close_challenge(challenge: &Pubkey, challenger: &Pubkey) -> Instruction {
    Instruction {
        program_id: REG,
        accounts: proof_registry::accounts::CloseChallenge { challenge: *challenge, challenger: *challenger }.to_account_metas(None),
        data: proof_registry::instruction::CloseChallenge {}.data(),
    }
}

pub fn timeout_challenge(job: &Pubkey, prover_authority: &Pubkey, challenger: &Pubkey, fee_payer: &Pubkey) -> Instruction {
    Instruction {
        program_id: REG,
        accounts: proof_registry::accounts::TimeoutChallenge {
            config: config_pda(),
            job: *job,
            challenge: challenge_pda(job),
            prover: prover_pda(prover_authority),
            challenger: *challenger,
            fee_payer: *fee_payer,
        }
        .to_account_metas(None),
        data: proof_registry::instruction::TimeoutChallenge {}.data(),
    }
}

/// Close an agent decision that can't execute (no final proof, or the execute window passed).
pub fn close_decision(agent: &Pubkey, index: u64, model: &Pubkey) -> Instruction {
    Instruction {
        program_id: AGT,
        accounts: agent_vault::accounts::CloseDecision {
            config: pda(&[b"agent_config"], &AGT),
            agent: *agent,
            decision: decision_pda(agent, index),
            job: job_pda(agent, index),
            model: *model,
        }
        .to_account_metas(None),
        data: agent_vault::instruction::CloseDecision {}.data(),
    }
}

/// Return a finished agent decision's job rent to its fee payer.
pub fn close_agent_job(agent: &Pubkey, index: u64, rent_to: &Pubkey) -> Instruction {
    Instruction {
        program_id: AGT,
        accounts: agent_vault::accounts::CloseJob { agent: *agent, decision: decision_pda(agent, index), job: job_pda(agent, index), rent_to: *rent_to, registry_program: REG }
            .to_account_metas(None),
        data: agent_vault::instruction::CloseJob {}.data(),
    }
}
