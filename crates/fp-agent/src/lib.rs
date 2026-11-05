//! Off-chain agent for the verifiable AI agent network.
//!
//! Three roles, each a `tick` that looks at chain state and sends whatever transaction is due:
//! - [`keeper`]: snapshot each epoch, finalize/expire jobs, settle, void stale epochs, close
//!   finished jobs to get their rent back.
//! - [`prover`]: for a job assigned to us, run the model + FlashProve, store the proof, attest.
//! - [`verifier`]: re-check every attestation; challenge bad ones; vote on challenges with its stake; settle its votes.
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
    Snapshot(u64),
    Finalize(u64),
    Expire(u64),
    Settle(u64),
    Execute(u64),
    VoidStale(u64),
    /// Closed a finished epoch's job, returning its rent.
    CloseJob(u64),
    Attest(u64),
    Challenge(u64),
    Vote(u64, bool),
    TimeoutChallenge(u64),
    /// Settled our vote on a finished dispute (reward paid or stake slashed).
    SettleVote(u64),
    /// Closed a finished challenge we opened, returning its rent.
    CloseChallenge(u64),
}

pub type Result<T> = std::result::Result<T, String>;
