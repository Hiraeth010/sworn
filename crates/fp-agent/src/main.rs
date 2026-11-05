//! fp-agent: run one role against an RPC node, for one vault or for every vault.
//!
//!   fp-agent keeper   --rpc URL --keypair FILE (--vault PUBKEY [--price PUBKEY] | --all) [--devnet-swap] [--reclaim-only]
//!   fp-agent prover   --rpc URL --keypair FILE (--vault PUBKEY | --all) --store DIR (--mock-answer 100050 | --mock-pick | --remote URL | --prover-cmd PROG [ARG..] --)
//!   fp-agent verifier --rpc URL --keypair FILE (--vault PUBKEY | --all) --store DIR (--mock | --cp-verify BIN --config DIR --ivk DIR [--wsl DISTRO]) [--challenge]
//!
//! Common: --interval SECS (default 10), --once.
//! --all: every vault of the proven-vault program and every agent account of agent-vault, re-listed each minute.
//! --price: the vault's Pyth account (default: the sponsored feed account for its feed id).
//! --mock-answer takes the answer's token ids, comma-separated (end token is appended).
//! --mock-pick: answer with one of the vault's own allowed answers (devnet, no GPU).
//! --remote: the Sworn prover service on the GPU box (step0/box/serve.sh), e.g. http://127.0.0.1:8787 over `box.sh tunnel`.
//! --uri-scheme local: label proofs as mock on-chain even with --remote (stand-in services).
//! --wsl: run cp_verify (then a Linux path) in that WSL distribution.
//! --devnet-swap: execute trades through devnet-swap's pool for each vault's token (devnet build).
//! --reclaim-only: close every finished epoch's job (rent back to the snapshot payer), then exit.

use std::{
    collections::HashMap,
    path::PathBuf,
    str::FromStr,
    time::{Duration, Instant},
};

use anchor_lang::Discriminator;
use fp_agent::{chain::rpc::RpcChain, keeper::Keeper, proof::LocalStore, prover, state, verifier, Action, Chain};
use solana_sdk::{pubkey::Pubkey, signature::read_keypair_file, signature::Keypair};

fn usage() -> ! {
    eprintln!("{}", include_str!("main.rs").lines().take_while(|l| l.starts_with("//!")).map(|l| l.trim_start_matches("//!")).collect::<Vec<_>>().join("\n"));
    std::process::exit(2)
}

struct Args {
    role: String,
    flags: HashMap<String, String>,
    switches: Vec<String>,
    prover_cmd: Vec<String>,
}

fn parse() -> Args {
    let mut it = std::env::args().skip(1);
    let role = it.next().unwrap_or_else(|| usage());
    let (mut flags, mut switches, mut prover_cmd) = (HashMap::new(), vec![], vec![]);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--once" | "--challenge" | "--mock" | "--reclaim-only" | "--all" | "--devnet-swap" | "--mock-pick" => switches.push(a),
            "--prover-cmd" => {
                for x in it.by_ref() {
                    if x == "--" {
                        break;
                    }
                    prover_cmd.push(x);
                }
            }
            f if f.starts_with("--") => {
                flags.insert(f.to_string(), it.next().unwrap_or_else(|| usage()));
            }
            _ => usage(),
        }
    }
    Args { role, flags, switches, prover_cmd }
}

impl Args {
    fn get(&self, k: &str) -> &str {
        self.flags.get(k).map(String::as_str).unwrap_or_else(|| {
            eprintln!("missing {k}");
            usage()
        })
    }
    fn pubkey(&self, k: &str) -> Pubkey {
        Pubkey::from_str(self.get(k)).unwrap_or_else(|e| panic!("{k}: {e}"))
    }
    fn has(&self, s: &str) -> bool {
        self.switches.iter().any(|x| x == s)
    }
}

type Tick = Box<dyn FnMut(&mut dyn Chain) -> fp_agent::Result<Vec<Action>>>;

/// One role's agent for one vault.
fn make_agent(a: &Args, chain: &RpcChain, key: Keypair, vault: Pubkey, kind: state::Requester) -> fp_agent::Result<Tick> {
    let store = || Box::new(LocalStore::new(PathBuf::from(a.get("--store"))));
    Ok(match a.role.as_str() {
        "keeper" if kind == state::Requester::Agent => {
            let mut k = fp_agent::keeper::AgentKeeper { key, agent: vault, reclaim_from: 0 };
            Box::new(move |c| k.tick(c))
        }
        "keeper" => {
            let price = match a.flags.get("--price") {
                Some(p) => Pubkey::from_str(p).map_err(|e| e.to_string())?,
                None => state::pyth_feed_account(&state::vault(chain, &vault)?.pyth_feed_id),
            };
            let executor: Option<Box<dyn fp_agent::keeper::Executor>> =
                if a.has("--devnet-swap") { Some(Box::new(fp_agent::keeper::DevnetSwap)) } else { None };
            let mut k = Keeper { key, vault, price, executor, reclaim_from: 0 };
            Box::new(move |c| k.tick(c))
        }
        "prover" => {
            let p: Box<dyn prover::Prover> = if let Some(ids) = a.flags.get("--mock-answer") {
                Box::new(prover::MockProver::fixed(ids.split(',').map(|x| x.trim().parse().unwrap()).collect()))
            } else if a.has("--mock-pick") {
                Box::new(prover::MockProver::pick())
            } else if let Some(url) = a.flags.get("--remote") {
                Box::new(prover::RemoteProver { url: url.trim_end_matches('/').to_string(), timeout: Duration::from_secs(540) })
            } else if !a.prover_cmd.is_empty() {
                Box::new(prover::CommandProver { program: a.prover_cmd[0].clone(), args: a.prover_cmd[1..].to_vec(), work_dir: PathBuf::from(a.get("--store")).join("work") })
            } else {
                usage()
            };
            // Real proofs are written on-chain as "sworn:<sha256>", mock ones as "local:<sha256>".
            // --uri-scheme local: keep the mock label (e.g. a stand-in service that makes no real proofs).
            let real = (a.flags.contains_key("--remote") || !a.prover_cmd.is_empty()) && a.flags.get("--uri-scheme").map(String::as_str) != Some("local");
            let scheme = if real { "sworn" } else { "local" };
            let store = Box::new(LocalStore::with_scheme(PathBuf::from(a.get("--store")), scheme));
            let mut p = prover::ProverAgent { authority: key, vault, kind, prover: p, store };
            Box::new(move |c| Ok(p.tick(c)?.into_iter().collect()))
        }
        "verifier" => {
            let v: Box<dyn verifier::Verifier> = if a.has("--mock") {
                Box::new(verifier::MockVerifier)
            } else {
                Box::new(verifier::CpVerify {
                    bin: a.get("--cp-verify").into(),
                    config_dir: a.get("--config").into(),
                    ivk_dir: a.get("--ivk").into(),
                    work_dir: PathBuf::from(a.get("--store")).join("verify"),
                    timeout: Duration::from_secs(600),
                    wsl: a.flags.get("--wsl").cloned(),
                })
            };
            let mut v = verifier::VerifierAgent::new(key, vault, v, store(), a.has("--challenge"));
            v.kind = kind;
            Box::new(move |c| Ok(v.tick(c)?.into_iter().collect()))
        }
        _ => usage(),
    })
}

/// Every (v2-sized) Vault account of the proven-vault program. Sent as plain JSON: the devnet RPC
/// rejects the extra fields solana-client adds to getProgramAccounts.
fn list_accounts(chain: &RpcChain, program: &Pubkey, disc: &[u8], size: usize) -> fp_agent::Result<Vec<Pubkey>> {
    use solana_client::rpc_request::RpcRequest;
    use solana_sdk::bs58;
    let params = serde_json::json!([
        program.to_string(),
        {
            "encoding": "base64",
            "dataSlice": { "offset": 0, "length": 0 },
            "filters": [
                { "dataSize": size },
                { "memcmp": { "offset": 0, "bytes": bs58::encode(disc).into_string() } }
            ]
        }
    ]);
    let res: serde_json::Value = chain.client.send(RpcRequest::GetProgramAccounts, params).map_err(|e| e.to_string())?;
    Ok(res
        .as_array()
        .ok_or("getProgramAccounts: not a list")?
        .iter()
        .filter_map(|a| a["pubkey"].as_str()?.parse().ok())
        .collect())
}

fn main() {
    let a = parse();
    let mut chain = RpcChain::new(a.get("--rpc"));
    let key_path = a.get("--keypair").to_string();
    let key = || read_keypair_file(&key_path).expect("keypair");
    let interval = Duration::from_secs(a.flags.get("--interval").map(|s| s.parse().unwrap()).unwrap_or(10));

    if a.role == "keeper" && a.has("--reclaim-only") {
        let vault = a.pubkey("--vault");
        let mut k = Keeper { key: key(), vault, price: Pubkey::default(), executor: None, reclaim_from: 0 };
        let mut n = 0;
        loop {
            match k.reclaim(&mut chain) {
                Ok(Some(act)) => {
                    n += matches!(act, Action::CloseJob(_)) as u32;
                    println!("keeper: {act:?}");
                }
                Ok(None) => break,
                Err(e) => {
                    eprintln!("keeper: reclaim: {}", e.lines().next().unwrap_or(""));
                    std::thread::sleep(interval);
                }
            }
        }
        println!("keeper: closed {n} jobs");
        return;
    }

    let all = a.has("--all");
    let mut agents: HashMap<Pubkey, Tick> = HashMap::new();
    let mut listed = Instant::now() - Duration::from_secs(3600);
    if !all {
        let vault = a.pubkey("--vault");
        agents.insert(vault, make_agent(&a, &chain, key(), vault, state::Requester::Vault).unwrap_or_else(|e| panic!("{e}")));
    }

    loop {
        if all && listed.elapsed() >= Duration::from_secs(60) {
            listed = Instant::now();
            let lists = [
                (state::Requester::Vault, "vault", list_accounts(&chain, &proven_vault::ID, proven_vault::state::Vault::DISCRIMINATOR, 8 + <proven_vault::state::Vault as anchor_lang::Space>::INIT_SPACE)),
                (state::Requester::Agent, "agent", list_accounts(&chain, &agent_vault::ID, agent_vault::Agent::DISCRIMINATOR, 8 + <agent_vault::Agent as anchor_lang::Space>::INIT_SPACE)),
            ];
            for (kind, what, list) in lists {
                match list {
                    Ok(vs) => {
                        for v in vs {
                            if agents.contains_key(&v) {
                                continue;
                            }
                            match make_agent(&a, &chain, key(), v, kind) {
                                Ok(t) => {
                                    println!("{}: now running {what} {v}", a.role);
                                    agents.insert(v, t);
                                }
                                Err(e) => eprintln!("{}: skip {what} {v}: {e}", a.role),
                            }
                        }
                    }
                    Err(e) => eprintln!("{}: list {what}s: {e}", a.role),
                }
            }
        }
        for (v, tick) in agents.iter_mut() {
            match tick(&mut chain) {
                Ok(done) if !done.is_empty() => println!("{} {}: {done:?}", a.role, &v.to_string()[..8]),
                Ok(_) => {}
                Err(e) => eprintln!("{} {}: {}", a.role, &v.to_string()[..8], e.lines().next().unwrap_or("")),
            }
        }
        if a.has("--once") {
            break;
        }
        std::thread::sleep(interval);
    }
}
