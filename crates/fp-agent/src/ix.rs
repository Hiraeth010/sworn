//! Instruction builders for proof-registry and agent-vault.

use anchor_lang::{InstructionData, ToAccountMetas};
use solana_sdk::{instruction::Instruction, pubkey::Pubkey, system_program};

use crate::state::*;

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
            job: *job,
            challenge: challenge_pda(job),
            system_program: system_program::ID,
        }
        .to_account_metas(None),
        data: proof_registry::instruction::Challenge {}.data(),
    }
}

pub fn vote(member: &Pubkey, job: &Pubkey, prover_authority: &Pubkey, challenger: &Pubkey, fee_payer: &Pubkey, valid: bool) -> Instruction {
    Instruction {
        program_id: REG,
        accounts: proof_registry::accounts::Vote {
            member: *member,
            config: config_pda(),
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
            config: agent_config_pda(),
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
