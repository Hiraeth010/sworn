//! Prover role: answer jobs assigned to us with a reply and a FlashProve proof.

use solana_sdk::{pubkey::Pubkey, signature::Keypair, signer::Signer};
use std::path::PathBuf;
use std::process::Command;

use crate::{ix, proof::{self, ProofStore}, state, Action, Chain, Result};
use proof_registry::status;

/// Produces the model's reply to a prompt plus a proof of it.
pub trait Prover {
    /// `prompt`: token ids; `allowed`: the requesting vault's allowed answers (a real prover
    /// ignores them: the model decides). Returns (reply ending with an end token, proof bytes).
    fn prove(&mut self, prompt: &[u32], end_tokens: &[u32], max_reply: usize, allowed: &[Vec<u32>]) -> Result<(Vec<u32>, Vec<u8>)>;
}

/// No GPU: answers with a mock proof. Either always the same answer, or (`pick`) one of the
/// vault's allowed answers chosen by a hash of the prompt, so devnet vaults with any answer set
/// keep moving. Neither is the model's real answer.
pub struct MockProver {
    pub answer: Option<Vec<u32>>,
}

impl MockProver {
    pub fn fixed(answer: Vec<u32>) -> Self {
        Self { answer: Some(answer) }
    }
    pub fn pick() -> Self {
        Self { answer: None }
    }
}

impl Prover for MockProver {
    fn prove(&mut self, prompt: &[u32], end_tokens: &[u32], max_reply: usize, allowed: &[Vec<u32>]) -> Result<(Vec<u32>, Vec<u8>)> {
        let end = *end_tokens.iter().find(|&&t| t != 0).ok_or("model has no end token")?;
        let mut reply = match &self.answer {
            Some(a) => a.clone(),
            None => {
                if allowed.is_empty() {
                    return Err("vault has no allowed answers".into());
                }
                let h = proof::sha256(bytemuck::cast_slice::<u32, u8>(prompt));
                allowed[h[0] as usize % allowed.len()].clone()
            }
        };
        reply.push(end);
        if reply.len() > max_reply {
            return Err(format!("mock answer is {} tokens, job allows {max_reply}", reply.len()));
        }
        let req = fp_core::request_bytes(prompt, &reply, end_tokens).map_err(|e| format!("{e:?}"))?;
        Ok((reply, proof::mock_proof(&req)))
    }
}

/// The real path: hand the prompt to a script on the GPU box.
///
/// Contract: `program [args..] <prompt.ids> <end_tokens.ids> <max_reply> <out_dir>`, where `.ids`
/// files hold one decimal token id per line. The script must write `out_dir/reply.ids` (the reply,
/// end token included) and `out_dir/proof` (the FlashProve proof of the whole reply, i.e. the
/// output of `cp_prove` for the request `spool.py make-request 1024 prompt reply END`), exit 0.
/// Generation must use the committed integer model with greedy decoding, or exact match fails.
pub struct CommandProver {
    pub program: String,
    pub args: Vec<String>,
    pub work_dir: PathBuf,
}

fn write_ids(p: &PathBuf, ids: &[u32]) -> Result<()> {
    let s: String = ids.iter().map(|t| format!("{t}\n")).collect();
    std::fs::write(p, s).map_err(|e| format!("write {}: {e}", p.display()))
}

fn read_ids(p: &PathBuf) -> Result<Vec<u32>> {
    let s = std::fs::read_to_string(p).map_err(|e| format!("read {}: {e}", p.display()))?;
    s.split_whitespace().map(|x| x.parse::<u32>().map_err(|e| format!("{}: {e}", p.display()))).collect()
}

impl Prover for CommandProver {
    fn prove(&mut self, prompt: &[u32], end_tokens: &[u32], max_reply: usize, _allowed: &[Vec<u32>]) -> Result<(Vec<u32>, Vec<u8>)> {
        let run = self.work_dir.join(format!("job-{}", proof::hex(&proof::sha256(&bytemuck::cast_slice::<u32, u8>(prompt).to_vec()))[..16].to_string()));
        std::fs::create_dir_all(&run).map_err(|e| e.to_string())?;
        let (pf, ef, out) = (run.join("prompt.ids"), run.join("end_tokens.ids"), run.join("out"));
        write_ids(&pf, prompt)?;
        write_ids(&ef, &end_tokens.iter().copied().filter(|&t| t != 0).collect::<Vec<_>>())?;
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let st = Command::new(&self.program)
            .args(&self.args)
            .arg(&pf)
            .arg(&ef)
            .arg(max_reply.to_string())
            .arg(&out)
            .status()
            .map_err(|e| format!("run {}: {e}", self.program))?;
        if !st.success() {
            return Err(format!("prover script exited with {st}"));
        }
        let reply = read_ids(&out.join("reply.ids"))?;
        let proof = std::fs::read(out.join("proof")).map_err(|e| format!("read proof: {e}"))?;
        Ok((reply, proof))
    }
}

pub struct ProverAgent {
    pub authority: Keypair,
    /// The requester whose jobs this agent answers (a vault or an agent account).
    pub vault: Pubkey,
    pub kind: state::Requester,
    pub prover: Box<dyn Prover>,
    pub store: Box<dyn ProofStore>,
}

impl ProverAgent {
    /// If the vault's current job is posted, assigned to us (or open), and not past its deadline: prove and attest.
    pub fn tick(&mut self, c: &mut dyn Chain) -> Result<Option<Action>> {
        let Some(idx) = state::current_job(c, &self.vault, self.kind)? else { return Ok(None) };
        let job_key = state::job_pda(&self.vault, idx);
        let Ok(job) = state::job(c, &job_key) else { return Ok(None) };
        let me = self.authority.pubkey();
        if job.status != status::POSTED || c.now() > job.attest_deadline {
            return Ok(None);
        }
        if job.assigned_prover != Pubkey::default() && job.assigned_prover != me {
            return Ok(None);
        }
        let model = state::model(c, &job.model)?;
        let prompt = &job.prompt[..job.prompt_len as usize];
        let allowed = match self.kind {
            state::Requester::Vault => state::epoch(c, &state::epoch_pda(&self.vault, idx))
                .and_then(|e| state::template(c, &e.template))
                .map(|t| t.answer_specs().iter().map(|a| a.tokens[..a.len as usize].to_vec()).collect::<Vec<_>>())
                .unwrap_or_default(),
            state::Requester::Agent => state::agent(c, &self.vault)
                .map(|a| a.answers[..a.answers_len as usize].iter().map(|x| x.tokens[..x.len as usize].to_vec()).collect())
                .unwrap_or_default(),
        };
        let (reply, proof_bytes) = self.prover.prove(prompt, &model.end_tokens, job.max_reply as usize, &allowed)?;
        let uri = self.store.put(&proof_bytes)?;
        let sha = proof::sha256(&proof_bytes);
        c.send(vec![ix::attest(&me, &job_key, &job.model, reply, sha, uri)], &[&self.authority])?;
        Ok(Some(Action::Attest(idx)))
    }
}

/// The real path in production shape: the Sworn prover service on the GPU box (step0/box/sworn_prover.py),
/// reached over an SSH tunnel. It keeps the integer model loaded and a `cp_prove -spool` service running,
/// so a decision takes seconds to answer and well under the attest window to prove.
#[cfg(feature = "rpc")]
pub struct RemoteProver {
    /// e.g. http://127.0.0.1:8787
    pub url: String,
    /// Give up on a job after this long (the attest window is 10 minutes on devnet).
    pub timeout: std::time::Duration,
}

#[cfg(feature = "rpc")]
impl Prover for RemoteProver {
    fn prove(&mut self, prompt: &[u32], end_tokens: &[u32], max_reply: usize, _allowed: &[Vec<u32>]) -> Result<(Vec<u32>, Vec<u8>)> {
        use std::io::Read;
        let ends: Vec<u32> = end_tokens.iter().copied().filter(|&t| t != 0).collect();
        let body = serde_json::json!({ "prompt_ids": prompt, "end_tokens": ends, "max_reply": max_reply });
        let job: serde_json::Value = ureq::post(&format!("{}/job", self.url))
            .timeout(std::time::Duration::from_secs(120))
            .send_json(body)
            .map_err(|e| format!("prover service: {e}"))?
            .into_json()
            .map_err(|e| format!("prover service reply: {e}"))?;
        let id = job["id"].as_str().ok_or("prover service: no job id")?.to_string();
        let reply: Vec<u32> = serde_json::from_value(job["reply"].clone()).map_err(|e| format!("reply: {e}"))?;
        let start = std::time::Instant::now();
        loop {
            let st: serde_json::Value = ureq::get(&format!("{}/job/{id}", self.url))
                .timeout(std::time::Duration::from_secs(30))
                .call()
                .map_err(|e| format!("prover service: {e}"))?
                .into_json()
                .map_err(|e| format!("prover service reply: {e}"))?;
            match st["state"].as_str() {
                Some("done") => break,
                Some("failed") => return Err(format!("cp_prove made no proof for job {id}")),
                _ if start.elapsed() > self.timeout => return Err(format!("job {id}: no proof after {:?}", self.timeout)),
                _ => std::thread::sleep(std::time::Duration::from_secs(5)),
            }
        }
        let mut proof = vec![];
        ureq::get(&format!("{}/job/{id}/proof", self.url))
            .timeout(std::time::Duration::from_secs(300))
            .call()
            .map_err(|e| format!("fetch proof: {e}"))?
            .into_reader()
            .take(64 << 20)
            .read_to_end(&mut proof)
            .map_err(|e| format!("fetch proof: {e}"))?;
        Ok((reply, proof))
    }
}
