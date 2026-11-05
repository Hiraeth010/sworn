//! Verifier role: re-check attestations, challenge bad ones, vote on challenges, void stuck ones.

use solana_sdk::{pubkey::Pubkey, signature::Keypair, signer::Signer};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::{ix, proof::{self, ProofStore}, state, Action, Chain, Result};
use proof_registry::{status, Job, Model};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Valid,
    Invalid,
    /// Couldn't decide (tool missing, timeout, out of memory). Never challenge or vote on this.
    Unknown,
}

pub trait Verifier {
    /// `request`: the 4,104-byte request file. `r`, `e`: its checked range.
    fn verify(&mut self, request: &[u8], proof: &[u8], model: &Model, r: u32, e: u32) -> Verdict;
}

/// Accepts exactly `proof::mock_proof(request)`.
pub struct MockVerifier;

impl Verifier for MockVerifier {
    fn verify(&mut self, request: &[u8], proof: &[u8], _: &Model, _: u32, _: u32) -> Verdict {
        if proof == proof::mock_proof(request).as_slice() { Verdict::Valid } else { Verdict::Invalid }
    }
}

/// Runs FlashProve's `cp_verify` and applies its "when to accept" rule (guide/verify-a-proof.md).
/// The commitment ID comes from the on-chain registry, never from files sent with the proof.
pub struct CpVerify {
    pub bin: PathBuf,
    /// Holds policy.txt, KL.bin, layout.txt. Checked against `Model.config_hash`.
    pub config_dir: PathBuf,
    /// Holds key.bin and leaf/<k>.bin. key.bin is checked against `Model.ivk_key_hash`.
    pub ivk_dir: PathBuf,
    pub work_dir: PathBuf,
    pub timeout: Duration,
    /// Run `bin` inside this WSL distribution (Windows PCs), through devnet/cp_verify_wsl.sh,
    /// which copies the inputs to the Linux disk first. `bin` is then a Linux path.
    pub wsl: Option<String>,
}

/// D:\a\b -> /mnt/d/a/b
fn wsl_path(p: &std::path::Path) -> String {
    let full = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = full.to_string_lossy().replace('\\', "/");
    let s = s.trim_start_matches("//?/");
    match s.split_once(":/") {
        Some((drive, rest)) if drive.len() == 1 => format!("/mnt/{}/{}", drive.to_lowercase(), rest),
        _ => s.to_string(),
    }
}

impl CpVerify {
    fn pinned_files_match(&self, m: &Model) -> bool {
        let read = |p: PathBuf| std::fs::read(p).ok();
        let (Some(a), Some(b), Some(c), Some(k)) = (
            read(self.config_dir.join("policy.txt")),
            read(self.config_dir.join("KL.bin")),
            read(self.config_dir.join("layout.txt")),
            read(self.ivk_dir.join("key.bin")),
        ) else {
            return false;
        };
        let cfg = proof::sha256(&[a, b, c].concat());
        cfg == m.config_hash && proof::sha256(&k) == m.ivk_key_hash
    }
}

/// Check `cp_verify`'s output against the acceptance rule. Exposed for tests.
pub fn accept_output(exit_ok: bool, stdout: &str, r: u32, e: u32) -> bool {
    let lines: Vec<&str> = stdout.lines().map(str::trim_end).filter(|l| !l.is_empty()).collect();
    if !exit_ok || lines.last() != Some(&"YES") {
        return false;
    }
    let Some(cov) = lines.iter().find(|l| l.starts_with("covered: ")) else { return false };
    let f: Vec<&str> = cov.split_whitespace().collect();
    let has = |kv: &str| f.contains(&kv);
    let pow = lines.iter().any(|l| l.starts_with("proof of work: up to 32 bits"));
    let commitment = lines.iter().any(|l| l.starts_with("commitment:") && l.contains("; the table has a record:"));
    has(&format!("r={r}")) && has(&format!("e={e}")) && has("T=1024") && has("sh=8") && has("policy=exact-match") && pow && commitment
}

impl Verifier for CpVerify {
    fn verify(&mut self, request: &[u8], proof_bytes: &[u8], m: &Model, r: u32, e: u32) -> Verdict {
        if !self.pinned_files_match(m) {
            return Verdict::Unknown; // our copy of the public files isn't the registered one
        }
        let dir = self.work_dir.join(proof::hex(&proof::sha256(request))[..16].to_string());
        if std::fs::create_dir_all(&dir).is_err() {
            return Verdict::Unknown;
        }
        let (rq, y, pf) = (dir.join("req"), dir.join("y"), dir.join("proof"));
        if std::fs::write(&rq, request).is_err() || std::fs::write(&y, [0u8; 4]).is_err() || std::fs::write(&pf, proof_bytes).is_err() {
            return Verdict::Unknown;
        }
        let mut cmd = match &self.wsl {
            None => {
                let mut c = Command::new(&self.bin);
                c.arg(&self.config_dir).arg(&self.ivk_dir).arg(&rq).arg(&y).arg(&pf);
                c
            }
            Some(distro) => {
                let wrapper = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../devnet/cp_verify_wsl.sh");
                let mut c = Command::new("wsl");
                c.args(["-d", distro.as_str(), "--", "bash"]).arg(wsl_path(&wrapper)).arg(self.bin.to_string_lossy().to_string());
                for p in [&self.config_dir, &self.ivk_dir, &rq, &y, &pf] {
                    c.arg(wsl_path(p));
                }
                c
            }
        };
        let Ok(mut child) = cmd
            .arg("-id")
            .arg(proof::hex(&m.commitment_id))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            return Verdict::Unknown;
        };
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if start.elapsed() > self.timeout => {
                    let _ = child.kill();
                    return Verdict::Unknown; // a hang counts as "not accepted", but don't accuse on it
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(250)),
                Err(_) => return Verdict::Unknown,
            }
        };
        let mut out = String::new();
        if let Some(mut s) = child.stdout.take() {
            let _ = s.read_to_string(&mut out);
        }
        match status.code() {
            Some(0) if accept_output(true, &out, r, e) => Verdict::Valid,
            Some(1) => Verdict::Invalid, // "NO: <name>": rejected
            _ => Verdict::Unknown,       // 5 = not checked, 14 = bad call, 2-4/15 = no verdict
        }
    }
}

pub struct VerifierAgent {
    pub key: Keypair,
    /// The requester whose jobs this agent checks (a vault or an agent account).
    pub vault: Pubkey,
    pub kind: state::Requester,
    pub verifier: Box<dyn Verifier>,
    pub store: Box<dyn ProofStore>,
    /// Open challenges against invalid attestations (costs the challenge bond).
    pub challenge: bool,
    verdicts: HashMap<[u8; 32], Verdict>,
    /// Disputes we voted on or opened, by job index, until our part is settled and closed.
    pending: Vec<(u64, Pubkey)>,
}

impl VerifierAgent {
    pub fn new(key: Keypair, vault: Pubkey, verifier: Box<dyn Verifier>, store: Box<dyn ProofStore>, challenge: bool) -> Self {
        Self { key, vault, kind: state::Requester::Vault, verifier, store, challenge, verdicts: HashMap::new(), pending: Vec::new() }
    }

    /// Verdict on a job's attestation: request hash, proof availability, proof hash, then the proof itself.
    pub fn check(&mut self, job: &Job, model: &Model) -> Verdict {
        if let Some(v) = self.verdicts.get(&job.request_hash) {
            return *v;
        }
        let v = (|| {
            let Ok((request, hash)) = state::job_request(job, &model.end_tokens) else { return Verdict::Invalid };
            if hash != job.request_hash {
                return Verdict::Invalid;
            }
            // A proof nobody can fetch is a failed attestation.
            let Ok(p) = self.store.get(&job.proof_uri, &job.proof_sha256) else { return Verdict::Invalid };
            if proof::sha256(&p) != job.proof_sha256 {
                return Verdict::Invalid;
            }
            let (r, e) = fp_core::request::whole_reply_range(job.prompt_len as usize, job.reply_len as usize);
            self.verifier.verify(&request, &p, model, r, e)
        })();
        if v != Verdict::Unknown {
            self.verdicts.insert(job.request_hash, v);
        }
        v
    }

    /// Settle our votes on finished disputes, and close finished challenges we opened.
    fn settle(&mut self, c: &mut dyn Chain) -> Result<Option<Action>> {
        let me = self.key.pubkey();
        while let Some(&(idx, chk)) = self.pending.first() {
            let Ok(ch) = state::challenge(c, &chk) else {
                self.pending.remove(0);
                continue;
            };
            if ch.outcome == proof_registry::outcome::OPEN {
                return Ok(None);
            }
            if c.account(&state::vote_pda(&chk, &me)).is_some() {
                c.send(vec![ix::settle_vote(&chk, &me)], &[&self.key])?;
                return Ok(Some(Action::SettleVote(idx)));
            }
            if ch.challenger == me && ch.settled == ch.records {
                self.pending.remove(0);
                c.send(vec![ix::close_challenge(&chk, &me)], &[&self.key])?;
                return Ok(Some(Action::CloseChallenge(idx)));
            }
            if ch.challenger == me {
                return Ok(None); // other voters still to settle; anyone may settle them
            }
            self.pending.remove(0);
        }
        Ok(None)
    }

    fn track(&mut self, idx: u64, chk: Pubkey) {
        if !self.pending.iter().any(|(_, k)| *k == chk) {
            self.pending.push((idx, chk));
        }
    }

    pub fn tick(&mut self, c: &mut dyn Chain) -> Result<Option<Action>> {
        if let Some(a) = self.settle(c)? {
            return Ok(Some(a));
        }
        let Some(idx) = state::current_job(c, &self.vault, self.kind)? else { return Ok(None) };
        let job_key = state::job_pda(&self.vault, idx);
        let Ok(job) = state::job(c, &job_key) else { return Ok(None) };
        let now = c.now();
        let me = self.key.pubkey();
        match job.status {
            status::ATTESTED if now < job.challenge_end && self.challenge => {
                let model = state::model(c, &job.model)?;
                if self.check(&job, &model) == Verdict::Invalid {
                    c.send(vec![ix::challenge(&me, &job_key)], &[&self.key])?;
                    self.track(idx, state::challenge_pda(&job_key));
                    return Ok(Some(Action::Challenge(idx)));
                }
            }
            status::CHALLENGED => {
                let cfg = state::registry_config(c)?;
                let chk = state::challenge_pda(&job_key);
                let ch = state::challenge(c, &chk)?;
                if now >= ch.opened_ts + cfg.dispute_secs as i64 {
                    c.send(vec![ix::timeout_challenge(&job_key, &job.prover, &ch.challenger, &job.fee_payer)], &[&self.key])?;
                    self.track(idx, chk);
                    return Ok(Some(Action::TimeoutChallenge(idx)));
                }
                // Vote once, if we are an active verifier whose stake predates the challenge.
                let Ok(v) = state::verifier(c, &me) else { return Ok(None) };
                if v.unbond_at != 0 || v.stake == 0 || v.since >= ch.opened_ts || c.account(&state::vote_pda(&chk, &me)).is_some() {
                    return Ok(None);
                }
                let model = state::model(c, &job.model)?;
                let valid = match self.check(&job, &model) {
                    Verdict::Valid => true,
                    Verdict::Invalid => false,
                    Verdict::Unknown => return Ok(None),
                };
                c.send(vec![ix::vote(&me, &job_key, &job.prover, &ch.challenger, &job.fee_payer, valid)], &[&self.key])?;
                self.track(idx, chk);
                return Ok(Some(Action::Vote(idx, valid)));
            }
            _ => {}
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::accept_output;

    const OK: &str = "commitment: c798…; the table has a record: …\n\
covered: r=960 e=962 T=1024 C=256 theta=256 cap=0 s=16 sh=8 positions=960..961 tokens=961..962 y=yes next-token=no policy=exact-match above-clip=0 (...)\n\
proof of work: up to 32 bits counted in 3 rounds; with it the least round has 101 bits, without it 90 bits\n\
YES\n";

    #[test]
    fn accepts_only_the_rule() {
        assert!(accept_output(true, OK, 960, 962));
        assert!(!accept_output(false, OK, 960, 962), "exit code must be 0");
        assert!(!accept_output(true, OK, 959, 962), "range must be ours");
        assert!(!accept_output(true, &OK.replace("YES", "NO: x"), 960, 962));
        assert!(!accept_output(true, &OK.replace("policy=exact-match", "policy=clipped-gap"), 960, 962));
        assert!(!accept_output(true, &OK.replace("sh=8", "sh=7"), 960, 962));
        assert!(!accept_output(true, &OK.replace("up to 32 bits", "up to 40 bits"), 960, 962));
        assert!(!accept_output(true, &OK.replace("YES\n", "YES\nextra\n"), 960, 962), "YES must be the last line");
    }
}
