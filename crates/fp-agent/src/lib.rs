//! Off-chain agent for the verifiable AI agent network.
//!
//! Three roles, each a `tick` that looks at chain state and sends whatever transaction is due:
//! - [`keeper`]: for each agent account, finalize/expire its decision's job, close decisions that
//!   can no longer execute, close finished jobs to get their rent back.
//! - [`prover`]: for an agent's job assigned to us, run the model + FlashProve, store the proof, attest.
//! - [`verifier`]: re-check every attestation; challenge bad ones; vote on challenges if on the committee.
//!
//! Everything talks to the chain through [`Chain`], so the same code runs against an RPC node
//! (binary, feature `rpc`) and against LiteSVM in tests. Proving, storage and verification are
//! traits with a mock implementation (no GPU) and a real one (shell out to the GPU box / `cp_verify`).

pub mod chain;
pub mod ix;
pub mod keeper;
pub mod proof;
pub mod prover;
pub mod state;
pub mod verifier;

pub use chain::Chain;

/// What one tick did, for logs and tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Finalize(u64),
    Expire(u64),
    /// Closed a decision that can no longer execute.
    CloseDecision(u64),
    /// Closed a finished decision's job, returning its rent.
    CloseJob(u64),
    Attest(u64),
    Challenge(u64),
    Vote(u64, bool),
    TimeoutChallenge(u64),
}

pub type Result<T> = std::result::Result<T, String>;
