use solana_sdk::{account::Account, instruction::Instruction, pubkey::Pubkey, signature::Keypair};

/// The little the agent needs from a chain. Implemented over RPC (binary) and LiteSVM (tests).
pub trait Chain {
    fn account(&self, key: &Pubkey) -> Option<Account>;
    /// Unix time of the chain's clock.
    fn now(&self) -> i64;
    /// Send one transaction; `signers[0]` pays. Returns a description of the error on failure.
    fn send(&mut self, ixs: Vec<Instruction>, signers: &[&Keypair]) -> crate::Result<()>;
}

#[cfg(feature = "rpc")]
pub mod rpc {
    use super::*;
    use solana_client::rpc_client::RpcClient;
    use solana_sdk::{
        commitment_config::CommitmentConfig, compute_budget::ComputeBudgetInstruction, signer::Signer, sysvar,
        transaction::Transaction,
    };

    pub struct RpcChain {
        pub client: RpcClient,
    }

    impl RpcChain {
        pub fn new(url: &str) -> Self {
            Self { client: RpcClient::new_with_commitment(url.to_string(), CommitmentConfig::confirmed()) }
        }
    }

    impl Chain for RpcChain {
        fn account(&self, key: &Pubkey) -> Option<Account> {
            self.client.get_account_with_commitment(key, CommitmentConfig::confirmed()).ok()?.value
        }
        fn now(&self) -> i64 {
            let a = self.account(&sysvar::clock::ID).expect("clock sysvar");
            let c: solana_sdk::clock::Clock = bincode_clock(&a.data);
            c.unix_timestamp
        }
        fn send(&mut self, ixs: Vec<Instruction>, signers: &[&Keypair]) -> crate::Result<()> {
            let mut all = vec![ComputeBudgetInstruction::set_compute_unit_limit(400_000)];
            all.extend(ixs);
            let bh = self.client.get_latest_blockhash().map_err(|e| e.to_string())?;
            let tx = Transaction::new_signed_with_payer(&all, Some(&signers[0].pubkey()), signers, bh);
            self.client.send_and_confirm_transaction(&tx).map(|_| ()).map_err(|e| e.to_string())
        }
    }

    /// Clock sysvar layout: slot u64, epoch_start_timestamp i64, epoch u64, leader_schedule_epoch u64, unix_timestamp i64.
    fn bincode_clock(d: &[u8]) -> solana_sdk::clock::Clock {
        let r = |i: usize| <[u8; 8]>::try_from(&d[i * 8..i * 8 + 8]).unwrap();
        solana_sdk::clock::Clock {
            slot: u64::from_le_bytes(r(0)),
            epoch_start_timestamp: i64::from_le_bytes(r(1)),
            epoch: u64::from_le_bytes(r(2)),
            leader_schedule_epoch: u64::from_le_bytes(r(3)),
            unix_timestamp: i64::from_le_bytes(r(4)),
        }
    }
}
