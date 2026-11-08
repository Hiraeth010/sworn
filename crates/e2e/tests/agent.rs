//! Agents end to end in LiteSVM: proof-registry (jobs, attestations, disputes) + agent-vault
//! (decisions, trades) + a mock Jupiter, and the fp-agent keeper/prover/verifier roles driving them.
//!
//! Build first (repo root, CARGO_TARGET_DIR unset): `anchor build` and
//! `cargo build-sbf --manifest-path tests/mock-jupiter/Cargo.toml`. Run:
//!   cargo test -p fp-e2e --test agent -- --nocapture --test-threads 1

use std::path::PathBuf;

use agent_vault::{decision_state, kind, AnswerArg, ConfigParams, Decision, NO_ANSWER};
use proof_registry::status;
use sha2::{Digest, Sha256};
use anchor_lang::{AccountDeserialize, InstructionData, ToAccountMetas};
use litesvm::LiteSVM;
use solana_sdk::{
    account::Account,
    clock::Clock,
    compute_budget::ComputeBudgetInstruction,
    instruction::{AccountMeta, Instruction, InstructionError},
    program_pack::Pack,
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    system_instruction, system_program,
    transaction::{Transaction, TransactionError},
};
use spl_associated_token_account::{get_associated_token_address, instruction::create_associated_token_account};

const REG: Pubkey = proof_registry::ID;
const AGT: Pubkey = agent_vault::ID;
const EOT: u32 = 200_008;
const T0: i64 = 1_800_000_000;
const SOL: u64 = 1_000_000_000;
const USDC: u64 = 1_000_000;
const FEE: u64 = 10_000_000; // prover fee per decision
const DECISION_FEE: u64 = 2_000_000; // protocol fee per decision
const COMMITMENT: &str = "c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46";
const BUY: u32 = 501;
const SELL: u32 = 502;
const HOLD: u32 = 503;

fn so(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/deploy/{name}.so"));
    std::fs::read(&p).unwrap_or_else(|_| panic!("missing {}", p.display()))
}
fn pda(seeds: &[&[u8]], program: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(seeds, program).0
}
fn err(e: agent_vault::AgentError) -> u32 {
    e as u32 + 6000
}
fn reg_err(e: proof_registry::RegistryError) -> u32 {
    e as u32 + 6000
}

struct H {
    svm: LiteSVM,
    admin: Keypair,
    op: Keypair,
    prover: Keypair,
    keeper: Keypair,
    /// A second bonded prover, not the one the config assigns.
    other_prover: Keypair,
    challenger: Keypair,
    /// The registry's dispute committee (2 of 3).
    members: [Keypair; 3],
    treasury: Pubkey,
    pool_auth: Keypair,
    model: Pubkey,
    usdc: Pubkey,
    bonk: Pubkey,
    jup: Pubkey,
    agent: Pubkey,
    usdc_hold: Pubkey,
    bonk_hold: Pubkey,
    jup_hold: Pubkey,
    pool_usdc: Pubkey,
    pool_bonk: Pubkey,
}

impl H {
    fn send(&mut self, ixs: Vec<Instruction>, signers: &[&Keypair]) -> Result<u64, (u32, Vec<String>)> {
        let mut all = vec![ComputeBudgetInstruction::set_compute_unit_limit(1_400_000)];
        all.extend(ixs);
        let tx = Transaction::new_signed_with_payer(&all, Some(&signers[0].pubkey()), signers, self.svm.latest_blockhash());
        let r = self.svm.send_transaction(tx);
        self.svm.expire_blockhash();
        match r {
            Ok(m) => Ok(m.compute_units_consumed),
            Err(e) => Err((
                match e.err {
                    TransactionError::InstructionError(_, InstructionError::Custom(c)) => c,
                    _ => u32::MAX,
                },
                e.meta.logs,
            )),
        }
    }
    fn ok(&mut self, ixs: Vec<Instruction>, signers: &[&Keypair]) -> u64 {
        self.send(ixs, signers).unwrap_or_else(|(c, logs)| panic!("tx failed (code {c}):\n{logs:#?}"))
    }
    fn fails(&mut self, ixs: Vec<Instruction>, signers: &[&Keypair], code: u32) {
        match self.send(ixs, signers) {
            Ok(_) => panic!("expected error {code}"),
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
    fn bal(&self, a: &Pubkey) -> u64 {
        spl_token::state::Account::unpack(&self.svm.get_account(a).unwrap().data).unwrap().amount
    }
    fn config(&self) -> Pubkey {
        pda(&[b"agent_config"], &AGT)
    }
    fn decision_pda(&self, i: u64) -> Pubkey {
        pda(&[b"decision", self.agent.as_ref(), &i.to_le_bytes()], &AGT)
    }
    fn job_pda(&self, i: u64) -> Pubkey {
        pda(&[b"job", self.agent.as_ref(), &i.to_le_bytes()], &REG)
    }
    fn decision(&self, i: u64) -> Decision {
        Decision::try_deserialize(&mut &self.svm.get_account(&self.decision_pda(i)).unwrap().data[..]).unwrap()
    }
    fn job(&self, i: u64) -> proof_registry::Job {
        let d = self.svm.get_account(&self.job_pda(i)).unwrap().data;
        bytemuck::pod_read_unaligned(&d[8..8 + std::mem::size_of::<proof_registry::Job>()])
    }

    fn ix_write_prompt(&self, offset: u16, tokens: Vec<u32>, len: u16) -> Instruction {
        Instruction {
            program_id: AGT,
            accounts: agent_vault::accounts::WritePrompt { operator: self.op.pubkey(), agent: self.agent, prompt: pda(&[b"prompt", self.agent.as_ref()], &AGT) }.to_account_metas(None),
            data: agent_vault::instruction::WritePrompt { offset, tokens, len }.data(),
        }
    }
    fn ix_request(&self, i: u64) -> Instruction {
        Instruction {
            program_id: AGT,
            accounts: agent_vault::accounts::RequestDecision {
                operator: self.op.pubkey(),
                config: self.config(),
                agent: self.agent,
                prompt: pda(&[b"prompt", self.agent.as_ref()], &AGT),
                decision: self.decision_pda(i),
                model: self.model,
                job: self.job_pda(i),
                treasury: self.treasury,
                registry_program: REG,
                system_program: system_program::ID,
            }
            .to_account_metas(None),
            data: agent_vault::instruction::RequestDecision {}.data(),
        }
    }
    fn ix_execute(&self, i: u64, source: Pubkey, dest: Pubkey, amount_in: u64, amount_out: u64, min_out: u64, extra: Option<Pubkey>) -> Instruction {
        let mut accounts = agent_vault::accounts::ExecuteDecision {
            operator: self.op.pubkey(),
            config: self.config(),
            agent: self.agent,
            decision: self.decision_pda(i),
            job: self.job_pda(i),
            model: self.model,
            source,
            dest,
            swap_program: agent_vault::JUPITER_V6,
            token_program: spl_token::ID,
        }
        .to_account_metas(None);
        let (pin, pout) = if source == self.usdc_hold { (self.pool_usdc, self.pool_bonk) } else { (self.pool_bonk, self.pool_usdc) };
        accounts.extend([
            AccountMeta::new_readonly(self.agent, false),
            AccountMeta::new(source, false),
            AccountMeta::new(dest, false),
            AccountMeta::new(pin, false),
            AccountMeta::new(pout, false),
            AccountMeta::new_readonly(self.pool_auth.pubkey(), true),
            AccountMeta::new_readonly(spl_token::ID, false),
        ]);
        if let Some(x) = extra {
            accounts.push(AccountMeta::new(x, false));
        }
        let route_data = mock_jupiter::instruction::Swap { amount_in, amount_out, mode: 0 }.data();
        Instruction { program_id: AGT, accounts, data: agent_vault::instruction::ExecuteDecision { min_out, route_data }.data() }
    }
    fn ix_close_decision(&self, i: u64) -> Instruction {
        Instruction {
            program_id: AGT,
            accounts: agent_vault::accounts::CloseDecision { config: self.config(), agent: self.agent, decision: self.decision_pda(i), job: self.job_pda(i), model: self.model }.to_account_metas(None),
            data: agent_vault::instruction::CloseDecision {}.data(),
        }
    }

    /// Stage `prompt` (in chunks that fit a transaction) and request decision `i`: the job is posted.
    /// Returns request_decision's compute units.
    fn post(&mut self, i: u64, prompt: &[u32]) -> u64 {
        let op = self.op.insecure_clone();
        for (k, chunk) in prompt.chunks(200).enumerate() {
            self.ok(vec![self.ix_write_prompt((k * 200) as u16, chunk.to_vec(), prompt.len() as u16)], &[&op]);
        }
        self.ok(vec![self.ix_request(i)], &[&op])
    }
    /// Stage a prompt and request decision `i` (300 tokens, different per decision).
    fn request(&mut self, i: u64) {
        let prompt: Vec<u32> = (0..300).map(|k| 10_000 + k + i as u32).collect();
        self.post(i, &prompt);
    }
    fn prover_state(&self, authority: &Pubkey) -> proof_registry::Prover {
        let a = self.svm.get_account(&pda(&[b"prover", authority.as_ref()], &REG)).unwrap();
        proof_registry::Prover::try_deserialize(&mut a.data.as_slice()).unwrap()
    }
    fn lamports(&self, k: &Pubkey) -> u64 {
        self.svm.get_balance(k).unwrap()
    }

    /// Stage a prompt, request decision `i`, have the prover attest `reply` + EOT, pass the window, finalize.
    fn decide(&mut self, i: u64, reply: u32) {
        self.request(i);
        let p = self.prover.insecure_clone();
        let attest = fp_agent::ix::attest(&p.pubkey(), &self.job_pda(i), &self.model, vec![reply, EOT], [7; 32], [b's'; 64]);
        self.ok(vec![attest], &[&p]);
        let t = self.now();
        self.set_time(t + 1_801);
        let k = self.keeper.insecure_clone();
        self.ok(vec![fp_agent::ix::finalize(&self.job_pda(i), &p.pubkey())], &[&k]);
    }
}

fn create_mint(h: &mut H, decimals: u8) -> Pubkey {
    let m = Keypair::new();
    let rent = h.svm.minimum_balance_for_rent_exemption(spl_token::state::Mint::LEN);
    let a = h.admin.insecure_clone();
    h.ok(
        vec![
            system_instruction::create_account(&a.pubkey(), &m.pubkey(), rent, spl_token::state::Mint::LEN as u64, &spl_token::ID),
            spl_token::instruction::initialize_mint(&spl_token::ID, &m.pubkey(), &a.pubkey(), None, decimals).unwrap(),
        ],
        &[&a, &m],
    );
    m.pubkey()
}
fn ata(h: &mut H, owner: &Pubkey, mint: &Pubkey) -> Pubkey {
    let a = h.admin.insecure_clone();
    h.ok(vec![create_associated_token_account(&a.pubkey(), owner, mint, &spl_token::ID)], &[&a]);
    get_associated_token_address(owner, mint)
}
fn mint_to(h: &mut H, mint: &Pubkey, to: &Pubkey, amount: u64) {
    let a = h.admin.insecure_clone();
    h.ok(vec![spl_token::instruction::mint_to(&spl_token::ID, mint, to, &a.pubkey(), &[], amount).unwrap()], &[&a]);
}

fn setup() -> H {
    let mut svm = LiteSVM::new();
    svm.add_program(REG, &so("proof_registry"));
    svm.add_program(AGT, &so("agent_vault"));
    svm.add_program(agent_vault::JUPITER_V6, &so("mock_jupiter"));
    let mut h = H {
        svm,
        admin: Keypair::new(),
        op: Keypair::new(),
        prover: Keypair::new(),
        keeper: Keypair::new(),
        other_prover: Keypair::new(),
        challenger: Keypair::new(),
        members: [Keypair::new(), Keypair::new(), Keypair::new()],
        treasury: Pubkey::new_unique(),
        pool_auth: Keypair::new(),
        model: Pubkey::default(),
        usdc: Pubkey::default(),
        bonk: Pubkey::default(),
        jup: Pubkey::default(),
        agent: Pubkey::default(),
        usdc_hold: Pubkey::default(),
        bonk_hold: Pubkey::default(),
        jup_hold: Pubkey::default(),
        pool_usdc: Pubkey::default(),
        pool_bonk: Pubkey::default(),
    };
    for k in [&h.admin, &h.op, &h.prover, &h.keeper, &h.pool_auth, &h.other_prover, &h.challenger, &h.members[0], &h.members[1], &h.members[2]] {
        h.svm.airdrop(&k.pubkey(), 100 * SOL).unwrap();
    }
    h.svm.set_account(h.treasury, Account { lamports: SOL, data: vec![], owner: system_program::ID, executable: false, rent_epoch: 0 }).unwrap();
    h.set_time(T0);
    let a = h.admin.insecure_clone();
    let config = pda(&[b"config"], &REG);
    h.ok(
        vec![Instruction {
            program_id: REG,
            accounts: proof_registry::accounts::InitConfig { admin: a.pubkey(), config, system_program: system_program::ID }.to_account_metas(None),
            data: proof_registry::instruction::InitConfig {
                p: proof_registry::ConfigParams { challenge_secs: 1_800, unbond_secs: 86_400, min_bond: SOL, challenge_bond: SOL / 2, slash_bps: 5_000, dispute_secs: 7_200 },
            }
            .data(),
        }],
        &[&a],
    );
    h.ok(
        vec![Instruction {
            program_id: REG,
            accounts: proof_registry::accounts::AdminOnly { admin: a.pubkey(), config }.to_account_metas(None),
            data: proof_registry::instruction::SetCommittee { members: h.members.iter().map(|k| k.pubkey()).collect(), threshold: 2 }.data(),
        }],
        &[&a],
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
            accounts: proof_registry::accounts::RegisterModel { admin: a.pubkey(), config, model: h.model, system_program: system_program::ID }.to_account_metas(None),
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
        &[&a],
    );
    for p in [h.prover.insecure_clone(), h.other_prover.insecure_clone()] {
        h.ok(
            vec![Instruction {
                program_id: REG,
                accounts: proof_registry::accounts::RegisterProver { authority: p.pubkey(), config, prover: pda(&[b"prover", p.pubkey().as_ref()], &REG), system_program: system_program::ID }
                    .to_account_metas(None),
                data: proof_registry::instruction::RegisterProver { bond: 10 * SOL }.data(),
            }],
            &[&p],
        );
    }
    let p = h.prover.insecure_clone();

    h.usdc = create_mint(&mut h, 6);
    h.bonk = create_mint(&mut h, 5);
    h.jup = create_mint(&mut h, 6);
    let cfg = h.config();
    h.ok(
        vec![Instruction {
            program_id: AGT,
            accounts: agent_vault::accounts::InitConfig { admin: a.pubkey(), config: cfg, model: h.model, usdc_mint: h.usdc, system_program: system_program::ID }.to_account_metas(None),
            data: agent_vault::instruction::InitConfig {
                p: ConfigParams { treasury: h.treasury, prover: p.pubkey(), job_fee_lamports: FEE, decision_fee_lamports: DECISION_FEE, attest_secs: 1_800, execute_secs: 600 },
            }
            .data(),
        }],
        &[&a],
    );

    // The operator creates the agent: BUY = 25% of USDC into BONK, SELL = all BONK, HOLD; slot 1 = JUP.
    let op = h.op.insecure_clone();
    let id = 1u64;
    h.agent = pda(&[b"agent", op.pubkey().as_ref(), &id.to_le_bytes()], &AGT);
    h.usdc_hold = pda(&[b"hold", h.agent.as_ref(), h.usdc.as_ref()], &AGT);
    let mut name = [0u8; 32];
    name[..9].copy_from_slice(b"BONK bot!");
    let create = |h: &H, answers: Vec<AnswerArg>| Instruction {
        program_id: AGT,
        accounts: agent_vault::accounts::CreateAgent {
            operator: h.op.pubkey(),
            config: h.config(),
            agent: h.agent,
            usdc_mint: h.usdc,
            usdc_hold: h.usdc_hold,
            prompt: pda(&[b"prompt", h.agent.as_ref()], &AGT),
            model: h.model,
            token_program: spl_token::ID,
            system_program: system_program::ID,
            rent: solana_sdk::sysvar::rent::ID,
        }
        .to_account_metas(None),
        data: agent_vault::instruction::CreateAgent { id, name, max_reply: 4, answers }.data(),
    };
    let bad = vec![AnswerArg { tokens: vec![BUY], kind: kind::BUY, slot: 0, pct: 0 }]; // a buy of 0%
    let ix = create(&h, bad);
    h.fails(vec![ix], &[&op], err(agent_vault::AgentError::BadAnswers));
    let answers = vec![
        AnswerArg { tokens: vec![BUY], kind: kind::BUY, slot: 0, pct: 25 },
        AnswerArg { tokens: vec![SELL], kind: kind::SELL, slot: 0, pct: 100 },
        AnswerArg { tokens: vec![HOLD], kind: kind::HOLD, slot: 0, pct: 0 },
    ];
    let ix = create(&h, answers);
    h.ok(vec![ix], &[&op]);
    for (mint, slot) in [(h.bonk, 0), (h.jup, 1)] {
        let hold = pda(&[b"hold", h.agent.as_ref(), mint.as_ref()], &AGT);
        let ix = Instruction {
            program_id: AGT,
            accounts: agent_vault::accounts::AddMint { operator: op.pubkey(), agent: h.agent, mint, hold, token_program: spl_token::ID, system_program: system_program::ID, rent: solana_sdk::sysvar::rent::ID }
                .to_account_metas(None),
            data: agent_vault::instruction::AddMint {}.data(),
        };
        h.ok(vec![ix], &[&op]);
        if slot == 0 { h.bonk_hold = hold } else { h.jup_hold = hold }
    }

    // The operator funds the agent with its own USDC (a plain transfer: no deposit instruction).
    let (u, uh) = (h.usdc, h.usdc_hold);
    mint_to(&mut h, &u, &uh, 1_000 * USDC);
    let pa = h.pool_auth.pubkey();
    h.pool_usdc = ata(&mut h, &pa, &u);
    let b = h.bonk;
    h.pool_bonk = ata(&mut h, &pa, &b);
    let pb = h.pool_bonk;
    mint_to(&mut h, &b, &pb, u64::MAX / 4);
    h
}

/// A proven BUY executes exactly 25% of the USDC into BONK; bad routes are refused first.
#[test]
fn proven_buy_executes() {
    let mut h = setup();
    let op = h.op.insecure_clone();
    let treasury0 = h.svm.get_balance(&h.treasury).unwrap();
    h.decide_step_by_step();
    assert_eq!(h.svm.get_balance(&h.treasury).unwrap() - treasury0, DECISION_FEE, "protocol fee per decision");

    let out = 12_345_678_900; // BONK base units the mock pool returns
    let (uh, bh, jh) = (h.usdc_hold, h.bonk_hold, h.jup_hold);
    h.fails(vec![h.ix_execute(0, uh, bh, 250 * USDC + 1, out, out, None)], &[&op, &h.pool_auth.insecure_clone()], err(agent_vault::AgentError::TradeTooBig));
    h.fails(vec![h.ix_execute(0, uh, bh, 250 * USDC, out, out, Some(jh))], &[&op, &h.pool_auth.insecure_clone()], err(agent_vault::AgentError::RouteTampered));
    h.fails(vec![h.ix_execute(0, uh, bh, 250 * USDC, out, out + 1, None)], &[&op, &h.pool_auth.insecure_clone()], err(agent_vault::AgentError::Slippage));
    h.fails(vec![h.ix_execute(0, bh, uh, 1, 1, 0, None)], &[&op, &h.pool_auth.insecure_clone()], err(agent_vault::AgentError::NotAHold));
    let pa = h.pool_auth.insecure_clone();
    let cu = h.ok(vec![h.ix_execute(0, uh, bh, 250 * USDC, out, out, None)], &[&op, &pa]);
    assert_eq!(h.bal(&h.usdc_hold), 750 * USDC);
    assert_eq!(h.bal(&h.bonk_hold), out);
    let d = h.decision(0);
    assert_eq!((d.state, d.answer, d.kind, d.slot, d.pct), (decision_state::EXECUTED, 0, kind::BUY, 0, 25));
    assert_eq!((d.spent, d.received, d.proof_sha256, d.proof_uri), (250 * USDC, out, [7; 32], [b's'; 64]));
    println!("execute_decision: {cu} compute units");

    // Rent back once done; add_mint is locked after the first decision.
    let rent_to = op.pubkey();
    let close = Instruction {
        program_id: AGT,
        accounts: agent_vault::accounts::CloseJob { agent: h.agent, decision: h.decision_pda(0), job: h.job_pda(0), rent_to, registry_program: REG }.to_account_metas(None),
        data: agent_vault::instruction::CloseJob {}.data(),
    };
    h.ok(vec![close], &[&op]);
    assert!(h.svm.get_account(&h.job_pda(0)).map_or(true, |a| a.lamports == 0));
}

/// A reply that isn't an allowed one holds; a proven SELL the operator never executes is SKIPPED,
/// in public; the operator can withdraw between decisions but not from a non-hold.
#[test]
fn hold_skip_and_withdraw() {
    let mut h = setup();
    let op = h.op.insecure_clone();
    let pa = h.pool_auth.insecure_clone();
    let (uh, bh) = (h.usdc_hold, h.bonk_hold);

    h.decide(0, 999);
    h.ok(vec![h.ix_execute(0, uh, bh, 1, 1, 0, None)], &[&op, &pa]);
    let d = h.decision(0);
    assert_eq!((d.state, d.answer), (decision_state::HELD, NO_ANSWER));
    assert_eq!(h.bal(&uh), 1_000 * USDC, "nothing moved");

    h.decide(1, SELL);
    // Too early to close: the operator still has its execute window.
    h.fails(vec![h.ix_close_decision(1)], &[&op], err(agent_vault::AgentError::NotClosable));
    let t = h.now();
    h.set_time(t + 601);
    h.fails(vec![h.ix_execute(1, bh, uh, 1, 1, 0, None)], &[&op, &pa], err(agent_vault::AgentError::TooLate));
    let k = h.keeper.insecure_clone();
    h.ok(vec![h.ix_close_decision(1)], &[&k]);
    let d = h.decision(1);
    assert_eq!((d.state, d.answer, d.kind), (decision_state::SKIPPED, 1, kind::SELL), "the proven SELL stays on record");

    // Withdraw: from a hold works; from someone else's account doesn't.
    let to = get_associated_token_address(&op.pubkey(), &h.usdc);
    let (u, opk) = (h.usdc, op.pubkey());
    ata(&mut h, &opk, &u);
    let wd = |h: &H, hold: Pubkey, amount: u64| Instruction {
        program_id: AGT,
        accounts: agent_vault::accounts::Withdraw { operator: h.op.pubkey(), agent: h.agent, hold, to, token_program: spl_token::ID }.to_account_metas(None),
        data: agent_vault::instruction::Withdraw { amount }.data(),
    };
    let ix = wd(&h, h.pool_usdc, 1);
    h.fails(vec![ix], &[&op], err(agent_vault::AgentError::NotAHold));
    let ix = wd(&h, uh, 100 * USDC);
    h.ok(vec![ix], &[&op]);
    assert_eq!(h.bal(&to), 100 * USDC);
}

impl H {
    /// decide(0, BUY), plus the checks that only hold before finalization.
    fn decide_step_by_step(&mut self) {
        let op = self.op.insecure_clone();
        let prompt: Vec<u32> = (0..300).map(|k| 10_000 + k).collect();
        self.ok(vec![self.ix_write_prompt(0, prompt[..200].to_vec(), 300)], &[&op]);
        self.ok(vec![self.ix_write_prompt(200, prompt[200..].to_vec(), 300)], &[&op]);
        self.ok(vec![self.ix_request(0)], &[&op]);
        let job = self.job(0);
        assert_eq!(job.requester, self.agent);
        assert_eq!(&job.prompt[..job.prompt_len as usize], &prompt[..], "the job's prompt is the agent's prompt");
        let bytes: Vec<u8> = prompt.iter().flat_map(|t| t.to_le_bytes()).collect();
        assert_eq!(self.decision(0).prompt_hash, anchor_lang::solana_program::hash::hash(&bytes).to_bytes());
        // One open decision at a time; the prompt buffer is frozen while it's open.
        self.fails(vec![self.ix_write_prompt(0, vec![1], 1)], &[&op], err(agent_vault::AgentError::DecisionOpen));
        let p = self.prover.insecure_clone();
        self.ok(vec![fp_agent::ix::attest(&p.pubkey(), &self.job_pda(0), &self.model, vec![BUY, EOT], [7; 32], [b's'; 64])], &[&p]);
        let pa = self.pool_auth.insecure_clone();
        let (uh, bh) = (self.usdc_hold, self.bonk_hold);
        self.fails(vec![self.ix_execute(0, uh, bh, 1, 1, 0, None)], &[&op, &pa], err(agent_vault::AgentError::NotFinal));
        let t = self.now();
        self.set_time(t + 1_801);
        let k = self.keeper.insecure_clone();
        self.ok(vec![fp_agent::ix::finalize(&self.job_pda(0), &p.pubkey())], &[&k]);
    }
}

fn register_model(h: &mut H, cid: [u8; 32]) -> Pubkey {
    let a = h.admin.insecure_clone();
    let model = pda(&[b"model", &cid], &REG);
    let mut version = [0u8; 16];
    version[..6].copy_from_slice(b"0.16.0");
    h.ok(
        vec![Instruction {
            program_id: REG,
            accounts: proof_registry::accounts::RegisterModel { admin: a.pubkey(), config: pda(&[b"config"], &REG), model, system_program: system_program::ID }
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
        &[&a],
    );
    model
}

/// A second agent of the same operator, on `model`, with BUY/SELL/HOLD on BONK.
fn create_agent_on(h: &mut H, id: u64, model: Pubkey) -> Result<u64, (u32, Vec<String>)> {
    let op = h.op.insecure_clone();
    let agent = pda(&[b"agent", op.pubkey().as_ref(), &id.to_le_bytes()], &AGT);
    let ix = Instruction {
        program_id: AGT,
        accounts: agent_vault::accounts::CreateAgent {
            operator: op.pubkey(),
            config: h.config(),
            agent,
            usdc_mint: h.usdc,
            usdc_hold: pda(&[b"hold", agent.as_ref(), h.usdc.as_ref()], &AGT),
            prompt: pda(&[b"prompt", agent.as_ref()], &AGT),
            model,
            token_program: spl_token::ID,
            system_program: system_program::ID,
            rent: solana_sdk::sysvar::rent::ID,
        }
        .to_account_metas(None),
        data: agent_vault::instruction::CreateAgent {
            id,
            name: [b'x'; 32],
            max_reply: 4,
            answers: vec![
                AnswerArg { tokens: vec![BUY], kind: kind::BUY, slot: 0, pct: 25 },
                AnswerArg { tokens: vec![SELL], kind: kind::SELL, slot: 0, pct: 100 },
                AnswerArg { tokens: vec![HOLD], kind: kind::HOLD, slot: 0, pct: 0 },
            ],
        }
        .data(),
    };
    h.send(vec![ix], &[&op])
}

fn agent_state(h: &H, agent: &Pubkey) -> agent_vault::Agent {
    let a = h.svm.get_account(agent).unwrap();
    agent_vault::Agent::try_deserialize(&mut a.data.as_slice()).unwrap()
}

/// Each agent decides with the model it picked: a second registered model gets jobs posted for it,
/// the first model's account is refused for that agent, and an inactive model can't be picked.
#[test]
fn agent_on_a_second_model() {
    let mut h = setup();
    let model_a = h.model;
    let model_b = register_model(&mut h, [7u8; 32]);
    create_agent_on(&mut h, 2, model_b).unwrap();
    let op = h.op.insecure_clone();
    let agent2 = pda(&[b"agent", op.pubkey().as_ref(), &2u64.to_le_bytes()], &AGT);
    assert_eq!(agent_state(&h, &agent2).model, model_b);
    assert_eq!(agent_state(&h, &h.agent).model, model_a, "the first agent keeps its model");

    // Requests for agent 2 must name model B; its job is posted for model B.
    h.agent = agent2;
    let prompt: Vec<u32> = (100..140).collect();
    h.ok(vec![h.ix_write_prompt(0, prompt.clone(), prompt.len() as u16)], &[&op]);
    h.model = model_a;
    assert!(h.send(vec![h.ix_request(0)], &[&op]).is_err(), "wrong model for this agent");
    h.model = model_b;
    h.ok(vec![h.ix_request(0)], &[&op]);
    let job = h.svm.get_account(&h.job_pda(0)).unwrap();
    let j: &proof_registry::Job = bytemuck::from_bytes(&job.data[8..8 + std::mem::size_of::<proof_registry::Job>()]);
    assert_eq!(j.model, model_b);

    // A model the registry switched off can't be picked.
    let a = h.admin.insecure_clone();
    h.ok(
        vec![Instruction {
            program_id: REG,
            accounts: proof_registry::accounts::SetModelActive { admin: a.pubkey(), config: pda(&[b"config"], &REG), model: model_b }.to_account_metas(None),
            data: proof_registry::instruction::SetModelActive { active: false }.data(),
        }],
        &[&a],
    );
    let (code, _) = create_agent_on(&mut h, 3, model_b).unwrap_err();
    assert_eq!(code, err(agent_vault::AgentError::ModelInactive));
}

/// Agents created before per-agent models are 32 bytes shorter. migrate_agent grows them in place
/// and sets their model to the config's default; after that they work as before.
#[test]
fn migrate_old_agent() {
    let mut h = setup();
    let mut acc = h.svm.get_account(&h.agent).unwrap();
    let new_len = acc.data.len();
    acc.data.truncate(new_len - 32);
    h.svm.set_account(h.agent, acc).unwrap();
    assert!(agent_vault::Agent::try_deserialize(&mut h.svm.get_account(&h.agent).unwrap().data.as_slice()).is_err(), "old layout");

    let k = h.keeper.insecure_clone();
    let migrate = Instruction {
        program_id: AGT,
        accounts: agent_vault::accounts::MigrateAgent { payer: k.pubkey(), config: h.config(), agent: h.agent, system_program: system_program::ID }.to_account_metas(None),
        data: agent_vault::instruction::MigrateAgent {}.data(),
    };
    h.ok(vec![migrate.clone()], &[&k]);
    assert_eq!(h.svm.get_account(&h.agent).unwrap().data.len(), new_len);
    let a = agent_state(&h, &h.agent);
    assert_eq!(a.model, h.model, "default model");
    assert_eq!(a.answers_len, 3, "rest of the account intact");
    let (code, _) = h.send(vec![migrate], &[&k]).unwrap_err();
    assert_eq!(code, err(agent_vault::AgentError::WrongState), "only once");

    // And it decides as before.
    let op = h.op.insecure_clone();
    let prompt: Vec<u32> = (100..140).collect();
    h.ok(vec![h.ix_write_prompt(0, prompt.clone(), prompt.len() as u16)], &[&op]);
    h.ok(vec![h.ix_request(0)], &[&op]);
}

// ---------------- proof-registry: assignment, attestation guards, disputes ----------------

fn attest_ix(h: &H, prover: &Pubkey, i: u64, reply: Vec<u32>) -> Instruction {
    fp_agent::ix::attest(prover, &h.job_pda(i), &h.model, reply, [7; 32], [b's'; 64])
}

/// Only the assigned prover may attest, and the reply must end with an end token. A challenged
/// attestation goes to the committee: non-members and double votes are refused and the decision
/// can't execute or be closed meanwhile; 2 of 3 "invalid" votes reject it, the prover loses half
/// its bond to the challenger and the operator gets the job fee back. The decision closes VOIDED.
#[test]
fn guards_and_dispute() {
    use proof_registry::RegistryError::*;
    let mut h = setup();
    h.request(0);
    let (p, other) = (h.prover.insecure_clone(), h.other_prover.insecure_clone());
    h.fails(vec![attest_ix(&h, &other.pubkey(), 0, vec![BUY, EOT])], &[&other], reg_err(NotAssigned));
    h.fails(vec![attest_ix(&h, &p.pubkey(), 0, vec![BUY])], &[&p], reg_err(BadReply));
    h.ok(vec![attest_ix(&h, &p.pubkey(), 0, vec![BUY, EOT])], &[&p]);

    let ch = h.challenger.insecure_clone();
    let job = h.job_pda(0);
    let ch0 = h.lamports(&ch.pubkey());
    h.ok(vec![fp_agent::ix::challenge(&ch.pubkey(), &job)], &[&ch]);
    assert_eq!(h.job(0).status, status::CHALLENGED);

    let vote = |h: &H, m: &Keypair, valid: bool| fp_agent::ix::vote(&m.pubkey(), &job, &h.prover.pubkey(), &h.challenger.pubkey(), &h.op.pubkey(), valid);
    let bond0 = h.prover_state(&p.pubkey()).bond;
    let outsider = h.keeper.insecure_clone();
    h.fails(vec![vote(&h, &outsider, false)], &[&outsider], reg_err(NotCommittee));
    let (m0, m1) = (h.members[0].insecure_clone(), h.members[1].insecure_clone());
    h.ok(vec![vote(&h, &m0, false)], &[&m0]);
    h.fails(vec![vote(&h, &m0, false)], &[&m0], reg_err(AlreadyVoted));
    assert_eq!(h.job(0).status, status::CHALLENGED, "one vote isn't enough");

    // Under challenge the decision neither executes nor closes.
    let (op, pa) = (h.op.insecure_clone(), h.pool_auth.insecure_clone());
    let (uh, bh) = (h.usdc_hold, h.bonk_hold);
    h.fails(vec![h.ix_execute(0, uh, bh, 250 * USDC, 1, 0, None)], &[&op, &pa], err(agent_vault::AgentError::NotFinal));
    h.fails(vec![h.ix_close_decision(0)], &[&outsider], err(agent_vault::AgentError::NotClosable));

    // The second "invalid" vote reaches the threshold.
    let op0 = h.lamports(&op.pubkey());
    let ch1 = h.lamports(&ch.pubkey());
    h.ok(vec![vote(&h, &m1, false)], &[&m1]);
    assert_eq!(h.job(0).status, status::REJECTED);
    let ps = h.prover_state(&p.pubkey());
    assert_eq!((ps.bond, ps.open_jobs), (bond0 / 2, 0), "prover slashed 50%, job released");
    assert_eq!(h.lamports(&ch.pubkey()) - ch1, bond0 / 2 + SOL / 2, "challenger gets the slash plus their bond back");
    assert!(h.lamports(&ch.pubkey()) > ch0, "challenging a bad proof pays");
    assert_eq!(h.lamports(&op.pubkey()) - op0, FEE, "job fee refunded to the operator who paid it");

    // A rejected proof is no decision: it closes VOIDED and the agent can ask again.
    h.ok(vec![h.ix_close_decision(0)], &[&outsider]);
    assert_eq!(h.decision(0).state, decision_state::VOIDED);
    h.request(1);
    assert_eq!(h.job(1).status, status::POSTED);
}

/// A challenge the committee never settles is voided after `dispute_secs` (by anyone): nobody is
/// slashed, the challenger's bond and the job fee come back, the prover's job is released, and the
/// decision closes VOIDED.
#[test]
fn dispute_timeout() {
    let mut h = setup();
    h.request(0);
    let p = h.prover.insecure_clone();
    h.ok(vec![attest_ix(&h, &p.pubkey(), 0, vec![BUY, EOT])], &[&p]);
    let ch = h.challenger.insecure_clone();
    let job = h.job_pda(0);
    h.ok(vec![fp_agent::ix::challenge(&ch.pubkey(), &job)], &[&ch]);

    let timeout = |h: &H| fp_agent::ix::timeout_challenge(&job, &h.prover.pubkey(), &h.challenger.pubkey(), &h.op.pubkey());
    let outsider = h.keeper.insecure_clone();
    h.fails(vec![timeout(&h)], &[&outsider], reg_err(proof_registry::RegistryError::TooEarly));

    let t = h.now();
    h.set_time(t + 7_200);
    let (ch0, op0) = (h.lamports(&ch.pubkey()), h.lamports(&h.op.pubkey()));
    let bond0 = h.prover_state(&p.pubkey()).bond;
    h.ok(vec![timeout(&h)], &[&outsider]);
    assert_eq!(h.job(0).status, status::VOIDED);
    assert_eq!(h.lamports(&ch.pubkey()) - ch0, SOL / 2, "challenger bond back");
    assert_eq!(h.lamports(&h.op.pubkey()) - op0, FEE, "fee back to the operator");
    let ps = h.prover_state(&p.pubkey());
    assert_eq!((ps.bond, ps.open_jobs), (bond0, 0), "no slash, job released");

    h.ok(vec![h.ix_close_decision(0)], &[&outsider]);
    assert_eq!(h.decision(0).state, decision_state::VOIDED);
}

/// With the config's prover set to "any" (fp-devnet open-proving), a new decision's job is open to
/// every bonded prover.
#[test]
fn open_proving() {
    let mut h = setup();
    let a = h.admin.insecure_clone();
    let ix = Instruction {
        program_id: AGT,
        accounts: agent_vault::accounts::AdminConfig { admin: a.pubkey(), config: h.config() }.to_account_metas(None),
        data: agent_vault::instruction::UpdateConfig {
            p: ConfigParams { treasury: h.treasury, prover: Pubkey::default(), job_fee_lamports: FEE, decision_fee_lamports: DECISION_FEE, attest_secs: 1_800, execute_secs: 600 },
            new_admin: a.pubkey(),
        }
        .data(),
    };
    h.ok(vec![ix], &[&a]);
    h.request(0);
    assert_eq!(h.job(0).assigned_prover, Pubkey::default(), "any bonded prover");
    let other = h.other_prover.insecure_clone();
    h.ok(vec![attest_ix(&h, &other.pubkey(), 0, vec![BUY, EOT])], &[&other]);
    assert_eq!(h.job(0).prover, other.pubkey());
}

/// The largest prompt request_decision can post with the current agent-vault build. One token more
/// runs the program out of its 32 KB heap (the prompt is copied for the CPI into post_job and for
/// the event), well short of the 1,020 the window allows with a 4-token reply. Raising this needs
/// an agent-vault change; this test pins what works today. Attest on it (the 4,104-byte request
/// file + sha256) fits in compute, and the stored request hash is exactly the file cp_verify must accept.
const MAX_PROMPT: u32 = 731;

#[test]
fn largest_prompt() {
    let mut h = setup();
    let prompt: Vec<u32> = (3_000..3_000 + MAX_PROMPT).collect();
    let cu_request = h.post(0, &prompt);
    assert_eq!(h.job(0).prompt_len as u32, MAX_PROMPT);
    let reply = vec![BUY, EOT];
    let p = h.prover.insecure_clone();
    let cu_attest = h.ok(vec![attest_ix(&h, &p.pubkey(), 0, reply.clone())], &[&p]);
    let want: [u8; 32] = Sha256::digest(fp_core::request_bytes(&prompt, &reply, &[EOT]).unwrap()).into();
    assert_eq!(h.job(0).request_hash, want);
    println!("largest prompt: {} tokens, compute units: request_decision {cu_request}, attest {cu_attest}", prompt.len());
}

// ---------------- the fp-agent roles (keeper, prover, verifier) ----------------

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

/// A cheating prover: an allowed reply, but a proof that isn't one.
struct ForgingProver;
impl fp_agent::prover::Prover for ForgingProver {
    fn prove(&mut self, _: &[u32], end: &[u32], _: usize, _: &[Vec<u32>]) -> fp_agent::Result<(Vec<u32>, Vec<u8>)> {
        Ok((vec![BUY, end[0]], b"trust me".to_vec()))
    }
}

fn store_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fp-agent-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// Honest prover, driven by fp-agent code: the prover answers the decision's job, the verifier
/// finds nothing to challenge, the keeper finalizes after the window; the operator executes the
/// proven BUY and the keeper returns the job's rent to the operator.
#[test]
fn agents_honest_decision() {
    use fp_agent::{keeper::AgentKeeper, proof::LocalStore, prover::{MockProver, ProverAgent}, verifier::{MockVerifier, VerifierAgent}, Action};
    let mut h = setup();
    let dir = store_dir("honest");
    let mut keeper = AgentKeeper { key: h.keeper.insecure_clone(), agent: h.agent, reclaim_from: 0 };
    let mut prover = ProverAgent { authority: h.prover.insecure_clone(), agent: h.agent, prover: Box::new(MockProver::fixed(vec![BUY])), store: Box::new(LocalStore::new(&dir)) };
    let mut verifier = VerifierAgent::new(h.members[0].insecure_clone(), h.agent, Box::new(MockVerifier), Box::new(LocalStore::new(&dir)), true);

    // No decision yet: nothing to do.
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![]);
    assert_eq!(prover.tick(&mut h).unwrap(), None);
    assert_eq!(verifier.tick(&mut h).unwrap(), None);

    h.request(0);
    assert_eq!(prover.tick(&mut h).unwrap(), Some(Action::Attest(0)));
    assert_eq!(prover.tick(&mut h).unwrap(), None, "already attested");
    assert_eq!(verifier.tick(&mut h).unwrap(), None, "valid proof: no challenge");
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![], "still inside the challenge window");
    let t = h.now();
    h.set_time(t + 1_801);
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![Action::Finalize(0)]);
    assert_eq!(h.job(0).status, status::FINAL);
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![], "the operator still has its execute window");

    let (op, pa) = (h.op.insecure_clone(), h.pool_auth.insecure_clone());
    let (uh, bh) = (h.usdc_hold, h.bonk_hold);
    h.ok(vec![h.ix_execute(0, uh, bh, 250 * USDC, 1_000, 1_000, None)], &[&op, &pa]);
    assert_eq!(h.decision(0).state, decision_state::EXECUTED);

    let job_key = h.job_pda(0);
    let rent = h.lamports(&job_key);
    let op0 = h.lamports(&op.pubkey());
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![Action::CloseJob(0)]);
    assert!(h.svm.get_account(&job_key).map_or(true, |a| a.lamports == 0), "job closed");
    assert_eq!(h.lamports(&op.pubkey()) - op0, rent, "the operator got the job's rent back");
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![], "nothing left to close");
}

/// Forged proof: the verifier challenges, two committee verifiers vote it down, and the keeper
/// closes the decision VOIDED and returns the job's rent. Only the requester (the agent, through
/// agent-vault) may close a registry job.
#[test]
fn agents_catch_forged_proof() {
    use fp_agent::{keeper::AgentKeeper, proof::LocalStore, prover::ProverAgent, verifier::{MockVerifier, VerifierAgent}, Action};
    let mut h = setup();
    let dir = store_dir("forged");
    let mut keeper = AgentKeeper { key: h.keeper.insecure_clone(), agent: h.agent, reclaim_from: 0 };
    let mut prover = ProverAgent { authority: h.prover.insecure_clone(), agent: h.agent, prover: Box::new(ForgingProver), store: Box::new(LocalStore::new(&dir)) };
    let mut v0 = VerifierAgent::new(h.members[0].insecure_clone(), h.agent, Box::new(MockVerifier), Box::new(LocalStore::new(&dir)), true);
    let mut v1 = VerifierAgent::new(h.members[1].insecure_clone(), h.agent, Box::new(MockVerifier), Box::new(LocalStore::new(&dir)), false);

    h.request(0);
    assert_eq!(prover.tick(&mut h).unwrap(), Some(Action::Attest(0)));
    assert_eq!(v1.tick(&mut h).unwrap(), None, "challenging is opt-in");
    assert_eq!(v0.tick(&mut h).unwrap(), Some(Action::Challenge(0)));
    assert_eq!(v0.tick(&mut h).unwrap(), Some(Action::Vote(0, false)));
    assert_eq!(v0.tick(&mut h).unwrap(), None, "one vote each");
    assert_eq!(v1.tick(&mut h).unwrap(), Some(Action::Vote(0, false)));
    assert_eq!(h.job(0).status, status::REJECTED);

    let k = h.keeper.insecure_clone();
    let direct = Instruction {
        program_id: REG,
        accounts: proof_registry::accounts::CloseJob { requester: k.pubkey(), job: h.job_pda(0), rent_to: k.pubkey() }.to_account_metas(None),
        data: proof_registry::instruction::CloseJob {}.data(),
    };
    h.fails(vec![direct], &[&k], reg_err(proof_registry::RegistryError::WrongRequester));
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![Action::CloseDecision(0), Action::CloseJob(0)]);
    assert_eq!(h.decision(0).state, decision_state::VOIDED);
}

/// The keeper's housekeeping: a job no prover answers expires (fee back to the operator) and its
/// decision closes VOIDED; a proven SELL the operator never executes closes SKIPPED once the
/// execute window passes. Each finished job's rent goes back to the operator.
#[test]
fn keeper_expires_and_skips() {
    use fp_agent::{keeper::AgentKeeper, Action};
    let mut h = setup();
    let mut keeper = AgentKeeper { key: h.keeper.insecure_clone(), agent: h.agent, reclaim_from: 0 };
    h.request(0);
    let op0 = h.lamports(&h.op.pubkey());
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![], "inside the attest window");
    let t = h.now();
    h.set_time(t + 1_801);
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![Action::Expire(0)]);
    assert_eq!(h.job(0).status, status::EXPIRED);
    assert_eq!(h.lamports(&h.op.pubkey()) - op0, FEE, "fee back to the operator");
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![Action::CloseDecision(0), Action::CloseJob(0)]);
    assert_eq!(h.decision(0).state, decision_state::VOIDED);

    h.decide(1, SELL);
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![], "the operator still has its execute window");
    let t = h.now();
    h.set_time(t + 601);
    assert_eq!(keeper.tick(&mut h).unwrap(), vec![Action::CloseDecision(1), Action::CloseJob(1)]);
    assert_eq!(h.decision(1).state, decision_state::SKIPPED);
}

/// The mock prover in "pick" mode (devnet, no GPU) answers with one of the agent's own allowed answers.
#[test]
fn mock_prover_picks_an_allowed_answer() {
    use fp_agent::{proof::LocalStore, prover::{MockProver, ProverAgent}, Action};
    let mut h = setup();
    let dir = store_dir("pick");
    let mut prover = ProverAgent { authority: h.prover.insecure_clone(), agent: h.agent, prover: Box::new(MockProver::pick()), store: Box::new(LocalStore::new(&dir)) };
    h.request(0);
    assert_eq!(prover.tick(&mut h).unwrap(), Some(Action::Attest(0)));
    let job = h.job(0);
    let body = &job.reply()[..job.reply_len as usize - 1];
    assert!([[BUY], [SELL], [HOLD]].iter().any(|a| a[..] == *body), "reply {body:?} is an allowed answer");
}
