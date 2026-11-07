//! fp-devnet: devnet setup for proof-registry + proven-vault v2 (devnet build) + devnet-swap.
//!
//!   fp-devnet setup --rpc URL --keypair keys/devnet-deployer.json [--state devnet/devnet.json]
//!
//! Run from the repository root. Every step skips what already exists, so a failed run can be
//! re-run. It sets up:
//! - the registry (config, committee, FlashProve's published Maverick commitment, a bonded prover);
//! - the vault protocol (treasury, fee rates) and the model's shared digit table (real Llama 4 ids);
//! - test tokens tSOL/tBTC/tETH/tBONK/tJUP, each with a devnet-swap pool priced by its live Pyth
//!   feed (devnet has no Jupiter and little SOL, so every devnet vault trades test tokens);
//! - the flagship vault, with the prompt template proved on the GPU box, and a 100 tUSDC deposit.
//!
//! Writes the addresses to the state file (no secrets in it). Keys (gitignored, made if missing):
//! keys/devnet-prover.json, keys/devnet-verifier.json, keys/devnet-usdc-mint.json,
//! keys/devnet-faucet.json (mint authority of every test token), keys/devnet-treasury.json.

use std::{collections::BTreeMap, path::Path};

use solana_sdk::program_pack::Pack;

use anchor_lang::{InstructionData, ToAccountMetas};
use fp_agent::{chain::rpc::RpcChain, keeper::DevnetSwap, proof::sha256, state, Chain};
use fp_core::render::{Slot, SLOT_MARK};
use solana_sdk::{
    instruction::Instruction,
    pubkey::Pubkey,
    signature::{read_keypair_file, write_keypair_file, Keypair},
    signer::Signer,
    system_instruction, system_program,
};
use spl_associated_token_account::{get_associated_token_address as ata, instruction::create_associated_token_account_idempotent as create_ata};

const SOL: u64 = 1_000_000_000;
const USDC: u64 = 1_000_000;
const COMMITMENT: &str = "c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46";
const ENDS: [u32; 4] = [200_008, 200_007, 200_001, 0];
const FLAGSHIP_ID: u64 = 3;
const TEMPLATE_VERSION: u16 = 1;
/// Devnet Pyth sponsored feeds update every ~306 s, so windows and price ages must exceed that.
const SNAPSHOT_WINDOW_SECS: u32 = 450;
const MAX_PRICE_AGE_SECS: u32 = 600;

/// (symbol, decimals, Pyth feed id, price decimals for prompts, price step in those units)
const TOKENS: [(&str, u8, &str, u8, u64); 5] = [
    ("tSOL", 9, "ef0d8b6fda2ceba41da15d4095d1da392a0d2f8ed0c6c7bc0f4cfac8c280b56d", 2, 50),
    ("tBTC", 8, "e62df6c8b4a85fe1a67db44dc12de5db330f7ac66b72dc658afedf0f4a415b43", 0, 50),
    ("tETH", 8, "ff61491a931112ddf1bd8147cd1b641375f79f5825126d665480874634fd0ace", 2, 100),
    ("tBONK", 5, "72b021217ca3fe68922a19aaf990109cb9d84e9ad004b4d2025ad6f529314419", 10, 1),
    ("tJUP", 6, "0a0408d619e9380abad35060f9192039ed5042fa6f82301d0e48bb52be830996", 4, 10),
];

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

fn name32(s: &str) -> [u8; 32] {
    let mut n = [0u8; 32];
    n[..s.len().min(32)].copy_from_slice(&s.as_bytes()[..s.len().min(32)]);
    n
}

/// The step-0 template used v1 slot ids (SLOT_MARK | 1..=6); map them to v2 slot tokens.
fn v2_slot(t: u32) -> u32 {
    if t < SLOT_MARK {
        return t;
    }
    match t & 0xFFFF {
        1 => Slot::Price.token(),
        2 => Slot::PriceAgo(1).token(),
        3 => Slot::BasePct.token(),
        4 => Slot::UsdcPct.token(),
        5 => Slot::NavUsd.token(),
        6 => Slot::EpochIndex.token(),
        x => panic!("unknown v1 slot {x}"),
    }
}

struct S {
    c: RpcChain,
    admin: Keypair,
    out: serde_json::Map<String, serde_json::Value>,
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
        self.out.insert(name.into(), k.to_string().into());
    }
    fn create_mint(&mut self, what: &str, mint: &Keypair, decimals: u8, authority: &Pubkey) {
        if self.exists(&mint.pubkey()) {
            return;
        }
        let rent = self.c.client.get_minimum_balance_for_rent_exemption(spl_token::state::Mint::LEN).unwrap();
        let a = self.admin.pubkey();
        self.send(
            what,
            vec![
                system_instruction::create_account(&a, &mint.pubkey(), rent, spl_token::state::Mint::LEN as u64, &spl_token::ID),
                spl_token::instruction::initialize_mint(&spl_token::ID, &mint.pubkey(), authority, None, decimals).unwrap(),
            ],
            &[mint],
        );
    }
    /// Pico-USD per whole token from a Pyth account.
    fn pico(&self, price: &Pubkey) -> u64 {
        fp_agent::keeper::read_price(&self.c, price).unwrap_or_else(|e| panic!("price {price}: {e}")).0
    }
}

/// Agents still in the layout from before per-agent models (32 bytes shorter). Plain-JSON
/// getProgramAccounts: the devnet RPC rejects the extra fields solana-client adds.
fn old_layout_agents(c: &RpcChain) -> Vec<Pubkey> {
    use solana_client::rpc_request::RpcRequest;
    use solana_sdk::bs58;
    let size = 8 + <agent_vault::Agent as anchor_lang::Space>::INIT_SPACE - 32;
    let params = serde_json::json!([
        agent_vault::ID.to_string(),
        { "encoding": "base64", "dataSlice": { "offset": 0, "length": 0 },
          "filters": [ { "dataSize": size }, { "memcmp": { "offset": 0, "bytes": bs58::encode(<agent_vault::Agent as anchor_lang::Discriminator>::DISCRIMINATOR).into_string() } } ] }
    ]);
    let res: serde_json::Value = c.client.send(RpcRequest::GetProgramAccounts, params).expect("getProgramAccounts");
    res.as_array().expect("list").iter().filter_map(|a| a["pubkey"].as_str()?.parse().ok()).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    if args.get(1).map(String::as_str) == Some("open-proving") || args.get(1).map(String::as_str) == Some("close-proving") {
        // Let any bonded prover answer vault and agent jobs (or go back to only ours).
        let open = args[1] == "open-proving";
        let rpc = flag("--rpc").unwrap_or_else(|| "https://api.devnet.solana.com".into());
        let admin = read_keypair_file(flag("--keypair").expect("--keypair")).expect("keypair");
        let mut c = RpcChain::new(&rpc);
        let a = admin.pubkey();
        let ours = read_keypair_file("keys/devnet-prover.json").expect("keys/devnet-prover.json").pubkey();
        let prover = if open { Pubkey::default() } else { ours };
        let pr = state::protocol(&c).expect("protocol");
        let p = proven_vault::state::ProtocolParams {
            treasury: pr.treasury,
            prover,
            job_fee_lamports: pr.job_fee_lamports,
            mgmt_bps: pr.mgmt_bps,
            perf_cut_bps: pr.perf_cut_bps,
            max_creator_mgmt_bps: pr.max_creator_mgmt_bps,
            max_creator_perf_bps: pr.max_creator_perf_bps,
            max_slippage_bps: pr.max_slippage_bps,
            min_epoch_secs: pr.min_epoch_secs,
        };
        let mut ixs = vec![Instruction {
            program_id: proven_vault::ID,
            accounts: proven_vault::accounts::AdminProtocol { admin: a, protocol: state::protocol_pda() }.to_account_metas(None),
            data: proven_vault::instruction::UpdateProtocol { p, new_admin: a }.data(),
        }];
        if let Ok(ac) = state::agent_config(&c) {
            ixs.push(Instruction {
                program_id: agent_vault::ID,
                accounts: agent_vault::accounts::AdminConfig { admin: a, config: pda(&[b"agent_config"], &agent_vault::ID) }.to_account_metas(None),
                data: agent_vault::instruction::UpdateConfig {
                    p: agent_vault::ConfigParams {
                        treasury: ac.treasury,
                        prover,
                        job_fee_lamports: ac.job_fee_lamports,
                        decision_fee_lamports: ac.decision_fee_lamports,
                        attest_secs: ac.attest_secs,
                        execute_secs: ac.execute_secs,
                    },
                    new_admin: a,
                }
                .data(),
            });
        }
        c.send(ixs, &[&admin]).unwrap_or_else(|e| panic!("FAILED: {e}"));
        println!("{}: vault jobs and agent jobs now assigned to {}", args[1], if open { "any bonded prover".to_string() } else { ours.to_string() });
        return;
    }
    if args.get(1).map(String::as_str) == Some("migrate-agents") {
        // After the agent-vault upgrade that gave each agent its own model: grow every old agent
        // and set its model to the config's default.
        let rpc = flag("--rpc").unwrap_or_else(|| "https://api.devnet.solana.com".into());
        let admin = read_keypair_file(flag("--keypair").expect("--keypair")).expect("keypair");
        let mut c = RpcChain::new(&rpc);
        let old = old_layout_agents(&c);
        println!("{} agent(s) in the old layout", old.len());
        for agent in old {
            let ix = Instruction {
                program_id: agent_vault::ID,
                accounts: agent_vault::accounts::MigrateAgent { payer: admin.pubkey(), config: pda(&[b"agent_config"], &agent_vault::ID), agent, system_program: system_program::ID }
                    .to_account_metas(None),
                data: agent_vault::instruction::MigrateAgent {}.data(),
            };
            match c.send(vec![ix], &[&admin]) {
                Ok(()) => println!("  migrated {agent}"),
                Err(e) => println!("  FAILED {agent}: {e}"),
            }
        }
        return;
    }
    if args.get(1).map(String::as_str) != Some("setup") {
        eprintln!("usage: fp-devnet (setup | open-proving | close-proving | migrate-agents) --rpc URL --keypair FILE [--state devnet/devnet.json]");
        std::process::exit(2);
    }
    let rpc = flag("--rpc").unwrap_or_else(|| "https://api.devnet.solana.com".into());
    let state_path = flag("--state").unwrap_or_else(|| "devnet/devnet.json".into());
    let admin = read_keypair_file(flag("--keypair").expect("--keypair")).expect("keypair");
    let mut s = S { c: RpcChain::new(&rpc), admin, out: serde_json::Map::new() };
    let a = s.admin.pubkey();
    let (reg, vlt, swp) = (proof_registry::ID, proven_vault::ID, fp_agent::keeper::DEVNET_SWAP);
    for (n, p) in [("proof_registry", reg), ("proven_vault", vlt), ("devnet_swap", swp)] {
        assert!(s.c.account(&p).map(|x| x.executable).unwrap_or(false), "{n} ({p}) is not deployed");
        s.note(n, &p);
    }
    s.note("admin", &a);
    println!("admin {a}");

    let prover = key_or_new("keys/devnet-prover.json");
    let verifier = key_or_new("keys/devnet-verifier.json");
    let faucet = key_or_new("keys/devnet-faucet.json");
    let treasury = key_or_new("keys/devnet-treasury.json");
    let usdc_kp = key_or_new("keys/devnet-usdc-mint.json");
    let usdc_mint = usdc_kp.pubkey();
    for (n, k) in [("prover", prover.pubkey()), ("verifier", verifier.pubkey()), ("faucet", faucet.pubkey()), ("treasury", treasury.pubkey()), ("usdc_mint", usdc_mint)] {
        s.note(n, &k);
    }

    // --- fund the role keys (small: devnet SOL is scarce) ---
    for (name, k, want) in [("prover", prover.pubkey(), SOL / 4), ("verifier", verifier.pubkey(), SOL / 10), ("faucet", faucet.pubkey(), SOL / 2)] {
        let have = s.c.account(&k).map(|x| x.lamports).unwrap_or(0);
        if have < want / 2 {
            s.send(&format!("fund {name}"), vec![system_instruction::transfer(&a, &k, want - have)], &[]);
        }
    }

    // --- test USDC; the faucet key mints every test token ---
    s.create_mint("create test USDC mint", &usdc_kp, 6, &faucet.pubkey());
    let usdc_auth = spl_token::state::Mint::unpack(&s.c.account(&usdc_mint).unwrap().data).unwrap().mint_authority;
    if usdc_auth == Some(a).into() {
        s.send(
            "hand test USDC mint authority to the faucet key",
            vec![spl_token::instruction::set_authority(&spl_token::ID, &usdc_mint, Some(&faucet.pubkey()), spl_token::instruction::AuthorityType::MintTokens, &a, &[]).unwrap()],
            &[],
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
        s.c.send(
            vec![Instruction {
                program_id: reg,
                accounts: proof_registry::accounts::RegisterProver { authority: pk, config, prover: prover_pda, system_program: system_program::ID }.to_account_metas(None),
                data: proof_registry::instruction::RegisterProver { bond: SOL / 10 }.data(),
            }],
            &[&p],
        )
        .unwrap_or_else(|e| panic!("FAILED: register prover: {e}"));
        println!("  ok: register prover (0.1 SOL bond)");
    }
    s.note("prover_pda", &prover_pda);

    // --- vault protocol + shared digit table ---
    let protocol = state::protocol_pda();
    let digits = state::digits_pda(&model);
    if !s.exists(&protocol) {
        s.send(
            "init_protocol (1%/yr protocol fee, 20% of creator performance fees)",
            vec![Instruction {
                program_id: vlt,
                accounts: proven_vault::accounts::InitProtocol { admin: a, protocol, usdc_mint, model, system_program: system_program::ID }.to_account_metas(None),
                data: proven_vault::instruction::InitProtocol {
                    p: proven_vault::state::ProtocolParams {
                        treasury: treasury.pubkey(),
                        prover: prover.pubkey(),
                        job_fee_lamports: 1_000_000,
                        mgmt_bps: 100,
                        perf_cut_bps: 2_000,
                        max_creator_mgmt_bps: 300,
                        max_creator_perf_bps: 3_000,
                        max_slippage_bps: 300,
                        min_epoch_secs: 900,
                    },
                }
                .data(),
            }],
            &[],
        );
    }
    s.note("protocol", &protocol);
    let frozen = s.c.account(&digits).map(|d| d.data[8 + 32 + 4440 + 4] == 1).unwrap_or(false);
    if !frozen {
        let table = json("step0/digit_table.json");
        let ids: Vec<u32> = table["digits"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect();
        let dot = table["dot"].as_u64().unwrap() as u32;
        if !s.exists(&digits) {
            s.send(
                "create_digits",
                vec![Instruction {
                    program_id: vlt,
                    accounts: proven_vault::accounts::CreateDigits { admin: a, protocol, model, digits, system_program: system_program::ID }.to_account_metas(None),
                    data: proven_vault::instruction::CreateDigits {}.data(),
                }],
                &[],
            );
        }
        let edit = proven_vault::accounts::EditDigits { admin: a, protocol, digits }.to_account_metas(None);
        for (i, chunk) in ids.chunks(200).enumerate() {
            let data = proven_vault::instruction::WriteDigits { offset: (i * 200) as u16, tokens: chunk.to_vec(), dot_token: dot }.data();
            s.send(&format!("write_digits {}/6", i + 1), vec![Instruction { program_id: vlt, accounts: edit.clone(), data }], &[]);
        }
        s.send("freeze_digits", vec![Instruction { program_id: vlt, accounts: edit, data: proven_vault::instruction::FreezeDigits {}.data() }], &[]);
    }
    s.note("digits", &digits);

    // --- test tokens + pools ---
    let fa = faucet.pubkey();
    let mut tokens = vec![];
    for (sym, dec, feed, price_decimals, price_step) in TOKENS {
        let mint_kp = key_or_new(&format!("keys/devnet-mint-{}.json", sym.to_lowercase()));
        let mint = mint_kp.pubkey();
        s.create_mint(&format!("create {sym} mint"), &mint_kp, dec, &fa);
        let feed_id = hex32(feed);
        let price = state::pyth_feed_account(&feed_id);
        let pool = DevnetSwap::pool(&usdc_mint, &mint);
        let (pool_usdc, pool_base) = DevnetSwap::pool_accounts(&pool);
        if !s.exists(&pool) {
            s.send(
                &format!("devnet-swap pool {sym}/tUSDC (10 bps spread)"),
                vec![Instruction {
                    program_id: swp,
                    accounts: devnet_swap::accounts::InitPool {
                        admin: a,
                        pool,
                        usdc_mint,
                        wsol_mint: mint,
                        pool_usdc,
                        pool_wsol: pool_base,
                        price_update: price,
                        token_program: spl_token::ID,
                        system_program: system_program::ID,
                        rent: solana_sdk::sysvar::rent::ID,
                    }
                    .to_account_metas(None),
                    data: devnet_swap::instruction::InitPool { feed_id, spread_bps: 10, max_age_secs: MAX_PRICE_AGE_SECS }.data(),
                }],
                &[],
            );
            // $10M of each side.
            let pico = s.pico(&price);
            let base_amt = fp_core::math::base_for_usd(10_000_000 * USDC, dec, pico);
            s.send(
                &format!("fund {sym} pool: $10M each side"),
                vec![
                    spl_token::instruction::mint_to(&spl_token::ID, &usdc_mint, &pool_usdc, &fa, &[], 10_000_000 * USDC).unwrap(),
                    spl_token::instruction::mint_to(&spl_token::ID, &mint, &pool_base, &fa, &[], base_amt).unwrap(),
                ],
                &[&faucet],
            );
        }
        tokens.push(serde_json::json!({
            "symbol": sym, "mint": mint.to_string(), "decimals": dec, "feed_id": feed, "price": price.to_string(),
            "pool": pool.to_string(), "price_decimals": price_decimals, "price_step": price_step,
        }));
    }
    s.out.insert("tokens".into(), serde_json::Value::Array(tokens.clone()));

    // --- flagship vault: tSOL, the template proved on the GPU box ---
    let tsol = tokens[0]["mint"].as_str().unwrap().parse::<Pubkey>().unwrap();
    let sol_feed = hex32(TOKENS[0].2);
    let sol_price = state::pyth_feed_account(&sol_feed);
    let vault = pda(&[b"vault", a.as_ref(), &FLAGSHIP_ID.to_le_bytes()], &vlt);
    let share_mint = pda(&[b"shares", vault.as_ref()], &vlt);
    let dead_shares = pda(&[b"dead", vault.as_ref()], &vlt);
    let usdc_vault = pda(&[b"usdc", vault.as_ref()], &vlt);
    let base_vault = pda(&[b"base", vault.as_ref()], &vlt);
    let creator_fees = pda(&[b"creator_fees", vault.as_ref()], &vlt);
    let protocol_fees = pda(&[b"protocol_fees", vault.as_ref()], &vlt);
    let mint_auth = state::mint_auth_pda(&vault);
    if !s.exists(&vault) {
        s.send(
            "flagship init_vault (tSOL, 15-minute epochs, 1%/yr + 10% performance creator fees)",
            vec![Instruction {
                program_id: vlt,
                accounts: proven_vault::accounts::InitVault {
                    creator: a,
                    protocol,
                    vault,
                    model,
                    digits,
                    usdc_mint,
                    base_mint: tsol,
                    mint_auth,
                    share_mint,
                    dead_auth: pda(&[b"dead_auth", vault.as_ref()], &vlt),
                    dead_shares,
                    usdc_vault,
                    base_vault,
                    creator_fees,
                    treasury: treasury.pubkey(),
                    protocol_fees,
                    token_program: spl_token::ID,
                    system_program: system_program::ID,
                    rent: solana_sdk::sysvar::rent::ID,
                }
                .to_account_metas(None),
                data: proven_vault::instruction::InitVault {
                    vault_id: FLAGSHIP_ID,
                    p: proven_vault::state::VaultParams {
                        name: name32("Sworn Flagship: SOL"),
                        pyth_feed_id: sol_feed,
                        epoch_secs: 900,
                        snapshot_window_secs: SNAPSHOT_WINDOW_SECS,
                        attest_secs: 600,
                        execute_secs: 600,
                        timelock_secs: 1_800,
                        max_price_age_secs: MAX_PRICE_AGE_SECS,
                        max_move_bps: 2_000,
                        max_slippage_bps: 100,
                        max_conf_bps: 100,
                        price_decimals: 2,
                        price_step: 50,
                        min_trade_micro: USDC,
                        min_first_deposit: 10 * USDC,
                        max_nav_micro: 0,
                        creator_mgmt_bps: 100,
                        creator_perf_bps: 1_000,
                    },
                }
                .data(),
            }],
            &[],
        );
    }
    s.note("vault", &vault);
    s.note("share_mint", &share_mint);

    let template = state::template_pda(&vault, TEMPLATE_VERSION);
    let v_now = state::vault(&s.c, &vault).expect("vault");
    if v_now.template != template {
        let prompts = json("step0/vault_prompts.json");
        let table = json("step0/digit_table.json");
        let u32s = |v: &serde_json::Value| v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect::<Vec<u32>>();
        let tpl: Vec<u32> = u32s(&prompts["template"]).into_iter().map(v2_slot).collect();
        let answers: Vec<proven_vault::state::AnswerArg> = ["0", "20", "40", "60", "80", "100"]
            .iter()
            .map(|p| proven_vault::state::AnswerArg { tokens: u32s(&table["answers"][*p]), target_pct: p.parse().unwrap() })
            .collect();
        let edit = proven_vault::accounts::EditTemplate { creator: a, vault, template }.to_account_metas(None);
        if !s.exists(&template) {
            s.send(
                "create_template v1",
                vec![Instruction {
                    program_id: vlt,
                    accounts: proven_vault::accounts::CreateTemplate { creator: a, vault, template, system_program: system_program::ID }.to_account_metas(None),
                    data: proven_vault::instruction::CreateTemplate { version: TEMPLATE_VERSION }.data(),
                }],
                &[],
            );
        }
        let len = tpl.len() as u16;
        for (i, chunk) in tpl.chunks(200).enumerate() {
            let data = proven_vault::instruction::WriteTemplate { offset: (i * 200) as u16, tokens: chunk.to_vec(), len, max_reply: 4 }.data();
            s.send(&format!("write_template ({} tokens)", tpl.len()), vec![Instruction { program_id: vlt, accounts: edit.clone(), data }], &[]);
        }
        s.send("set_answers 0/20/40/60/80/100", vec![Instruction { program_id: vlt, accounts: edit.clone(), data: proven_vault::instruction::SetAnswers { answers }.data() }], &[]);
        s.send("freeze_template", vec![Instruction { program_id: vlt, accounts: edit, data: proven_vault::instruction::FreezeTemplate {}.data() }], &[]);
    }
    s.note("template", &template);

    // --- agent-vault config: AI agents trading their own funds on proven replies ---
    let agt = agent_vault::ID;
    if s.c.account(&agt).map(|x| x.executable).unwrap_or(false) {
        let agent_config = pda(&[b"agent_config"], &agt);
        if !s.exists(&agent_config) {
            s.send(
                "agent-vault init_config (0.001 SOL prover fee + 0.001 SOL protocol fee per decision)",
                vec![Instruction {
                    program_id: agt,
                    accounts: agent_vault::accounts::InitConfig { admin: a, config: agent_config, model, usdc_mint, system_program: system_program::ID }.to_account_metas(None),
                    data: agent_vault::instruction::InitConfig {
                        p: agent_vault::ConfigParams {
                            treasury: treasury.pubkey(),
                            prover: prover.pubkey(),
                            job_fee_lamports: 1_000_000,
                            decision_fee_lamports: 1_000_000,
                            attest_secs: 600,
                            execute_secs: 600,
                        },
                    }
                    .data(),
                }],
                &[],
            );
        }
        s.note("agent_vault", &agt);
        s.note("agent_config", &agent_config);
    }

    // --- admin deposits 100 test USDC into the flagship ---
    let user_usdc = ata(&a, &usdc_mint);
    let user_shares = ata(&a, &share_mint);
    if !s.exists(&user_shares) {
        s.send(
            "mint 1,000 test USDC to admin",
            vec![
                create_ata(&a, &a, &usdc_mint, &spl_token::ID),
                create_ata(&a, &a, &share_mint, &spl_token::ID),
                create_ata(&a, &a, &tsol, &spl_token::ID),
                spl_token::instruction::mint_to(&spl_token::ID, &usdc_mint, &user_usdc, &fa, &[], 1_000 * USDC).unwrap(),
            ],
            &[&faucet],
        );
        s.send(
            "deposit 100 test USDC",
            vec![Instruction {
                program_id: vlt,
                accounts: proven_vault::accounts::Deposit {
                    user: a,
                    vault,
                    dead_shares,
                    price_update: sol_price,
                    usdc_vault,
                    base_vault,
                    share_mint,
                    mint_auth,
                    creator_fees,
                    protocol_fees,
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
    let sorted: BTreeMap<_, _> = s.out.into_iter().collect();
    std::fs::write(&state_path, serde_json::to_string_pretty(&sorted).unwrap() + "\n").unwrap();
    println!("\nSETUP DONE. Addresses in {state_path}");
}
