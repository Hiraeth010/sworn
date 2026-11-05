//! fp-agent: run one role against an RPC node.
//!
//!   fp-agent keeper   --rpc URL --keypair FILE --vault PUBKEY --price PUBKEY [--devnet-swap POOL] [--reclaim-only]
//!   fp-agent prover   --rpc URL --keypair FILE --vault PUBKEY --store DIR (--mock-answer 100050 | --prover-cmd PROG [ARG..] --)
//!   fp-agent verifier --rpc URL --keypair FILE --vault PUBKEY --store DIR (--mock | --cp-verify BIN --config DIR --ivk DIR) [--challenge]
//!
//! Common: --interval SECS (default 10), --once.
//! --mock-answer takes the answer's token ids, comma-separated (end token is appended).
//! --devnet-swap: execute trades through devnet-swap's POOL (needs the vault's devnet build).
//! --reclaim-only: close every finished epoch's job (rent back to the snapshot payer), then exit.
//!   For a vault nobody runs any more; it starts no new epochs.

use std::{collections::HashMap, path::PathBuf, str::FromStr, time::Duration};

use fp_agent::{chain::rpc::RpcChain, keeper::Keeper, proof::LocalStore, prover, verifier, Chain};
use solana_sdk::{pubkey::Pubkey, signature::read_keypair_file};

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
            "--once" | "--challenge" | "--mock" | "--reclaim-only" => switches.push(a),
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

fn main() {
    let a = parse();
    let mut chain = RpcChain::new(a.get("--rpc"));
    let key = read_keypair_file(a.get("--keypair")).expect("keypair");
    let vault = a.pubkey("--vault");
    let interval = Duration::from_secs(a.flags.get("--interval").map(|s| s.parse().unwrap()).unwrap_or(10));
    let store = || Box::new(LocalStore::new(PathBuf::from(a.get("--store"))));

    let mut tick: Box<dyn FnMut(&mut dyn Chain) -> fp_agent::Result<Vec<fp_agent::Action>>> = match a.role.as_str() {
        "keeper" => {
            // Without --devnet-swap there is no executor yet: settled epochs void after execute_secs.
            let price = a.pubkey("--price");
            let executor: Option<Box<dyn fp_agent::keeper::Executor>> =
                a.flags.get("--devnet-swap").map(|_| Box::new(fp_agent::keeper::DevnetSwap { pool: a.pubkey("--devnet-swap"), price }) as _);
            let mut k = Keeper { key, vault, price, executor, reclaim_from: 0 };
            if a.has("--reclaim-only") {
                let mut n = 0;
                loop {
                    match k.reclaim(&mut chain) {
                        Ok(Some(act)) => {
                            n += matches!(act, fp_agent::Action::CloseJob(_)) as u32;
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
            Box::new(move |c| k.tick(c))
        }
        "prover" => {
            let p: Box<dyn prover::Prover> = if let Some(ids) = a.flags.get("--mock-answer") {
                Box::new(prover::MockProver { answer: ids.split(',').map(|x| x.trim().parse().unwrap()).collect() })
            } else if !a.prover_cmd.is_empty() {
                Box::new(prover::CommandProver { program: a.prover_cmd[0].clone(), args: a.prover_cmd[1..].to_vec(), work_dir: PathBuf::from(a.get("--store")).join("work") })
            } else {
                usage()
            };
            let mut p = prover::ProverAgent { authority: key, vault, prover: p, store: store() };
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
                })
            };
            let mut v = verifier::VerifierAgent::new(key, vault, v, store(), a.has("--challenge"));
            Box::new(move |c| Ok(v.tick(c)?.into_iter().collect()))
        }
        _ => usage(),
    };

    loop {
        match tick(&mut chain) {
            Ok(done) if !done.is_empty() => println!("{}: {done:?}", a.role),
            Ok(_) => {}
            Err(e) => eprintln!("{}: {e}", a.role),
        }
        if a.has("--once") {
            break;
        }
        std::thread::sleep(interval);
    }
}
