# MVP — provable AI vault on Solana (Anchor layout sketch)

> **Update (scaffolded):** the code splits this into two programs. `proof-registry` holds Model,
> Prover, Job (prompt + reply + request hash), Challenge, and committee votes. `proven-vault` holds
> Vault, Template, Tables, and Epoch, and posts each epoch's prompt to the registry by CPI. Other
> apps can then reuse the registry and its provers. Changes from the sketch below: snapshots are
> allowed only for the *current* epoch (stops grinding across skipped epochs), and the share-mint
> authority is a separate PDA from the vault PDA that signs swaps.

Scope: **one Anchor program**, one SOL/USDC vault, one bonded prover (us, on a rented H100), one
decision per day, a small verifier committee settling disputes. No proof is verified on-chain. The
program pins *what* must be proved and settles disagreements about it.

Inputs from step 0 (see `step0-benchmark-plan.md`):
- Model = Llama 4 Maverick, published **public-weights** commitment, policy **exact match**, window
  **T = 1,024** tokens.
- A request file is `1,024 × u32 token ids ‖ u32 r ‖ u32 e`, little-endian (**4,104 bytes**), with
  filler token 0. A proof matches exactly one request file. A whole reply of R tokens after a P-token
  prompt uses `r = P−1`, `e = P+R−1`. The token file `y` is 4 zero bytes when `P+R ≤ 1024`.

---

## Key idea: the program builds the prompt itself

Because a request file is just token IDs, the program can **assemble the request on-chain** from a
locked template and the snapshot numbers, then `sha256` it (4 KB costs little compute). Then:

- Nobody has to trust an off-chain prompt builder. The request hash is computed by the program.
- A challenger rebuilds the exact same bytes from account data, fetches the proof by its hash, runs
  `cp_verify`, and is done.

Numbers go into the prompt through a **number table**: the token ID for each string `"0"`…`"999"`
(4 KB, written once). Step 0 must check that Llama 4 tokenizes each of them as one token. If it
doesn't, fall back to single-digit tokens, accepting that the model reads them less naturally.

Answers come out through an **answer table**: a short list of allowed reply token sequences → actions.
For example, the reply `"40"` + `<|eot|>` means "target 40% SOL". Anything else parses as `HOLD`.
Grammar masking can't be used, because it breaks exact match.

---

## Accounts

```rust
/// One per committed model. Write-once.
#[account]
pub struct Model {
    pub commitment_id: [u8; 32],      // c7982f8a… (published Maverick public-weights ID)
    pub config_hash: [u8; 32],        // sha256(policy.txt ‖ KL.bin ‖ layout.txt): pin the 3 config files
    pub ivk_key_hash: [u8; 32],       // sha256(ivk/key.bin), so challengers fetch the right one
    pub weights_manifest_hash: [u8; 32], // sha256(examples/maverick/weights.sha256)
    pub flashprove_version: [u8; 16], // "0.16.0": verifier build to use
    pub window: u16,                  // 1024
    pub policy: Policy,               // Exact (clipped-gap not accepted in MVP)
    pub end_tokens: [u32; 4],         // from generation_config.json
    pub files_uri: [u8; 64],          // Arweave id of a tarball of config + ivk
    pub bump: u8,
}
// PDA: ["model", commitment_id]

/// Locked prompt. Written in chunks, then frozen.
#[account]
pub struct Template {
    pub vault: Pubkey,
    pub version: u16,
    pub frozen: bool,
    pub hash: [u8; 32],               // sha256 of everything below, set at freeze
    pub segments: Vec<Segment>,       // Literal(Vec<u32>) | Slot(SlotKind)   (≤ ~900 tokens total)
    pub max_reply: u8,                // e.g. 8 tokens; P + max_reply ≤ 1024 enforced at freeze
}
pub enum SlotKind { SolPrice, SolPct, UsdcPct, Change24hBps, NavUsd, EpochIndex /* … */ }
// PDA: ["template", vault, version]

/// "0".."999" → token id (4 KB) + allowed answers.
#[account(zero_copy)]
pub struct Tables {
    pub number_tokens: [u32; 1000],
    pub answers: [Answer; 32],        // { tokens: [u32; 4], len: u8, target_sol_bps: u16 }
}
// PDA: ["tables", template]

#[account]
pub struct Vault {
    pub admin: Pubkey,                // timelocked powers only
    pub model: Pubkey,
    pub template: Pubkey,
    pub pending_template: Option<(Pubkey, i64)>, // (new template, earliest apply time)
    pub share_mint: Pubkey,           // authority = vault PDA
    pub usdc_vault: Pubkey, pub sol_vault: Pubkey, // token accounts owned by vault PDA (wSOL)
    pub pyth_sol_usd: [u8; 32],       // feed id
    pub prover: Pubkey, pub prover_bond: u64,
    pub committee: [Pubkey; 5], pub threshold: u8,
    pub epoch_secs: u32,              // 86_400
    pub attest_deadline_secs: u32,    // e.g. 1_800 after snapshot
    pub challenge_secs: u32,          // e.g. 3_600
    pub execute_deadline_secs: u32,   // e.g. 3_600 after window; else void
    pub max_move_bps: u16,            // max change in SOL weight per epoch (e.g. 2_000)
    pub max_slippage_bps: u16,        // vs Pyth at execution (e.g. 100)
    pub price_round_bps: u16,         // snapshot rounding (see "grinding" below)
    pub next_epoch: u64,
    pub deposits_open: bool,
    pub bump: u8,
}
// PDA: ["vault", admin, vault_id]

#[account]
pub struct Epoch {
    pub vault: Pubkey,
    pub index: u64,
    pub state: EpochState,            // Snapshotted → Attested → (Challenged) → Final → Executed | Voided
    pub snapshot_ts: i64,
    pub snap: Snapshot,               // rounded price, balances, weights, NAV (≈100 bytes)
    pub prompt_len: u16,              // P
    pub reply: [u32; 8], pub reply_len: u8, // R (end token included)
    pub request_hash: [u8; 32],       // sha256 of the 4,104-byte request file
    pub proof_sha256: [u8; 32],
    pub proof_uri: [u8; 64],          // Arweave / Shadow Drive id of the 18.8 MB proof
    pub attested_ts: i64,
    pub action: Action,               // Hold | Target { sol_bps }
    pub bump: u8,
}
// PDA: ["epoch", vault, index]

#[account]
pub struct Challenge {
    pub epoch: Pubkey,
    pub challenger: Pubkey,
    pub bond: u64,
    pub votes_valid: u8, pub votes_invalid: u8,
    pub voted: u8,                    // bitmask over committee
    pub resolved: bool,
}
// PDA: ["challenge", epoch]
```

## Instructions

**Setup (admin, then frozen)**

| ix | does | checks |
|---|---|---|
| `register_model` | creates `Model` | write-once; anyone can re-derive `commitment_id` from public weights + seed |
| `init_vault` | creates `Vault`, share mint, token accounts | params within sane bounds |
| `write_template(offset, segments)` / `write_tables(chunk)` | fills in chunks | `!frozen` |
| `freeze_template` | sets `hash`, `frozen = true` | P + max_reply ≤ 1024; every slot renders to ≤ N tokens |
| `propose_template` / `apply_template` | swap prompt | `apply` only after timelock ≥ 2 epochs, so depositors can exit first |
| `set_committee`, `set_prover` | — | same timelock |

**Depositors**

| ix | does |
|---|---|
| `deposit(usdc)` | mints shares at NAV (Pyth, conf-checked). **Blocked while an epoch is between `snapshot` and `execute`**, because the decision becomes public before execution and could be traded against |
| `withdraw(shares)` | **in-kind** pro-rata SOL + USDC. Always open. No NAV gaming, guaranteed exit |

**Epoch loop (permissionless except `attest` and `vote`)**

| ix | who | does |
|---|---|---|
| `snapshot` | anyone, once `now ≥ last + epoch_secs` | reads Pyth `PriceUpdateV2` (feed id, staleness, conf), **rounds** price to `price_round_bps`, records balances/weights/NAV, renders `P` from the template, creates `Epoch` |
| `attest(reply, proof_sha256, proof_uri)` | bonded `prover`, before `attest_deadline` | builds request = prompt ‖ reply ‖ 0-fill to 1024 ‖ `r=P−1` ‖ `e=P+R−1`, stores `request_hash`, checks reply ends with an end token, parses `action` via `answers` (unknown → `Hold`) |
| `challenge` | anyone with bond, before `attested_ts + challenge_secs` | opens `Challenge`, pauses the epoch |
| `vote(valid: bool)` | committee member | M-of-N settles: invalid → prover bond slashed (part to challenger), epoch `Voided`; valid → challenger bond to vault/prover |
| `finalize` | anyone, after the window with no open challenge | `Attested → Final` |
| `execute(jupiter accounts…)` | anyone (keeper), before `execute_deadline` | trade size = (target − current weight), clamped by `max_move_bps`; CPI Jupiter with vault PDA as signer; **post-check** received ≥ Pyth-implied × (1 − `max_slippage_bps`) |
| `expire` | anyone | no attestation by deadline → `Voided` (= HOLD) and a missed-epoch penalty on the prover bond |

## What a challenger (or committee member) runs

```
1. read Epoch + Template + Tables + Model from chain
2. rebuild the 4,104-byte request file → sha256 must equal Epoch.request_hash
3. download proof from proof_uri → sha256 must equal Epoch.proof_sha256 (missing = invalid)
4. ( ulimit -v 8388608; timeout 600 bin/cp_verify CONFIG IVK req y proof -id <Model.commitment_id> )
5. valid only if: exit 0, last line exactly YES, covered: r/e match, policy=exact, sh=8,
   tokens= equals Epoch.reply, proof of work: up to 32 bits
```

Write this as one small `verifier-bot` script (TypeScript or Python) that watches `Attested`
epochs and calls `challenge`/`vote`. It needs a 4-vCPU, 8 GB VM, not a GPU.

## Timeline of one epoch (daily)

```
t0          snapshot  (prompt fixed, request bytes computable by anyone)
t0+~5 min   prover: integer-model generate (0.6 s/token measured on a 3-token prompt; a ~950-token
            prompt is slower, so measure in step-0 B3) + cp_prove batch-of-1 (~60 s) + upload
t0+≤30 min  attest deadline
+60 min     challenge window (verify itself takes ~1 min; the rest is slack for humans/bots)
+≤60 min    execute window (keeper → Jupiter)
```

---

## Known problems and how the MVP handles them

| Problem | MVP answer |
|---|---|
| **Snapshot grinding.** Pyth pull updates let the caller choose among several valid prices, which changes the prompt and possibly the decision | Round the price (`price_round_bps`, e.g. 50 bps) so nearby updates render identical tokens. Require `publish_time ∈ [epoch_start, epoch_start + 20 s]` |
| **Decision is public before execution.** Anyone with an H100 can compute it at `t0`, and everyone sees it at `attest` | Small `max_move_bps`, Pyth-bounded slippage, deposits frozen during the epoch. Later: split execution into several TWAP chunks |
| **Selective withholding.** The prover skips epochs it dislikes | Missed epoch = HOLD + penalty. Later: permissionless provers, so anyone can attest |
| Committee is trusted in the MVP | Say so plainly in the UI. Path: staked committee → interactive bisection → Groth16-wrapped proof checked with `alt_bn128` syscalls |
| Template could be swapped to steer the model | Template frozen. Swaps behind a timelock longer than the in-kind exit |
| Model emits junk | Unknown reply → HOLD. Track the format-follow rate (step-0 B4) |
| 1,024-token context | Template ≈ 900 tokens max, snapshot ≈ 30–60 tokens of numbers, reply ≤ 8 |
| "AI made the call" ≠ "good call" | Out of scope. Show the decision history and backtest publicly |
| Llama 4 licence | Weights under Meta's Llama 4 Community License. Read its commercial terms before launch |

## Rough compute/size budget

- `attest`: render ~1,000 u32s + `sol_sha256` over 4,104 bytes + parse. Well under 200k CU.
- `Template` ≈ 4.5 KB, `Tables` ≈ 4.3 KB, `Epoch` ≈ 400 B, `Model` ≈ 250 B.
- `execute`: the Jupiter CPI needs address lookup tables and a v0 transaction. Budget ~400k CU.

## Build order

1. Program: `Model`, `Template`/`Tables`, `snapshot`, `attest` with request building, plus a
   **byte-for-byte test** that the on-chain request equals `integrations/spool.py make-request` output.
2. Prover runner (off-chain): watch `Snapshotted` → rebuild request → integer model → `cp_prove` →
   upload → `attest`.
3. `verifier-bot` + `challenge`/`vote`.
4. Deposits/withdrawals + `execute` (Jupiter CPI) last. Run on devnet with a mock answer until the
   GPU path works.
