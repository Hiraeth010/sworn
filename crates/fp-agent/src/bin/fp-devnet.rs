//! fp-devnet: one-time devnet setup for proof-registry + proven-vault (devnet build) + devnet-swap.
//!
//!   fp-devnet setup --rpc URL --keypair keys/devnet-deployer.json [--state devnet/devnet.json]
//!
//! Run from the repository root. Every step skips what already exists, so a failed run can be
//! re-run. It uses the real Llama 4 token ids and the prompt template proved on the GPU box
//! (step0/digit_table.json, step0/vault_prompts.json), FlashProve's published Maverick commitment, and
//! the live Pyth SOL/USD feed. Writes the addresses to the state file (no secrets in it).
//!
//! Keys (gitignored, made if missing): keys/devnet-prover.json, keys/devnet-verifier.json, keys/devnet-usdc-mint.json.

use std::{collections::BTreeMap, path::Path, str::FromStr};

use solana_sdk::program_pack::Pack;

use anchor_lang::{InstructionData, ToAccountMetas};
use fp_agent::{chain::rpc::RpcChain, keeper::DevnetSwap, proof::sha256, Chain};
use solana_sdk::{
    instruction::Instruction,
    pubkey::Pubkey,
    signature::{read_keypair_file, write_keypair_file, Keypair},
    signer::Signer,
    system_instruction, system_program,
};

const SOL: u64 = 1_000_000_000;
const USDC: u64 = 1_000_000;
const COMMITMENT: &str = "c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46";
/// Pyth SOL/USD, sponsored push feed (same address on mainnet and devnet).
const PYTH_SOL_USD: &str = "7UVimffxr9ow1uXYxsr4LHAcV58mLzhmwaeKvJ1pjLiE";
const ENDS: [u32; 4] = [200_008, 200_007, 200_001, 0];
/// Vault 1 had a 240 s snapshot window. Devnet Pyth updates come every ~306 s and drift ~18 s per
/// 900 s epoch against the epoch start, so 3-4 epochs in every 17 had no update in the window and
/// were skipped. Vault 2 uses a window longer than the update interval, so every epoch gets one.
const DEFAULT_VAULT_ID: u64 = 2;
const SNAPSHOT_WINDOW_SECS: u32 = 450;
const TEMPLATE_VERSION: u16 = 1;

fn pda(seeds: &[&[u8]], program: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(seeds, program).0
}

fn key_or_new(path: &str) -> Keypair {
    if let Ok(k) = read_keypair_file(path) {
        return k;
    }
    let k = Keypair::new();
    write_keypair_file(&k, path).expect("write keypair");
    println!("  made {path}: {}", k.pubkey());
    k
}

fn hex32(s: &str) -> [u8; 32] {
    let mut o = [0u8; 32];
    for i in 0..32 {
        o[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap();
    }
    o
}

fn json(path: &str) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap()
}

struct S {
    c: RpcChain,
    admin: Keypair,
    out: BTreeMap<String, String>,
}

impl S {
    fn exists(&self, k: &Pubkey) -> bool {
        self.c.account(k).is_some()
    }
    fn send(&mut self, what: &str, ixs: Vec<Instruction>, extra: &[&Keypair]) {
        let admin = self.admin.insecure_clone();
        let mut signers: Vec<&Keypair> = vec![&admin];
        signers.extend_from_slice(extra);
        match self.c.send(ixs, &signers) {
            Ok(()) => println!("  ok: {what}"),
            Err(e) => panic!("FAILED: {what}: {e}"),
        }
    }
    fn note(&mut self, name: &str, k: &Pubkey) {
        self.out.insert(name.into(), k.to_string());
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    if args.get(1).map(String::as_str) != Some("setup") {
        eprintln!("usage: fp-devnet setup --rpc URL --keypair FILE [--state devnet/devnet.json] [--vault-id N]");
        std::process::exit(2);
    }
    let rpc = flag("--rpc").unwrap_or_else(|| "https://api.devnet.solana.com".into());
    let state_path = flag("--state").unwrap_or_else(|| "devnet/devnet.json".into());
    let admin = read_keypair_file(flag("--keypair").expect("--keypair")).expect("keypair");
    let vault_id: u64 = flag("--vault-id").map(|v| v.parse().expect("--vault-id")).unwrap_or(DEFAULT_VAULT_ID);
    let mut s = S { c: RpcChain::new(&rpc), admin, out: BTreeMap::new() };
    let a = s.admin.pubkey();
    let (reg, vlt, swp) = (proof_registry::ID, proven_vault::ID, fp_agent::keeper::DEVNET_SWAP);
    for (n, p) in [("proof_registry", reg), ("proven_vault", vlt), ("devnet_swap", swp)] {
        assert!(s.c.account(&p).map(|x| x.executable).unwrap_or(false), "{n} ({p}) is not deployed");
        s.note(n, &p);
    }
    s.note("admin", &a);
    s.out.insert("vault_id".into(), vault_id.to_string());
    println!("admin {a}");

    let prover = key_or_new("keys/devnet-prover.json");
    let verifier = key_or_new("keys/devnet-verifier.json");
    let usdc_kp = key_or_new("keys/devnet-usdc-mint.json");
    let usdc_mint = usdc_kp.pubkey();
    let price = Pubkey::from_str(PYTH_SOL_USD).unwrap();
    s.note("prover", &prover.pubkey());
    s.note("verifier", &verifier.pubkey());
    s.note("usdc_mint", &usdc_mint);
    s.note("price", &price);

    // Pyth feed id straight from the account.
    let px = s.c.account(&price).expect("Pyth SOL/USD account");
    let feed_id: [u8; 32] = px.data[41..73].try_into().unwrap();
    println!("pyth feed {}", feed_id.iter().map(|b| format!("{b:02x}")).collect::<String>());

    // --- fund the role keys (small: devnet SOL is scarce) ---
    for (name, k, want) in [("prover", prover.pubkey(), SOL / 4), ("verifier", verifier.pubkey(), SOL / 10)] {
        let have = s.c.account(&k).map(|x| x.lamports).unwrap_or(0);
        if have < want / 2 {
            s.send(&format!("fund {name}"), vec![system_instruction::transfer(&a, &k, want - have)], &[]);
        }
    }

    // --- test USDC mint ---
    if !s.exists(&usdc_mint) {
        let rent = s.c.client.get_minimum_balance_for_rent_exemption(spl_token::state::Mint::LEN).unwrap();
        s.send(
            "create test USDC mint",
            vec![
                system_instruction::create_account(&a, &usdc_mint, rent, spl_token::state::Mint::LEN as u64, &spl_token::ID),
                spl_token::instruction::initialize_mint(&spl_token::ID, &usdc_mint, &a, None, 6).unwrap(),
            ],
            &[&usdc_kp],
        );
    }

    // --- registry ---
    let config = pda(&[b"config"], &reg);
    if !s.exists(&config) {
        s.send(
            "registry init_config",
            vec![Instruction {
                program_id: reg,
                accounts: proof_registry::accounts::InitConfig { admin: a, config, system_program: system_program::ID }.to_account_metas(None),
                data: proof_registry::instruction::InitConfig {
                    p: proof_registry::ConfigParams { challenge_secs: 180, unbond_secs: 600, min_bond: SOL / 10, challenge_bond: SOL / 20, slash_bps: 5_000, dispute_secs: 600 },
                }
                .data(),
            }],
            &[],
        );
        s.send(
            "registry set_committee",
            vec![Instruction {
                program_id: reg,
                accounts: proof_registry::accounts::AdminOnly { admin: a, config }.to_account_metas(None),
                data: proof_registry::instruction::SetCommittee { members: vec![verifier.pubkey()], threshold: 1 }.data(),
            }],
            &[],
        );
    }
    s.note("config", &config);

    let cid = hex32(COMMITMENT);
    let model = pda(&[b"model", &cid], &reg);
    if !s.exists(&model) {
        let sample = Path::new("step0/results/results/sample");
        let rd = |p: &str| std::fs::read(sample.join(p)).unwrap_or_else(|e| panic!("{p}: {e} (pull the Phase B results first)"));
        let config_hash = sha256(&[rd("config/policy.txt"), rd("config/KL.bin"), rd("config/layout.txt")].concat());
        let ivk_key_hash = sha256(&rd("ivk/key.bin"));
        let manifest = std::fs::read_to_string("FlashProve/examples/maverick/weights.sha256").expect("weights.sha256").replace('\r', "");
        let mut version = [0u8; 16];
        version[..6].copy_from_slice(b"0.16.0");
        let mut files_uri = [0u8; 64];
        let uri = b"github.com/anthropics/FlashProve@9e2bdd8f examples/maverick";
        files_uri[..uri.len()].copy_from_slice(uri);
        s.send(
            "registry register_model (published Maverick commitment)",
            vec![Instruction {
                program_id: reg,
                accounts: proof_registry::accounts::RegisterModel { admin: a, config, model, system_program: system_program::ID }.to_account_metas(None),
                data: proof_registry::instruction::RegisterModel {
                    a: proof_registry::ModelArgs {
                        commitment_id: cid,
                        config_hash,
                        ivk_key_hash,
                        weights_manifest_hash: sha256(manifest.as_bytes()),
                        flashprove_version: version,
                        window: 1024,
                        policy: proof_registry::POLICY_EXACT,
                        end_tokens: ENDS,
                        files_uri,
                    },
                }
                .data(),
            }],
            &[],
        );
    }
    s.note("model", &model);

    let prover_pda = pda(&[b"prover", prover.pubkey().as_ref()], &reg);
    if !s.exists(&prover_pda) {
        let p = prover.insecure_clone();
        let pk = p.pubkey();
        // The prover pays for its own registration and bond.
        match s.c.send(
            vec![Instruction {
                program_id: reg,
                accounts: proof_registry::accounts::RegisterProver { authority: pk, config, prover: prover_pda, system_program: system_program::ID }
                    .to_account_metas(None),
                data: proof_registry::instruction::RegisterProver { bond: SOL / 10 }.data(),
            }],
            &[&p],
        ) {
            Ok(()) => println!("  ok: register prover (0.1 SOL bond)"),
            Err(e) => panic!("FAILED: register prover: {e}"),
        }
    }
    s.note("prover_pda", &prover_pda);

    // --- devnet-swap pool ---
    let wsol = spl_token::native_mint::ID;
    let pool = pda(&[b"pool", usdc_mint.as_ref(), wsol.as_ref()], &swp);
    let (pool_usdc, pool_wsol) = DevnetSwap::pool_accounts(&pool);
    if !s.exists(&pool) {
        s.send(
            "devnet-swap init_pool (10 bps spread)",
            vec![Instruction {
                program_id: swp,
                accounts: devnet_swap::accounts::InitPool {
                    admin: a,
                    pool,
                    usdc_mint,
                    wsol_mint: wsol,
                    pool_usdc,
                    pool_wsol,
                    price_update: price,
                    token_program: spl_token::ID,
                    system_program: system_program::ID,
                    rent: solana_sdk::sysvar::rent::ID,
                }
                .to_account_metas(None),
                data: devnet_swap::instruction::InitPool { feed_id, spread_bps: 10, max_age_secs: 300 }.data(),
            }],
            &[],
        );
        s.send(
            "fund pool: 0.5 SOL as wSOL + 50,000 test USDC",
            vec![
                system_instruction::transfer(&a, &pool_wsol, SOL / 2),
                spl_token::instruction::sync_native(&spl_token::ID, &pool_wsol).unwrap(),
                spl_token::instruction::mint_to(&spl_token::ID, &usdc_mint, &pool_usdc, &a, &[], 50_000 * USDC).unwrap(),
            ],
            &[],
        );
    }
    s.note("pool", &pool);
    s.note("pool_usdc", &pool_usdc);
    s.note("pool_wsol", &pool_wsol);

    // --- vault ---
    let vault = pda(&[b"vault", a.as_ref(), &vault_id.to_le_bytes()], &vlt);
    let share_mint = pda(&[b"shares", vault.as_ref()], &vlt);
    let dead_shares = pda(&[b"dead", vault.as_ref()], &vlt);
    let usdc_vault = pda(&[b"usdc", vault.as_ref()], &vlt);
    let sol_vault = pda(&[b"wsol", vault.as_ref()], &vlt);
    if !s.exists(&vault) {
        s.send(
            &format!("vault {vault_id} init_vault (15-minute epochs, {SNAPSHOT_WINDOW_SECS} s snapshot window)"),
            vec![Instruction {
                program_id: vlt,
                accounts: proven_vault::accounts::InitVault {
                    admin: a,
                    vault,
                    model,
                    usdc_mint,
                    wsol_mint: wsol,
                    mint_auth: pda(&[b"mint_auth", vault.as_ref()], &vlt),
                    share_mint,
                    dead_auth: pda(&[b"dead_auth", vault.as_ref()], &vlt),
                    dead_shares,
                    usdc_vault,
                    sol_vault,
                    token_program: spl_token::ID,
                    system_program: system_program::ID,
                    rent: solana_sdk::sysvar::rent::ID,
                }
                .to_account_metas(None),
                data: proven_vault::instruction::InitVault {
                    vault_id,
                    p: proven_vault::state::VaultParams {
                        pyth_feed_id: feed_id,
                        prover: prover.pubkey(),
                        epoch_secs: 900,
                        snapshot_window_secs: SNAPSHOT_WINDOW_SECS,
                        attest_secs: 600,
                        execute_secs: 600,
                        timelock_secs: 1_800,
                        max_price_age_secs: 300,
                        max_move_bps: 2_000,
                        max_slippage_bps: 100,
                        max_conf_bps: 100,
                        price_step_cents: 50,
                        min_trade_micro: USDC,
                        job_fee_lamports: 1_000_000,
                        min_first_deposit: 10 * USDC,
                    },
                }
                .data(),
            }],
            &[],
        );
    }
    for (n, k) in [("vault", vault), ("share_mint", share_mint), ("usdc_vault", usdc_vault), ("sol_vault", sol_vault)] {
        s.note(n, &k);
    }

    // --- template + tables, from the files proved on the GPU box ---
    let template = pda(&[b"template", vault.as_ref(), &TEMPLATE_VERSION.to_le_bytes()], &vlt);
    let tables = pda(&[b"tables", template.as_ref()], &vlt);
    let v_now = fp_agent::state::vault(&s.c, &vault).expect("vault");
    if v_now.template != template {
        let prompts = json("step0/vault_prompts.json");
        let table = json("step0/digit_table.json");
        let u32s = |v: &serde_json::Value| v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect::<Vec<u32>>();
        let tpl = u32s(&prompts["template"]);
        let digits = u32s(&table["digits"]);
        let dot = table["dot"].as_u64().unwrap() as u32;
        let answers: Vec<proven_vault::state::AnswerArg> = ["0", "20", "40", "60", "80", "100"]
            .iter()
            .map(|p| proven_vault::state::AnswerArg { tokens: u32s(&table["answers"][*p]), target_sol_pct: p.parse().unwrap() })
            .collect();
        let edit = || proven_vault::accounts::EditTemplate { admin: a, vault, template, tables }.to_account_metas(None);
        if !s.exists(&template) {
            s.send(
                "create_template v1",
                vec![Instruction {
                    program_id: vlt,
                    accounts: proven_vault::accounts::CreateTemplate { admin: a, vault, template, tables, system_program: system_program::ID }.to_account_metas(None),
                    data: proven_vault::instruction::CreateTemplate { version: TEMPLATE_VERSION }.data(),
                }],
                &[],
            );
        }
        let len = tpl.len() as u16;
        for (i, chunk) in tpl.chunks(200).enumerate() {
            let data = proven_vault::instruction::WriteTemplate { offset: (i * 200) as u16, tokens: chunk.to_vec(), len, max_reply: 4 }.data();
            s.send(&format!("write_template ({} tokens)", tpl.len()), vec![Instruction { program_id: vlt, accounts: edit(), data }], &[]);
        }
        for (i, chunk) in digits.chunks(200).enumerate() {
            let data = proven_vault::instruction::WriteDigits { offset: (i * 200) as u16, tokens: chunk.to_vec() }.data();
            s.send(&format!("write_digits {}/6", i + 1), vec![Instruction { program_id: vlt, accounts: edit(), data }], &[]);
        }
        s.send("set_answers 0/20/40/60/80/100", vec![Instruction { program_id: vlt, accounts: edit(), data: proven_vault::instruction::SetAnswers { dot_token: dot, answers }.data() }], &[]);
        s.send("freeze_template", vec![Instruction { program_id: vlt, accounts: edit(), data: proven_vault::instruction::FreezeTemplate {}.data() }], &[]);
    }
    s.note("template", &template);
    s.note("tables", &tables);

    // --- admin deposits 100 test USDC ---
    let user_usdc = spl_associated_token_account::get_associated_token_address(&a, &usdc_mint);
    let user_shares = spl_associated_token_account::get_associated_token_address(&a, &share_mint);
    if !s.exists(&user_shares) {
        use spl_associated_token_account::instruction::create_associated_token_account_idempotent as ata;
        s.send(
            "mint 1,000 test USDC to admin",
            vec![
                ata(&a, &a, &usdc_mint, &spl_token::ID),
                ata(&a, &a, &share_mint, &spl_token::ID),
                spl_token::instruction::mint_to(&spl_token::ID, &usdc_mint, &user_usdc, &a, &[], 1_000 * USDC).unwrap(),
            ],
            &[],
        );
        s.send(
            "deposit 100 test USDC",
            vec![Instruction {
                program_id: vlt,
                accounts: proven_vault::accounts::Deposit {
                    user: a,
                    vault,
                    dead_shares,
                    price_update: price,
                    usdc_vault,
                    sol_vault,
                    share_mint,
                    mint_auth: pda(&[b"mint_auth", vault.as_ref()], &vlt),
                    user_usdc,
                    user_shares,
                    token_program: spl_token::ID,
                }
                .to_account_metas(None),
                data: proven_vault::instruction::Deposit { amount: 100 * USDC }.data(),
            }],
            &[],
        );
    }

    std::fs::create_dir_all(Path::new(&state_path).parent().unwrap()).ok();
    std::fs::write(&state_path, serde_json::to_string_pretty(&s.out).unwrap() + "\n").unwrap();
    println!("\nSETUP DONE. Addresses in {state_path}");
}
