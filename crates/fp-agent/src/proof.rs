//! Proof storage and hashing.

use sha2::{Digest, Sha256};
use std::path::PathBuf;

use crate::Result;

pub fn sha256(b: &[u8]) -> [u8; 32] {
    Sha256::digest(b).into()
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Where full proofs (~19 MB each) live. The chain only stores a 64-byte URI and the sha256.
pub trait ProofStore {
    fn put(&mut self, proof: &[u8]) -> Result<[u8; 64]>;
    /// Fetch by URI; the caller checks the sha256 against the attestation.
    fn get(&self, uri: &[u8; 64], sha: &[u8; 32]) -> Result<Vec<u8>>;
}

/// A directory addressed by sha256 (URI `local:<hex prefix>`). Stand-in for Arweave / Shadow Drive;
/// a verifier sharing the directory (or a synced copy) can fetch what a prover stored.
pub struct LocalStore {
    pub dir: PathBuf,
}

impl LocalStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        std::fs::create_dir_all(&dir).ok();
        Self { dir }
    }
    fn path(&self, sha: &[u8; 32]) -> PathBuf {
        self.dir.join(format!("{}.proof", hex(sha)))
    }
}

impl ProofStore for LocalStore {
    fn put(&mut self, proof: &[u8]) -> Result<[u8; 64]> {
        let sha = sha256(proof);
        std::fs::write(self.path(&sha), proof).map_err(|e| format!("store proof: {e}"))?;
        let mut uri = [0u8; 64];
        let s = format!("local:{}", &hex(&sha)[..58]);
        uri.copy_from_slice(s.as_bytes());
        Ok(uri)
    }
    fn get(&self, _uri: &[u8; 64], sha: &[u8; 32]) -> Result<Vec<u8>> {
        std::fs::read(self.path(sha)).map_err(|e| format!("fetch proof: {e}"))
    }
}

/// The mock proof for a request: a tag and the request's sha256. `MockVerifier` accepts exactly this.
pub fn mock_proof(request: &[u8]) -> Vec<u8> {
    let mut p = b"FP-MOCK-PROOF-v1".to_vec();
    p.extend(sha256(request));
    p
}
