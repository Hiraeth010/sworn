//! End-to-end tests: proof-registry + proven-vault + a mock Jupiter, all as compiled SBF programs
//! inside LiteSVM. Pyth is faked by writing PriceUpdateV2-shaped accounts owned by the Pyth
//! receiver program id.
//!
//! Build first (from the repo root, with CARGO_TARGET_DIR unset):
//!   env -u CARGO_TARGET_DIR anchor build
//!   env -u CARGO_TARGET_DIR cargo build-sbf --manifest-path tests/mock-jupiter/Cargo.toml
//! Run:
//!   cargo test -p fp-e2e -- --nocapture --test-threads 1

use std::path::PathBuf;

use anchor_lang::{AccountDeserialize, InstructionData, ToAccountMetas};
use litesvm::LiteSVM;
use sha2::{Digest, Sha256};
use solana_sdk::{
    account::Account,
    clock::Clock,
    compute_budget::ComputeBudgetInstruction,
    instruction::{AccountMeta, Instruction, InstructionError},
    program_option::COption,
    program_pack::Pack,
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    system_instruction, system_program,
    transaction::{Transaction, TransactionError},
};
use spl_associated_token_account::{get_associated_token_address, instruction::create_associated_token_account};

use fp_core::{math, render::{self, Slot}};
use proof_registry::{status, Job};
use proven_vault::state::{epoch_state, AnswerArg, Epoch, ProtocolParams, Vault, VaultParams};

const REG: Pubkey = proof_registry::ID;
const VLT: Pubkey = proven_vault::ID;
const EOT: u32 = 200_008; // placeholder end-token id
const T0: i64 = 1_800_000_000;
const DAY: i64 = 86_400;
const FEED: [u8; 32] = [7u8; 32];
const COMMITMENT: &str = "c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46";
const DOT: u32 = 13;
const SOL: u64 = 1_000_000_000;
const USDC: u64 = 1_000_000;
const FEE: u64 = 10_000_000; // 0.01 SOL prover fee per epoch
/// $187.42 as Pyth (expo -8) and as pico-USD.
const PX: i64 = 18_742_000_000;
const PX_PICO: u64 = 187_420_000_000_000;

// ---------------- harness ----------------

fn so(name: &str) -> Vec<u8> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/deploy");
    let p = root.join(format!("{name}.so"));
    std::fs::read(&p).unwrap_or_else(|_| panic!("missing {} (see the build lines at the top of this file)", p.display()))
}

fn pda(seeds: &[&[u8]], program: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(seeds, program).0
}

fn vault_err(e: proven_vault::VaultError) -> u32 {
    e as u32 + 6000
}
fn reg_err(e: proof_registry::RegistryError) -> u32 {
    e as u32 + 6000
}

/// Fake digit table: "0".."9" → 100_000.., "00".."99" → 100_010.., "000".."999" → 100_110..
fn digits() -> Vec<u32> {
    (0..render::DIGIT_TABLE_LEN as u32).map(|i| 100_000 + i).collect()
}

fn template_tokens() -> Vec<u32> {
    let mut t: Vec<u32> = (2000..2010).collect(); // stand-in instruction text
    t.extend([
        2010, Slot::Price.token(),
        2011, Slot::PriceAgo(1).token(),
        2012, Slot::BasePct.token(),
        2013, Slot::UsdcPct.token(),
        2014, Slot::NavUsd.token(),
        2015, Slot::EpochIndex.token(),
        2016,
    ]);
    t
}

/// Reply token(s) meaning "target `pct`%": the digit token for that number.
fn answer_tokens(pct: u64) -> Vec<u32> {
    let mut v = vec![];
    render::render_uint(pct, &digits(), &mut v);
    v
}

/// What a test vault looks like.
#[derive(Clone)]
struct Opts {
    tpl: Vec<u32>,
    protocol_mgmt_bps: u16,
    perf_cut_bps: u16,
    creator_mgmt_bps: u16,
    creator_perf_bps: u16,
    max_nav_micro: u64,
    /// Base token: decimals, Pyth expo, price decimals in the prompt, price step.
    base_decimals: u8,
    expo: i32,
    price_decimals: u8,
    price_step: u64,
    /// Initial Pyth price (in `expo`).
    price: i64,
    /// Register a second model (with its own digit table) and create the vault on it.
    second_model: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Self {
            tpl: template_tokens(),
            protocol_mgmt_bps: 0,
            perf_cut_bps: 0,
            creator_mgmt_bps: 0,
            creator_perf_bps: 0,
            max_nav_micro: 0,
            base_decimals: 9,
            expo: -8,
            price_decimals: 2,
            price_step: 50,
            price: PX,
            second_model: false,
        }
    }
}

struct H {
    svm: LiteSVM,
    o: Opts,
    admin: Keypair,
    treasury: Keypair,
    creator: Keypair,
    prover: Keypair,
    other_prover: Keypair,
    keeper: Keypair,
    user: Keypair,
    challenger: Keypair,
    members: [Keypair; 3],
    pool_auth: Keypair,
    usdc_mint: Pubkey,
    base_mint: Pubkey,
    price: Pubkey,
    model: Pubkey,
    digits: Pubkey,
    vault: Pubkey,
    share_mint: Pubkey,
    dead_shares: Pubkey,
    usdc_vault: Pubkey,
    base_vault: Pubkey,
    creator_fees: Pubkey,
    protocol_fees: Pubkey,
    template: Pubkey,
    user_usdc: Pubkey,
    user_shares: Pubkey,
    user_base: Pubkey,
    pool_usdc: Pubkey,
    pool_base: Pubkey,
}

impl H {
    fn send(&mut self, ixs: Vec<Instruction>, signers: &[&Keypair]) -> Result<u64, (u32, Vec<String>)> {
        let mut all = vec![ComputeBudgetInstruction::set_compute_unit_limit(1_400_000)];
        all.extend(ixs);
        let payer = signers[0].pubkey();
        let tx = Transaction::new_signed_with_payer(&all, Some(&payer), signers, self.svm.latest_blockhash());
        let r = self.svm.send_transaction(tx);
        self.svm.expire_blockhash();
        match r {
            Ok(m) => Ok(m.compute_units_consumed),
            Err(e) => {
                let code = match e.err {
                    TransactionError::InstructionError(_, InstructionError::Custom(c)) => c,
                    _ => u32::MAX,
                };
                Err((code, e.meta.logs))
            }
        }
    }

    fn ok(&mut self, ixs: Vec<Instruction>, signers: &[&Keypair]) -> u64 {
        self.send(ixs, signers).unwrap_or_else(|(c, logs)| panic!("tx failed (code {c}):\n{logs:#?}"))
    }

    fn fails_with(&mut self, ixs: Vec<Instruction>, signers: &[&Keypair], code: u32) {
        match self.send(ixs, signers) {
            Ok(_) => panic!("expected error {code}, tx succeeded"),
            Err((c, logs)) => assert_eq!(c, code, "wrong error; logs:\n{logs:#?}"),
        }
    }

    fn now(&self) -> i64 {
        self.svm.get_sysvar::<Clock>().unix_timestamp
    }

    fn set_time(&mut self, t: i64) {
        let mut c: Clock = self.svm.get_sysvar();
        c.unix_timestamp = t;
        c.slot += 10;
        self.svm.set_sysvar(&c);
    }

    /// Write a PriceUpdateV2-shaped account (Full verification), in the test's expo.
    fn set_price(&mut self, price: i64, conf: u64, publish_time: i64) {
        let mut d = vec![0x22, 0xf1, 0x23, 0x63, 0x9d, 0x7e, 0xf4, 0xcd];
        d.extend([0u8; 32]); // write authority
        d.push(1); // VerificationLevel::Full
        d.extend(FEED);
        d.extend(price.to_le_bytes());
        d.extend(conf.to_le_bytes());
        d.extend(self.o.expo.to_le_bytes());
        d.extend(publish_time.to_le_bytes());
        d.extend((publish_time - 1).to_le_bytes());
        d.extend(price.to_le_bytes());
        d.extend(conf.to_le_bytes());
        d.extend(0u64.to_le_bytes());
        self.svm
            .set_account(self.price, Account { lamports: SOL, data: d, owner: proven_vault::pyth::PYTH_RECEIVER, executable: false, rent_epoch: 0 })
            .unwrap();
    }
    /// The default price with a tight confidence, published at `t`.
    fn price_at(&mut self, t: i64) {
        let p = self.o.price;
        self.set_price(p, (p / 10_000) as u64, t);
    }

    fn token_balance(&self, a: &Pubkey) -> u64 {
        spl_token::state::Account::unpack(&self.svm.get_account(a).unwrap().data).unwrap().amount
    }
    fn supply(&self) -> u64 {
        spl_token::state::Mint::unpack(&self.svm.get_account(&self.share_mint).unwrap().data).unwrap().supply
    }

    fn vault_state(&self) -> Vault {
        Vault::try_deserialize(&mut &self.svm.get_account(&self.vault).unwrap().data[..]).unwrap()
    }

    fn epoch_pda(&self, i: u64) -> Pubkey {
        pda(&[b"epoch", self.vault.as_ref(), &i.to_le_bytes()], &VLT)
    }
    fn job_pda(&self, i: u64) -> Pubkey {
        pda(&[b"job", self.vault.as_ref(), &i.to_le_bytes()], &REG)
    }
    fn prover_pda(&self, auth: &Pubkey) -> Pubkey {
        pda(&[b"prover", auth.as_ref()], &REG)
    }

    fn epoch(&self, i: u64) -> Epoch {
        Epoch::try_deserialize(&mut &self.svm.get_account(&self.epoch_pda(i)).unwrap().data[..]).unwrap()
    }
    fn job(&self, i: u64) -> Job {
        let d = self.svm.get_account(&self.job_pda(i)).unwrap().data;
        bytemuck::pod_read_unaligned::<Job>(&d[8..8 + std::mem::size_of::<Job>()])
    }
    fn prover_state(&self, auth: &Pubkey) -> proof_registry::Prover {
        proof_registry::Prover::try_deserialize(&mut &self.svm.get_account(&self.prover_pda(auth)).unwrap().data[..]).unwrap()
    }
    fn mint_auth(&self) -> Pubkey {
        pda(&[b"mint_auth", self.vault.as_ref()], &VLT)
    }

    // ----- instructions -----

    fn ix_snapshot(&self, index: u64) -> Instruction {
        let v = self.vault_state();
        fp_agent::ix::snapshot(&self.keeper.pubkey(), &self.vault, &v, &self.price, index)
    }

    fn ix_attest(&self, prover: &Pubkey, index: u64, reply: Vec<u32>) -> Instruction {
        Instruction {
            program_id: REG,
            accounts: proof_registry::accounts::Attest {
                authority: *prover,
                config: pda(&[b"config"], &REG),
                prover: self.prover_pda(prover),
                model: self.model,
                job: self.job_pda(index),
            }
            .to_account_metas(None),
            data: proof_registry::instruction::Attest { reply, proof_sha256: [9; 32], proof_uri: [b'a'; 64] }.data(),
        }
    }

    fn ix_finalize(&self, index: u64) -> Instruction {
        fp_agent::ix::finalize(&self.job_pda(index), &self.prover.pubkey())
    }

    fn ix_settle(&self, index: u64) -> Instruction {
        let v = self.vault_state();
        fp_agent::ix::settle(&self.vault, &v, index, &self.epoch(index).template)
    }

    fn ix_deposit(&self, amount: u64) -> Instruction {
        Instruction {
            program_id: VLT,
            accounts: proven_vault::accounts::Deposit {
                user: self.user.pubkey(),
                vault: self.vault,
                dead_shares: self.dead_shares,
                price_update: self.price,
                usdc_vault: self.usdc_vault,
                base_vault: self.base_vault,
                share_mint: self.share_mint,
                mint_auth: self.mint_auth(),
                creator_fees: self.creator_fees,
                protocol_fees: self.protocol_fees,
                user_usdc: self.user_usdc,
                user_shares: self.user_shares,
                token_program: spl_token::ID,
            }
            .to_account_metas(None),
            data: proven_vault::instruction::Deposit { amount }.data(),
        }
    }

    fn ix_withdraw(&self, shares: u64) -> Instruction {
        Instruction {
            program_id: VLT,
            accounts: proven_vault::accounts::Withdraw {
                user: self.user.pubkey(),
                vault: self.vault,
                usdc_vault: self.usdc_vault,
                base_vault: self.base_vault,
                share_mint: self.share_mint,
                mint_auth: self.mint_auth(),
                creator_fees: self.creator_fees,
                protocol_fees: self.protocol_fees,
                user_shares: self.user_shares,
                user_usdc: self.user_usdc,
                user_base: self.user_base,
                token_program: spl_token::ID,
            }
            .to_account_metas(None),
            data: proven_vault::instruction::Withdraw { shares }.data(),
        }
    }

    /// Vault `execute` with a mock-Jupiter BuyBase route (vault USDC → pool, pool base → vault).
    fn ix_execute_buy(&self, index: u64, amount_in: u64, amount_out: u64, mode: u8) -> Instruction {
        let mut accounts = proven_vault::accounts::Execute {
            keeper: self.keeper.pubkey(),
            vault: self.vault,
            epoch: self.epoch_pda(index),
            price_update: self.price,
            usdc_vault: self.usdc_vault,
            base_vault: self.base_vault,
            share_mint: self.share_mint,
            jupiter_program: proven_vault::JUPITER_V6,
            token_program: spl_token::ID,
        }
        .to_account_metas(None);
        // Remaining accounts = the route's accounts, in mock_jupiter::Swap order.
        accounts.extend([
            AccountMeta::new_readonly(self.vault, false), // vault_authority (the program signs for it)
            AccountMeta::new(self.usdc_vault, false),
            AccountMeta::new(self.base_vault, false),
            AccountMeta::new(self.pool_usdc, false),
            AccountMeta::new(self.pool_base, false),
            AccountMeta::new_readonly(self.pool_auth.pubkey(), true),
            AccountMeta::new_readonly(spl_token::ID, false),
        ]);
        let route_data = mock_jupiter::instruction::Swap { amount_in, amount_out, mode }.data();
        Instruction { program_id: VLT, accounts, data: proven_vault::instruction::Execute { route_data }.data() }
    }

    /// `execute` when the vault is already at its target: no route, the epoch just closes.
    fn execute_noop(&mut self, index: u64) {
        let now = self.now();
        self.price_at(now);
        let v = self.vault_state();
        let k = self.keeper.insecure_clone();
        let ix = fp_agent::ix::execute(&k.pubkey(), &self.vault, &v, index, &self.price, &proven_vault::JUPITER_V6, vec![], vec![]);
        self.ok(vec![ix], &[&k]);
        assert_eq!(self.epoch(index).state, epoch_state::EXECUTED);
    }

    /// Attest `pct` + EOT, pass the challenge window, finalize and settle.
    fn prove_and_settle(&mut self, index: u64, pct: u64) {
        let mut reply = answer_tokens(pct);
        reply.push(EOT);
        let p = self.prover.insecure_clone();
        self.ok(vec![self.ix_attest(&p.pubkey(), index, reply)], &[&p]);
        let t = self.now();
        self.set_time(t + 3_601);
        let k = self.keeper.insecure_clone();
        self.ok(vec![self.ix_finalize(index)], &[&k]);
        self.ok(vec![self.ix_settle(index)], &[&k]);
    }
}

fn create_mint(h: &mut H, decimals: u8) -> Pubkey {
    let mint = Keypair::new();
    let rent = h.svm.minimum_balance_for_rent_exemption(spl_token::state::Mint::LEN);
    let ixs = vec![
        system_instruction::create_account(&h.admin.pubkey(), &mint.pubkey(), rent, spl_token::state::Mint::LEN as u64, &spl_token::ID),
        spl_token::instruction::initialize_mint(&spl_token::ID, &mint.pubkey(), &h.admin.pubkey(), None, decimals).unwrap(),
    ];
    let admin = h.admin.insecure_clone();
    h.ok(ixs, &[&admin, &mint]);
    mint.pubkey()
}

fn create_ata(h: &mut H, owner: &Pubkey, mint: &Pubkey) -> Pubkey {
    let admin = h.admin.insecure_clone();
    h.ok(vec![create_associated_token_account(&admin.pubkey(), owner, mint, &spl_token::ID)], &[&admin]);
    get_associated_token_address(owner, mint)
}

fn mint_to(h: &mut H, mint: &Pubkey, to: &Pubkey, amount: u64) {
    let admin = h.admin.insecure_clone();
    h.ok(vec![spl_token::instruction::mint_to(&spl_token::ID, mint, to, &admin.pubkey(), &[], amount).unwrap()], &[&admin]);
}

fn protocol_params(h: &H) -> ProtocolParams {
    ProtocolParams {
        treasury: h.treasury.pubkey(),
        prover: h.prover.pubkey(),
        job_fee_lamports: FEE,
        mgmt_bps: h.o.protocol_mgmt_bps,
        perf_cut_bps: h.o.perf_cut_bps,
        max_creator_mgmt_bps: 300,
        max_creator_perf_bps: 3_000,
        max_slippage_bps: 300,
        min_epoch_secs: 600,
    }
}

fn setup() -> H {
    setup_with(Opts::default())
}

/// Everything up to a funded vault: registry config, committee, model, bonded prover, protocol,
/// shared digit table, a creator's vault with a frozen template, 1,000 USDC deposited, and a pool
/// for the mock swap.
fn setup_with(o: Opts) -> H {
    let mut svm = LiteSVM::new();
    svm.add_program(REG, &so("proof_registry"));
    svm.add_program(VLT, &so("proven_vault"));
    svm.add_program(proven_vault::JUPITER_V6, &so("mock_jupiter"));

    // Native mint (wSOL), so the SOL tests use the real mint id.
    let mut mint = vec![0u8; spl_token::state::Mint::LEN];
    spl_token::state::Mint { mint_authority: COption::None, supply: 0, decimals: 9, is_initialized: true, freeze_authority: COption::None }
        .pack_into_slice(&mut mint);
    svm.set_account(spl_token::native_mint::ID, Account { lamports: SOL, data: mint, owner: spl_token::ID, executable: false, rent_epoch: 0 })
        .unwrap();

    let mut h = H {
        svm,
        o: o.clone(),
        admin: Keypair::new(),
        treasury: Keypair::new(),
        creator: Keypair::new(),
        prover: Keypair::new(),
        other_prover: Keypair::new(),
        keeper: Keypair::new(),
        user: Keypair::new(),
        challenger: Keypair::new(),
        members: [Keypair::new(), Keypair::new(), Keypair::new()],
        pool_auth: Keypair::new(),
        usdc_mint: Pubkey::default(),
        base_mint: Pubkey::default(),
        price: Pubkey::new_unique(),
        model: Pubkey::default(),
        digits: Pubkey::default(),
        vault: Pubkey::default(),
        share_mint: Pubkey::default(),
        dead_shares: Pubkey::default(),
        usdc_vault: Pubkey::default(),
        base_vault: Pubkey::default(),
        creator_fees: Pubkey::default(),
        protocol_fees: Pubkey::default(),
        template: Pubkey::default(),
        user_usdc: Pubkey::default(),
        user_shares: Pubkey::default(),
        user_base: Pubkey::default(),
        pool_usdc: Pubkey::default(),
        pool_base: Pubkey::default(),
    };
    for k in [&h.admin, &h.creator, &h.prover, &h.other_prover, &h.keeper, &h.user, &h.challenger, &h.pool_auth, &h.members[0], &h.members[1], &h.members[2]] {
        h.svm.airdrop(&k.pubkey(), 1_000 * SOL).unwrap();
    }
    h.set_time(T0);
    let admin = h.admin.insecure_clone();
    let config = pda(&[b"config"], &REG);

    // --- registry ---
    h.ok(
        vec![Instruction {
            program_id: REG,
            accounts: proof_registry::accounts::InitConfig { admin: admin.pubkey(), config, system_program: system_program::ID }.to_account_metas(None),
            data: proof_registry::instruction::InitConfig {
                p: proof_registry::ConfigParams { challenge_secs: 3_600, unbond_secs: DAY as u32, min_bond: SOL, challenge_bond: SOL / 2, slash_bps: 5_000, dispute_secs: 7_200 },
            }
            .data(),
        }],
        &[&admin],
    );
    h.ok(
        vec![Instruction {
            program_id: REG,
            accounts: proof_registry::accounts::AdminOnly { admin: admin.pubkey(), config }.to_account_metas(None),
            data: proof_registry::instruction::SetCommittee { members: h.members.iter().map(|k| k.pubkey()).collect(), threshold: 2 }.data(),
        }],
        &[&admin],
    );
    let mut cid = [0u8; 32];
    for i in 0..32 {
        cid[i] = u8::from_str_radix(&COMMITMENT[i * 2..i * 2 + 2], 16).unwrap();
    }
    h.model = pda(&[b"model", &cid], &REG);
    let mut version = [0u8; 16];
    version[..6].copy_from_slice(b"0.16.0");
    h.ok(
        vec![Instruction {
            program_id: REG,
            accounts: proof_registry::accounts::RegisterModel { admin: admin.pubkey(), config, model: h.model, system_program: system_program::ID }
                .to_account_metas(None),
            data: proof_registry::instruction::RegisterModel {
                a: proof_registry::ModelArgs {
                    commitment_id: cid,
                    config_hash: [1; 32],
                    ivk_key_hash: [2; 32],
                    weights_manifest_hash: [3; 32],
                    flashprove_version: version,
                    window: 1024,
                    policy: proof_registry::POLICY_EXACT,
                    end_tokens: [EOT, 0, 0, 0],
                    files_uri: [b'f'; 64],
                },
            }
            .data(),
        }],
        &[&admin],
    );
    for p in [h.prover.insecure_clone(), h.other_prover.insecure_clone()] {
        let prover_pda = h.prover_pda(&p.pubkey());
        h.ok(
            vec![Instruction {
                program_id: REG,
                accounts: proof_registry::accounts::RegisterProver { authority: p.pubkey(), config, prover: prover_pda, system_program: system_program::ID }
                    .to_account_metas(None),
                data: proof_registry::instruction::RegisterProver { bond: 10 * SOL }.data(),
            }],
            &[&p],
        );
    }

    // --- protocol + shared digit table ---
    h.usdc_mint = create_mint(&mut h, 6);
    h.base_mint = if o.base_decimals == 9 { spl_token::native_mint::ID } else { create_mint(&mut h, o.base_decimals) };
    let protocol = pda(&[b"protocol"], &VLT);
    h.digits = pda(&[b"digits", h.model.as_ref()], &VLT);
    h.ok(
        vec![Instruction {
            program_id: VLT,
            accounts: proven_vault::accounts::InitProtocol { admin: admin.pubkey(), protocol, usdc_mint: h.usdc_mint, model: h.model, system_program: system_program::ID }
                .to_account_metas(None),
            data: proven_vault::instruction::InitProtocol { p: protocol_params(&h) }.data(),
        }],
        &[&admin],
    );
    h.ok(
        vec![Instruction {
            program_id: VLT,
            accounts: proven_vault::accounts::CreateDigits { admin: admin.pubkey(), protocol, model: h.model, digits: h.digits, system_program: system_program::ID }
                .to_account_metas(None),
            data: proven_vault::instruction::CreateDigits {}.data(),
        }],
        &[&admin],
    );
    let edit_digits = |h: &H| proven_vault::accounts::EditDigits { admin: h.admin.pubkey(), protocol, digits: h.digits }.to_account_metas(None);
    for (i, chunk) in digits().chunks(250).enumerate() {
        let data = proven_vault::instruction::WriteDigits { offset: (i * 250) as u16, tokens: chunk.to_vec(), dot_token: DOT }.data();
        let e = edit_digits(&h);
        h.ok(vec![Instruction { program_id: VLT, accounts: e, data }], &[&admin]);
    }
    let e = edit_digits(&h);
    h.ok(vec![Instruction { program_id: VLT, accounts: e, data: proven_vault::instruction::FreezeDigits {}.data() }], &[&admin]);

    // A second committed model (say, a fine-tune), with its own digit table: the vault picks it.
    if o.second_model {
        let cid = [7u8; 32];
        let model_b = pda(&[b"model", &cid], &REG);
        let mut version = [0u8; 16];
        version[..6].copy_from_slice(b"0.16.0");
        h.ok(
            vec![Instruction {
                program_id: REG,
                accounts: proof_registry::accounts::RegisterModel { admin: admin.pubkey(), config, model: model_b, system_program: system_program::ID }
                    .to_account_metas(None),
                data: proof_registry::instruction::RegisterModel {
                    a: proof_registry::ModelArgs {
                        commitment_id: cid,
                        config_hash: [4; 32],
                        ivk_key_hash: [5; 32],
                        weights_manifest_hash: [6; 32],
                        flashprove_version: version,
                        window: 1024,
                        policy: proof_registry::POLICY_EXACT,
                        end_tokens: [EOT, 0, 0, 0],
                        files_uri: [b'g'; 64],
                    },
                }
                .data(),
            }],
            &[&admin],
        );
        h.model = model_b;
        h.digits = pda(&[b"digits", model_b.as_ref()], &VLT);
        h.ok(
            vec![Instruction {
                program_id: VLT,
                accounts: proven_vault::accounts::CreateDigits { admin: admin.pubkey(), protocol, model: h.model, digits: h.digits, system_program: system_program::ID }
                    .to_account_metas(None),
                data: proven_vault::instruction::CreateDigits {}.data(),
            }],
            &[&admin],
        );
        for (i, chunk) in digits().chunks(250).enumerate() {
            let data = proven_vault::instruction::WriteDigits { offset: (i * 250) as u16, tokens: chunk.to_vec(), dot_token: DOT }.data();
            let e = edit_digits(&h);
            h.ok(vec![Instruction { program_id: VLT, accounts: e, data }], &[&admin]);
        }
        let e = edit_digits(&h);
        h.ok(vec![Instruction { program_id: VLT, accounts: e, data: proven_vault::instruction::FreezeDigits {}.data() }], &[&admin]);
    }

    // --- a creator's vault ---
    let creator = h.creator.insecure_clone();
    let vault_id = 1u64;
    h.vault = pda(&[b"vault", creator.pubkey().as_ref(), &vault_id.to_le_bytes()], &VLT);
    h.share_mint = pda(&[b"shares", h.vault.as_ref()], &VLT);
    h.dead_shares = pda(&[b"dead", h.vault.as_ref()], &VLT);
    h.usdc_vault = pda(&[b"usdc", h.vault.as_ref()], &VLT);
    h.base_vault = pda(&[b"base", h.vault.as_ref()], &VLT);
    h.creator_fees = pda(&[b"creator_fees", h.vault.as_ref()], &VLT);
    h.protocol_fees = pda(&[b"protocol_fees", h.vault.as_ref()], &VLT);
    let mut name = [0u8; 32];
    name[..10].copy_from_slice(b"Test vault");
    let params = VaultParams {
        name,
        pyth_feed_id: FEED,
        epoch_secs: DAY as u32,
        snapshot_window_secs: 20,
        attest_secs: 1_800,
        execute_secs: 3_600,
        timelock_secs: 2 * DAY as u32,
        max_price_age_secs: 60,
        max_move_bps: 2_000,
        max_slippage_bps: 100,
        max_conf_bps: 100,
        price_decimals: o.price_decimals,
        price_step: o.price_step,
        min_trade_micro: USDC,
        min_first_deposit: 10 * USDC,
        max_nav_micro: o.max_nav_micro,
        creator_mgmt_bps: o.creator_mgmt_bps,
        creator_perf_bps: o.creator_perf_bps,
    };
    let init_vault = |h: &H, p: VaultParams| Instruction {
        program_id: VLT,
        accounts: proven_vault::accounts::InitVault {
            creator: h.creator.pubkey(),
            protocol,
            vault: h.vault,
            model: h.model,
            digits: h.digits,
            usdc_mint: h.usdc_mint,
            base_mint: h.base_mint,
            mint_auth: h.mint_auth(),
            share_mint: h.share_mint,
            dead_auth: pda(&[b"dead_auth", h.vault.as_ref()], &VLT),
            dead_shares: h.dead_shares,
            usdc_vault: h.usdc_vault,
            base_vault: h.base_vault,
            creator_fees: h.creator_fees,
            treasury: h.treasury.pubkey(),
            protocol_fees: h.protocol_fees,
            token_program: spl_token::ID,
            system_program: system_program::ID,
            rent: solana_sdk::sysvar::rent::ID,
        }
        .to_account_metas(None),
        data: proven_vault::instruction::InitVault { vault_id, p }.data(),
    };
    // Fees above the protocol's caps are refused.
    let greedy = VaultParams { creator_perf_bps: 3_001, ..params.clone() };
    let ix = init_vault(&h, greedy);
    h.fails_with(vec![ix], &[&creator], vault_err(proven_vault::VaultError::FeeTooHigh));
    let ix = init_vault(&h, params);
    h.ok(vec![ix], &[&creator]);

    // --- template ---
    let ver = 1u16;
    h.template = pda(&[b"template", h.vault.as_ref(), &ver.to_le_bytes()], &VLT);
    let edit = |h: &H| proven_vault::accounts::EditTemplate { creator: h.creator.pubkey(), vault: h.vault, template: h.template }.to_account_metas(None);
    h.ok(
        vec![Instruction {
            program_id: VLT,
            accounts: proven_vault::accounts::CreateTemplate { creator: creator.pubkey(), vault: h.vault, template: h.template, system_program: system_program::ID }
                .to_account_metas(None),
            data: proven_vault::instruction::CreateTemplate { version: ver }.data(),
        }],
        &[&creator],
    );
    let len = o.tpl.len() as u16;
    for (i, chunk) in o.tpl.chunks(200).enumerate() {
        let e = edit(&h);
        let data = proven_vault::instruction::WriteTemplate { offset: (i * 200) as u16, tokens: chunk.to_vec(), len, max_reply: 4 }.data();
        h.ok(vec![Instruction { program_id: VLT, accounts: e, data }], &[&creator]);
    }
    let answers = [0u64, 20, 40, 60, 80, 100].iter().map(|&p| AnswerArg { tokens: answer_tokens(p), target_pct: p as u8 }).collect();
    let e = edit(&h);
    h.ok(vec![Instruction { program_id: VLT, accounts: e, data: proven_vault::instruction::SetAnswers { answers }.data() }], &[&creator]);
    let e = edit(&h);
    h.ok(vec![Instruction { program_id: VLT, accounts: e, data: proven_vault::instruction::FreezeTemplate {}.data() }], &[&creator]);
    assert_eq!(h.vault_state().template, h.template, "first frozen template becomes active");

    // --- user deposits 1,000 USDC ---
    let user = h.user.pubkey();
    let (usdc_mint, share_mint, base_mint) = (h.usdc_mint, h.share_mint, h.base_mint);
    h.user_usdc = create_ata(&mut h, &user, &usdc_mint);
    h.user_shares = create_ata(&mut h, &user, &share_mint);
    h.user_base = create_ata(&mut h, &user, &base_mint);
    let uu = h.user_usdc;
    mint_to(&mut h, &usdc_mint, &uu, 2_000 * USDC);
    let now = h.now();
    h.price_at(now);
    let u = h.user.insecure_clone();
    h.fails_with(vec![h.ix_deposit(5 * USDC)], &[&u], vault_err(proven_vault::VaultError::FirstDepositTooSmall));
    h.ok(vec![h.ix_deposit(1_000 * USDC)], &[&u]);
    // First deposit: 1 share-unit per USDC unit, DEAD_SHARES of it locked forever.
    assert_eq!(h.token_balance(&h.user_shares), 1_000 * USDC - proven_vault::state::DEAD_SHARES);
    assert_eq!(h.token_balance(&h.dead_shares), proven_vault::state::DEAD_SHARES);

    // --- pool for the mock swap ---
    let pool = h.pool_auth.pubkey();
    h.pool_usdc = create_ata(&mut h, &pool, &usdc_mint);
    h.pool_base = create_ata(&mut h, &pool, &base_mint);
    let pb = h.pool_base;
    if base_mint == spl_token::native_mint::ID {
        h.ok(vec![system_instruction::transfer(&admin.pubkey(), &pb, 50 * SOL), spl_token::instruction::sync_native(&spl_token::ID, &pb).unwrap()], &[&admin]);
    } else {
        mint_to(&mut h, &base_mint, &pb, u64::MAX / 4);
    }
    h
}

/// Snapshot epoch 1 at a valid time with the default price.
fn snapshot_epoch1(h: &mut H) -> u64 {
    let start = T0 + DAY;
    h.set_time(start + 5);
    h.price_at(start + 3);
    let k = h.keeper.insecure_clone();
    h.ok(vec![h.ix_snapshot(1)], &[&k])
}

/// The prompt values the program should have used for a vault that is all USDC.
fn values(price: u64, nav_usd: u64, epoch: u64) -> render::SnapshotValues {
    render::SnapshotValues { price, price_decimals: 2, base_pct: 0, usdc_pct: 100, nav_usd, epoch_index: epoch, last_target: 0, ..Default::default() }
}

// ---------------- tests ----------------

/// Happy path: snapshot → attest → finalize → settle → execute (with three bad routes rejected
/// first) → in-kind withdrawal.
#[test]
fn full_epoch() {
    let mut h = setup();
    let cu_snapshot = snapshot_epoch1(&mut h);

    // The prompt the program rendered on-chain equals the off-chain rendering of the same snapshot.
    let job = h.job(1);
    let prompt = job.prompt[..job.prompt_len as usize].to_vec();
    let expected = render::render_prompt(&template_tokens(), &values(18_750, 1_000, 1), &digits(), DOT).unwrap();
    assert_eq!(prompt, expected, "on-chain prompt != off-chain prompt");
    assert_eq!(job.status, status::POSTED);
    assert_eq!(job.requester, h.vault);
    assert_eq!(job.assigned_prover, h.prover.pubkey());

    // Prover attests "100" + <eot>. The stored request hash is sha256 of FlashProve's request file.
    let mut reply = answer_tokens(100);
    reply.push(EOT);
    let p = h.prover.insecure_clone();
    let cu_attest = h.ok(vec![h.ix_attest(&p.pubkey(), 1, reply.clone())], &[&p]);
    let job = h.job(1);
    let want: [u8; 32] = Sha256::digest(fp_core::request_bytes(&prompt, &reply, &[EOT]).unwrap()).into();
    assert_eq!(job.request_hash, want, "request hash != sha256(request file)");
    assert_eq!(job.status, status::ATTESTED);

    // Not final yet.
    let k = h.keeper.insecure_clone();
    h.fails_with(vec![h.ix_settle(1)], &[&k], vault_err(proven_vault::VaultError::JobNotDone));
    h.fails_with(vec![h.ix_finalize(1)], &[&k], reg_err(proof_registry::RegistryError::TooEarly));

    // Window passes with no challenge → final → settle to 100%.
    let t = h.now();
    h.set_time(t + 3_601);
    let prover_before = h.svm.get_balance(&p.pubkey()).unwrap();
    h.ok(vec![h.ix_finalize(1)], &[&k]);
    assert_eq!(h.svm.get_balance(&p.pubkey()).unwrap() - prover_before, FEE, "prover is paid the escrowed fee");
    h.ok(vec![h.ix_settle(1)], &[&k]);
    let e = h.epoch(1);
    assert_eq!((e.state, e.target_pct), (epoch_state::SETTLED, 100));
    assert_eq!((e.proof_sha256, e.proof_uri), ([9; 32], [b'a'; 64]), "the epoch keeps the proof it was settled on");
    assert_eq!(h.vault_state().last_target, 100);

    // Trade plan at a fresh $187.42: 0% → 20% (max move), buy $200 of SOL.
    let now = h.now();
    h.price_at(now);
    let plan = math::plan_trade(1_000 * USDC, 0, 9, PX_PICO, 100, 2_000, 100, USDC).unwrap();
    assert_eq!(plan.max_in, 200 * USDC);
    let fair = math::base_for_usd(plan.max_in, 9, PX_PICO);
    let pa = h.pool_auth.insecure_clone();

    // 2% short → Slippage. Spending 1 more than allowed → TradeTooBig. Taking the vault's account → RouteTampered.
    h.fails_with(vec![h.ix_execute_buy(1, plan.max_in, fair * 98 / 100, 0)], &[&k, &pa], vault_err(proven_vault::VaultError::Slippage));
    h.fails_with(vec![h.ix_execute_buy(1, plan.max_in + 1, fair, 0)], &[&k, &pa], vault_err(proven_vault::VaultError::TradeTooBig));
    h.fails_with(vec![h.ix_execute_buy(1, plan.max_in, fair, 1)], &[&k, &pa], vault_err(proven_vault::VaultError::RouteTampered));

    // Honest route, 0.5% worse than oracle → accepted.
    let out = fair * 995 / 1000;
    let cu_execute = h.ok(vec![h.ix_execute_buy(1, plan.max_in, out, 0)], &[&k, &pa]);
    assert_eq!(h.token_balance(&h.usdc_vault), 800 * USDC);
    assert_eq!(h.token_balance(&h.base_vault), out);
    let e = h.epoch(1);
    assert_eq!((e.state, e.spent, e.received), (epoch_state::EXECUTED, 200 * USDC, out));
    assert!(!h.vault_state().epoch_open);

    // In-kind withdrawal of half the shares (no fees in this vault).
    let u = h.user.insecure_clone();
    h.ok(vec![h.ix_withdraw(500 * USDC)], &[&u]);
    assert_eq!(h.token_balance(&h.user_usdc), 1_000 * USDC + 400 * USDC); // 1,000 never deposited + 400 back
    assert_eq!(h.token_balance(&h.user_base), out / 2);

    println!("compute units: snapshot {cu_snapshot}, attest {cu_attest}, execute {cu_execute}");
}

/// Guards and the dispute path: snapshot grinding, deposits during an open epoch, wrong prover,
/// bad reply, challenge → committee rejects → prover slashed → epoch voided.
#[test]
fn guards_and_dispute() {
    let mut h = setup();
    let k = h.keeper.insecure_clone();
    let start = T0 + DAY;
    h.set_time(start + 30);

    // Oracle update outside [start, start+20] → refused. Old or future epoch index → refused.
    h.set_price(PX, 1_000_000, start + 25);
    h.fails_with(vec![h.ix_snapshot(1)], &[&k], vault_err(proven_vault::VaultError::PriceOutsideWindow));
    h.set_price(PX, 1_000_000, start + 3);
    h.fails_with(vec![h.ix_snapshot(0)], &[&k], vault_err(proven_vault::VaultError::BadEpoch));
    h.fails_with(vec![h.ix_snapshot(2)], &[&k], vault_err(proven_vault::VaultError::BadEpoch));
    // Wide confidence → refused.
    h.set_price(PX, 500_000_000, start + 3);
    h.fails_with(vec![h.ix_snapshot(1)], &[&k], vault_err(proven_vault::VaultError::OracleConfidence));
    h.set_price(PX, 1_000_000, start + 3);
    h.ok(vec![h.ix_snapshot(1)], &[&k]);

    // Deposits are closed while the epoch is open.
    let now = h.now();
    h.price_at(now);
    let u = h.user.insecure_clone();
    h.fails_with(vec![h.ix_deposit(USDC)], &[&u], vault_err(proven_vault::VaultError::EpochOpen));

    // Only the assigned prover may attest, and the reply must end with an end token.
    let mut reply = answer_tokens(100);
    let op = h.other_prover.insecure_clone();
    let p = h.prover.insecure_clone();
    h.fails_with(vec![h.ix_attest(&op.pubkey(), 1, { let mut r = reply.clone(); r.push(EOT); r })], &[&op], reg_err(proof_registry::RegistryError::NotAssigned));
    h.fails_with(vec![h.ix_attest(&p.pubkey(), 1, reply.clone())], &[&p], reg_err(proof_registry::RegistryError::BadReply));
    reply.push(EOT);
    h.ok(vec![h.ix_attest(&p.pubkey(), 1, reply)], &[&p]);

    // Challenge inside the window.
    let ch = h.challenger.insecure_clone();
    let job = h.job_pda(1);
    let challenge = pda(&[b"challenge", job.as_ref()], &REG);
    let config = pda(&[b"config"], &REG);
    h.ok(
        vec![Instruction {
            program_id: REG,
            accounts: proof_registry::accounts::OpenChallenge { challenger: ch.pubkey(), config, job, challenge, system_program: system_program::ID }
                .to_account_metas(None),
            data: proof_registry::instruction::Challenge {}.data(),
        }],
        &[&ch],
    );
    assert_eq!(h.job(1).status, status::CHALLENGED);

    let vote = |h: &H, m: &Keypair, valid: bool| fp_agent::ix::vote(&m.pubkey(), &job, &h.prover.pubkey(), &h.challenger.pubkey(), &h.keeper.pubkey(), valid);

    let bond_before = h.prover_state(&p.pubkey()).bond;
    let ch_before = h.svm.get_balance(&ch.pubkey()).unwrap();

    // A non-member can't vote; a member can't vote twice; one "invalid" vote isn't enough.
    let outsider = h.keeper.insecure_clone();
    h.fails_with(vec![vote(&h, &outsider, false)], &[&outsider], reg_err(proof_registry::RegistryError::NotCommittee));
    let m0 = h.members[0].insecure_clone();
    let m1 = h.members[1].insecure_clone();
    h.ok(vec![vote(&h, &m0, false)], &[&m0]);
    h.fails_with(vec![vote(&h, &m0, false)], &[&m0], reg_err(proof_registry::RegistryError::AlreadyVoted));
    h.fails_with(vec![h.ix_settle(1)], &[&k], vault_err(proven_vault::VaultError::JobNotDone));

    // Second "invalid" vote reaches the threshold: rejected, prover slashed 50% to the challenger.
    let keeper_before = h.svm.get_balance(&k.pubkey()).unwrap(); // keeper paid the fee at snapshot
    h.ok(vec![vote(&h, &m1, false)], &[&m1]);
    assert_eq!(h.job(1).status, status::REJECTED);
    let ps = h.prover_state(&p.pubkey());
    assert_eq!(ps.bond, bond_before / 2);
    assert_eq!(ps.open_jobs, 0);
    let gained = h.svm.get_balance(&ch.pubkey()).unwrap() - ch_before;
    assert_eq!(gained, bond_before / 2 + SOL / 2, "challenger gets the slash plus their bond back");
    assert_eq!(h.svm.get_balance(&k.pubkey()).unwrap() - keeper_before, FEE, "fee refunded to whoever paid it");

    // The vault holds (voids the epoch), and deposits reopen.
    h.ok(vec![h.ix_settle(1)], &[&k]);
    assert_eq!(h.epoch(1).state, epoch_state::VOIDED);
    assert!(!h.vault_state().epoch_open);
    let now = h.now();
    h.price_at(now);
    h.ok(vec![h.ix_deposit(USDC)], &[&u]);
}

/// Opening proving (protocol prover = any) applies to existing vaults at their next snapshot:
/// another bonded prover may then answer.
#[test]
fn open_proving() {
    let mut h = setup();
    let admin = h.admin.insecure_clone();
    let mut p = protocol_params(&h);
    p.prover = Pubkey::default();
    let ix = Instruction {
        program_id: VLT,
        accounts: proven_vault::accounts::AdminProtocol { admin: admin.pubkey(), protocol: pda(&[b"protocol"], &VLT) }.to_account_metas(None),
        data: proven_vault::instruction::UpdateProtocol { p, new_admin: admin.pubkey() }.data(),
    };
    h.ok(vec![ix], &[&admin]);
    snapshot_epoch1(&mut h);
    assert_eq!(h.job(1).assigned_prover, Pubkey::default(), "any bonded prover");
    let mut reply = answer_tokens(40);
    reply.push(EOT);
    let op = h.other_prover.insecure_clone();
    h.ok(vec![h.ix_attest(&op.pubkey(), 1, reply)], &[&op]);
    assert_eq!(h.job(1).prover, op.pubkey());
}

/// A reply the answer table doesn't know (here "50") is a HOLD, not a trade.
#[test]
fn unknown_answer_holds() {
    let mut h = setup();
    snapshot_epoch1(&mut h);
    h.prove_and_settle(1, 50);
    let e = h.epoch(1);
    assert_eq!((e.state, e.target_pct), (epoch_state::VOIDED, proven_vault::state::HOLD));
}

/// A realistic prompt: ~950 literal tokens plus slots, close to the 1,024-token window. Checks
/// that snapshot (fees + render + 4 KB CPI + job init) and attest (4,104-byte request + sha256)
/// stay within Solana's compute, heap and CPI limits.
#[test]
fn near_full_window() {
    let mut tpl: Vec<u32> = (3000..3920).collect();
    tpl.extend(template_tokens().into_iter().filter(|&t| t >= render::SLOT_MARK));
    let mut h = setup_with(Opts { tpl, protocol_mgmt_bps: 100, perf_cut_bps: 2_000, creator_mgmt_bps: 200, creator_perf_bps: 2_000, ..Default::default() });
    let cu_snapshot = snapshot_epoch1(&mut h);
    let job = h.job(1);
    assert!(job.prompt_len > 920, "prompt_len {}", job.prompt_len);

    let mut reply = answer_tokens(40);
    reply.push(EOT);
    let p = h.prover.insecure_clone();
    let cu_attest = h.ok(vec![h.ix_attest(&p.pubkey(), 1, reply.clone())], &[&p]);
    let prompt = job.prompt[..job.prompt_len as usize].to_vec();
    let want: [u8; 32] = Sha256::digest(fp_core::request_bytes(&prompt, &reply, &[EOT]).unwrap()).into();
    assert_eq!(h.job(1).request_hash, want);
    println!("near-full window: prompt {} tokens, compute units: snapshot {cu_snapshot}, attest {cu_attest}", job.prompt_len);
    assert!(cu_snapshot < 400_000, "snapshot must fit the keeper's 400k compute limit");
}

/// A challenge the committee never settles can be voided after `dispute_secs`: nobody is slashed,
/// the challenger's bond and the fee come back, the prover's bond is unlocked, the vault holds.
#[test]
fn dispute_timeout() {
    let mut h = setup();
    snapshot_epoch1(&mut h);
    let mut reply = answer_tokens(100);
    reply.push(EOT);
    let p = h.prover.insecure_clone();
    h.ok(vec![h.ix_attest(&p.pubkey(), 1, reply)], &[&p]);

    let ch = h.challenger.insecure_clone();
    let job = h.job_pda(1);
    h.ok(vec![fp_agent::ix::challenge(&ch.pubkey(), &job)], &[&ch]);
    let timeout = |h: &H| fp_agent::ix::timeout_challenge(&job, &h.prover.pubkey(), &h.challenger.pubkey(), &h.keeper.pubkey());
    let outsider = h.other_prover.insecure_clone();
    h.fails_with(vec![timeout(&h)], &[&outsider], reg_err(proof_registry::RegistryError::TooEarly));

    let t = h.now();
    h.set_time(t + 7_200);
    let (ch0, k0) = (h.svm.get_balance(&ch.pubkey()).unwrap(), h.svm.get_balance(&h.keeper.pubkey()).unwrap());
    let bond0 = h.prover_state(&p.pubkey()).bond;
    h.ok(vec![timeout(&h)], &[&outsider]);
    assert_eq!(h.job(1).status, status::VOIDED);
    assert_eq!(h.svm.get_balance(&ch.pubkey()).unwrap() - ch0, SOL / 2, "challenger bond back");
    assert_eq!(h.svm.get_balance(&h.keeper.pubkey()).unwrap() - k0, FEE, "fee back");
    let ps = h.prover_state(&p.pubkey());
    assert_eq!((ps.bond, ps.open_jobs), (bond0, 0), "no slash, job released");

    let k = h.keeper.insecure_clone();
    h.ok(vec![h.ix_settle(1)], &[&k]);
    assert_eq!(h.epoch(1).state, epoch_state::VOIDED);
}

/// Management fees accrue with time and split creator:protocol by their rates; the performance fee
/// is charged only on gains above the high-water mark, and the protocol takes its cut of it.
#[test]
fn fees_management_and_performance() {
    let mut h = setup_with(Opts { protocol_mgmt_bps: 100, perf_cut_bps: 2_000, creator_mgmt_bps: 200, creator_perf_bps: 2_000, ..Default::default() });
    let s0 = h.supply();
    assert_eq!(h.vault_state().hwm, math::NPS_SCALE, "first deposit sets the mark at $1 per share");

    // Epoch 1, one day after the deposit: 3%/yr for a day of management fee, nothing else.
    snapshot_epoch1(&mut h);
    let (c1, p1) = (h.token_balance(&h.creator_fees), h.token_balance(&h.protocol_fees));
    let mgmt = math::mgmt_fee_shares(s0, 300, DAY + 5);
    assert_eq!(c1 + p1, mgmt);
    assert_eq!(math::split(mgmt, 200, 100), (c1, p1), "creator 2/3, protocol 1/3");
    assert_eq!(h.epoch(1).fee_shares, mgmt);
    h.prove_and_settle(1, 0); // target 0%: already there, nothing to trade
    h.execute_noop(1);

    // A 10% gain (a donation stands in for trading profit), then epoch 2.
    let (usdc_mint, uv) = (h.usdc_mint, h.usdc_vault);
    mint_to(&mut h, &usdc_mint, &uv, 100 * USDC);
    let s1 = h.supply();
    let hwm1 = h.vault_state().hwm;
    let start = T0 + 2 * DAY;
    h.set_time(start + 5);
    h.price_at(start + 3);
    let k = h.keeper.insecure_clone();
    h.ok(vec![h.ix_snapshot(2)], &[&k]);
    let mgmt2 = math::mgmt_fee_shares(s1, 300, h.now() - (T0 + DAY + 5));
    let (perf, hwm2) = math::perf_fee_shares(1_100 * USDC, s1 + mgmt2, hwm1, 2_000);
    assert!(perf > 0);
    let cut = perf * 2_000 / 10_000;
    let (cm, pm) = math::split(mgmt2, 200, 100);
    assert_eq!(h.token_balance(&h.creator_fees) - c1, cm + perf - cut);
    assert_eq!(h.token_balance(&h.protocol_fees) - p1, pm + cut);
    assert_eq!(h.vault_state().hwm, hwm2);
    // Fee shares are worth about 20% of the ~$100 gain plus a day of management fee.
    let fee_value = (perf as u128 * 1_100 * USDC as u128 / h.supply() as u128) as u64;
    assert!((19 * USDC..21 * USDC).contains(&fee_value), "perf fee worth {fee_value}");

    // The creator's fee shares are ordinary shares: they can be withdrawn.
    assert!(h.token_balance(&h.creator_fees) > 0);
}

/// Deposits can't take NAV above the vault's cap.
#[test]
fn deposit_cap() {
    let mut h = setup_with(Opts { max_nav_micro: 1_500 * USDC, ..Default::default() });
    let u = h.user.insecure_clone();
    let now = h.now();
    h.price_at(now);
    h.fails_with(vec![h.ix_deposit(501 * USDC)], &[&u], vault_err(proven_vault::VaultError::CapReached));
    h.ok(vec![h.ix_deposit(500 * USDC)], &[&u]);
}

/// History slots: price N snapshots ago and the high/low over a window, rendered on-chain the same
/// way they are off-chain.
#[test]
fn history_slots() {
    let mut tpl = vec![2000, Slot::Price.token(), 2001, Slot::PriceAgo(1).token(), 2002, Slot::High(3).token(), 2003, Slot::Low(3).token()];
    tpl.extend([2004, Slot::LastTarget.token(), 2005, Slot::HourUtc.token()]);
    let mut h = setup_with(Opts { tpl: tpl.clone(), ..Default::default() });
    let k = h.keeper.insecure_clone();
    let prices = [PX, 19_000_000_000, 18_000_000_000];
    for (i, p) in prices.iter().enumerate() {
        let idx = i as u64 + 1;
        let start = T0 + idx as i64 * DAY;
        h.set_time(start + 5);
        h.set_price(*p, 1_000_000, start + 3);
        h.ok(vec![h.ix_snapshot(idx)], &[&k]);
        if idx < 3 {
            h.prove_and_settle(idx, 0);
            h.execute_noop(idx);
        }
    }
    // Epoch 3: 180.00 now, 190.00 last time, high 190.00 / low 180.00 over 3 (187.50, 190, 180).
    let mut v = values(18_000, 1_000, 3);
    for p in [18_750, 19_000] {
        render::push_history(&mut v.history, &mut v.history_len, p);
    }
    v.hour_utc = ((T0 + 3 * DAY + 3) as u64 / 3600) % 24;
    let expected = render::render_prompt(&tpl, &v, &digits(), DOT).unwrap();
    let job = h.job(3);
    assert_eq!(job.prompt[..job.prompt_len as usize].to_vec(), expected);
}

/// A sub-cent token: 5 decimals, priced at $0.00002134 (Pyth expo -10), shown with 8 decimals.
#[test]
fn sub_cent_token() {
    let mut h = setup_with(Opts { base_decimals: 5, expo: -10, price_decimals: 8, price_step: 1, price: 213_400, ..Default::default() });
    snapshot_epoch1(&mut h);
    let job = h.job(1);
    let mut v = values(2_134, 1_000, 1);
    v.price_decimals = 8;
    let expected = render::render_prompt(&template_tokens(), &v, &digits(), DOT).unwrap();
    assert_eq!(job.prompt[..job.prompt_len as usize].to_vec(), expected, "renders 0.00002134");
    h.prove_and_settle(1, 100);

    let now = h.now();
    h.price_at(now);
    let pico = 21_340_000;
    let plan = math::plan_trade(1_000 * USDC, 0, 5, pico, 100, 2_000, 100, USDC).unwrap();
    let fair = math::base_for_usd(plan.max_in, 5, pico);
    assert_eq!(fair as u128, 200 * USDC as u128 * 1_000_000 * 100_000 / pico as u128, "$200 of BONK-like tokens");
    let (k, pa) = (h.keeper.insecure_clone(), h.pool_auth.insecure_clone());
    h.ok(vec![h.ix_execute_buy(1, plan.max_in, fair, 0)], &[&k, &pa]);
    assert_eq!(h.token_balance(&h.base_vault), fair);
}

// ---------------- the off-chain agent, driven against LiteSVM ----------------

impl fp_agent::Chain for H {
    fn account(&self, key: &Pubkey) -> Option<Account> {
        self.svm.get_account(key)
    }
    fn now(&self) -> i64 {
        H::now(self)
    }
    fn send(&mut self, ixs: Vec<Instruction>, signers: &[&Keypair]) -> fp_agent::Result<()> {
        H::send(self, ixs, signers).map(|_| ()).map_err(|(code, logs)| format!("code {code}: {logs:?}"))
    }
}

/// Routes through the mock Jupiter: sends exactly `max_in`, returns exactly `min_out`.
struct MockSwap {
    pool_usdc: Pubkey,
    pool_base: Pubkey,
    pool_auth: Keypair,
}

impl fp_agent::keeper::Executor for MockSwap {
    fn route(&mut self, _: &dyn fp_agent::Chain, vault_key: &Pubkey, v: &Vault, plan: &math::TradePlan) -> fp_agent::Result<(Vec<AccountMeta>, Vec<u8>, Vec<Keypair>)> {
        let (vin, vout, pin, pout) = match plan.side {
            math::Side::BuyBase => (v.usdc_vault, v.base_vault, self.pool_usdc, self.pool_base),
            math::Side::SellBase => (v.base_vault, v.usdc_vault, self.pool_base, self.pool_usdc),
        };
        let metas = vec![
            AccountMeta::new_readonly(*vault_key, false),
            AccountMeta::new(vin, false),
            AccountMeta::new(vout, false),
            AccountMeta::new(pin, false),
            AccountMeta::new(pout, false),
            AccountMeta::new_readonly(self.pool_auth.pubkey(), true),
            AccountMeta::new_readonly(spl_token::ID, false),
        ];
        let data = mock_jupiter::instruction::Swap { amount_in: plan.max_in, amount_out: plan.min_out, mode: 0 }.data();
        Ok((metas, data, vec![self.pool_auth.insecure_clone()]))
    }
}

/// A cheating prover: right reply format, but a proof that isn't one.
struct ForgingProver;
impl fp_agent::prover::Prover for ForgingProver {
    fn prove(&mut self, _: &[u32], end: &[u32], _: usize, _: &[Vec<u32>]) -> fp_agent::Result<(Vec<u32>, Vec<u8>)> {
        let mut r = answer_tokens(100);
        r.push(end[0]);
        Ok((r, b"trust me".to_vec()))
    }
}

fn store_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fp-agent-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// Honest prover: keeper snapshots, prover attests, the verifier finds nothing to challenge,
/// keeper finalizes, settles and executes (through the mock swap), all from agent code.
#[test]
fn agents_honest_epoch() {
    use fp_agent::{keeper::Keeper, proof::LocalStore, prover::{MockProver, ProverAgent}, verifier::{MockVerifier, VerifierAgent}, Action};
    let mut h = setup();
    let dir = store_dir("honest");
    let mut keeper = Keeper {
        key: h.keeper.insecure_clone(),
        vault: h.vault,
        price: h.price,
        executor: Some(Box::new(MockSwap { pool_usdc: h.pool_usdc, pool_base: h.pool_base, pool_auth: h.pool_auth.insecure_clone() })),
        reclaim_from: 0,
    };
    let mut prover = ProverAgent { authority: h.prover.insecure_clone(), vault: h.vault, kind: fp_agent::state::Requester::Vault, prover: Box::new(MockProver::fixed(answer_tokens(100))), store: Box::new(LocalStore::new(&dir)) };
    let mut verifier = VerifierAgent::new(h.members[0].insecure_clone(), h.vault, Box::new(MockVerifier), Box::new(LocalStore::new(&dir)), true);

    // Before the epoch starts there's nothing to do.
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![]);

    let start = T0 + DAY;
    h.set_time(start + 5);
    h.price_at(start + 3);
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![Action::Snapshot(1)]);
    assert_eq!(prover.tick(&mut h).unwrap(), Some(Action::Attest(1)));
    assert_eq!(verifier.tick(&mut h).unwrap(), None, "valid proof: no challenge");
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![], "still inside the challenge window");
    let k = h.keeper.insecure_clone();
    let kp = k.pubkey();
    h.fails_with(vec![fp_agent::ix::close_job(&h.vault, 1, &kp)], &[&k], vault_err(proven_vault::VaultError::EpochNotDone));

    let t = h.now() + 3_601;
    h.set_time(t);
    h.price_at(t);
    let job_key = h.job_pda(1);
    let rent = h.svm.get_account(&job_key).unwrap().lamports - FEE; // the escrowed fee goes to the prover
    let before = h.svm.get_account(&kp).unwrap().lamports;
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![Action::Finalize(1), Action::Settle(1), Action::Execute(1), Action::CloseJob(1)]);
    assert_eq!(h.epoch(1).state, epoch_state::EXECUTED);
    assert_eq!(h.token_balance(&h.usdc_vault), 800 * USDC, "moved 20% of NAV into the base token");
    assert!(h.svm.get_account(&job_key).map_or(true, |a| a.lamports == 0), "job closed");
    let after = h.svm.get_account(&kp).unwrap().lamports;
    assert!(after > before + rent - 100_000, "the snapshot payer got the job's rent back ({before} -> {after}, rent {rent})");
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![], "nothing left to close");
}

/// The mock prover in "pick" mode answers with one of the vault's own allowed answers.
#[test]
fn mock_prover_picks_an_allowed_answer() {
    use fp_agent::{proof::LocalStore, prover::{MockProver, ProverAgent}, Action};
    let mut h = setup();
    let dir = store_dir("pick");
    let mut prover = ProverAgent { authority: h.prover.insecure_clone(), vault: h.vault, kind: fp_agent::state::Requester::Vault, prover: Box::new(MockProver::pick()), store: Box::new(LocalStore::new(&dir)) };
    snapshot_epoch1(&mut h);
    assert_eq!(prover.tick(&mut h).unwrap(), Some(Action::Attest(1)));
    let job = h.job(1);
    let body = &job.reply()[..job.reply_len as usize - 1];
    assert!([0u64, 20, 40, 60, 80, 100].iter().any(|&p| answer_tokens(p) == body), "reply {body:?} is an allowed answer");
}

/// Forged proof: the verifier challenges, two committee verifiers vote it down, the keeper settles
/// the epoch as HOLD.
#[test]
fn agents_catch_forged_proof() {
    use fp_agent::{keeper::Keeper, proof::LocalStore, prover::ProverAgent, verifier::{MockVerifier, VerifierAgent}, Action};
    let mut h = setup();
    let dir = store_dir("forged");
    let mut keeper = Keeper { key: h.keeper.insecure_clone(), vault: h.vault, price: h.price, executor: None, reclaim_from: 0 };
    let mut prover = ProverAgent { authority: h.prover.insecure_clone(), vault: h.vault, kind: fp_agent::state::Requester::Vault, prover: Box::new(ForgingProver), store: Box::new(LocalStore::new(&dir)) };
    let mut v0 = VerifierAgent::new(h.members[0].insecure_clone(), h.vault, Box::new(MockVerifier), Box::new(LocalStore::new(&dir)), true);
    let mut v1 = VerifierAgent::new(h.members[1].insecure_clone(), h.vault, Box::new(MockVerifier), Box::new(LocalStore::new(&dir)), false);

    let start = T0 + DAY;
    h.set_time(start + 5);
    h.price_at(start + 3);
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![Action::Snapshot(1)]);
    assert_eq!(prover.tick(&mut h).unwrap(), Some(Action::Attest(1)));
    assert_eq!(v0.tick(&mut h).unwrap(), Some(Action::Challenge(1)));
    assert_eq!(v0.tick(&mut h).unwrap(), Some(Action::Vote(1, false)));
    assert_eq!(v0.tick(&mut h).unwrap(), None, "one vote each");
    assert_eq!(v1.tick(&mut h).unwrap(), Some(Action::Vote(1, false)));
    assert_eq!(h.job(1).status, status::REJECTED);
    // Only the requester (the vault, through its own instruction) may close a job.
    let k = h.keeper.insecure_clone();
    let direct = Instruction {
        program_id: REG,
        accounts: proof_registry::accounts::CloseJob { requester: k.pubkey(), job: h.job_pda(1), rent_to: k.pubkey() }.to_account_metas(None),
        data: proof_registry::instruction::CloseJob {}.data(),
    };
    h.fails_with(vec![direct], &[&k], reg_err(proof_registry::RegistryError::WrongRequester));
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![Action::Settle(1), Action::CloseJob(1)]);
    assert_eq!(h.epoch(1).state, epoch_state::VOIDED);
}

/// A vault created on a second registered model: its jobs are posted for that model, the prover
/// attests against it, and the epoch settles. The protocol default stays the first model.
#[test]
fn vault_on_a_second_model() {
    let mut h = setup_with(Opts { second_model: true, ..Default::default() });
    let pr = proven_vault::state::Protocol::try_deserialize(&mut h.svm.get_account(&pda(&[b"protocol"], &VLT)).unwrap().data.as_slice()).unwrap();
    assert_ne!(pr.model, h.model, "protocol default is the first model");
    assert_eq!(h.vault_state().model, h.model);
    assert_eq!(h.vault_state().digits, h.digits);
    snapshot_epoch1(&mut h);
    assert_eq!(h.job(1).model, h.model, "job posted for the vault's model");
    h.prove_and_settle(1, 60);
    assert_eq!(h.epoch(1).target_pct, 60);
}
