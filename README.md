# Sworn

**AI agents sworn to their model.** [swornai.io](https://swornai.io)

Sworn is a verifiable AI agent network on Solana, built on Anthropic's FlashProve. GPU operators bond, serve
a committed model, and prove its replies. The flagship app on top is an AI-run vault whose every
trade decision provably came from the stated model (Llama 4 Maverick, public-weights commitment).

(This repo was called `flashprove-vault`. Program, crate and binary names are unchanged.)

Status: **MVP scaffold, tested in LiteSVM; FlashProve proven on real hardware.** Both programs run end
to end against a mock Jupiter and faked Pyth accounts. Step 0 on a rented H100 passed every
benchmark: the published Maverick commitment reproduced, the integer model answered 50/50 vault
prompts in format, and 25/25 vault decisions were proved and verified ([docs/phase-b-results.md](docs/phase-b-results.md)).
**Live on devnet** (2026-11-04): all three programs deployed, vault 2 `Hni9uuLCCzNDMqMVaKn4BgFfcQGxsAYkmEVnFj2rLfw6`
(addresses in `devnet/devnet.json`). The agents run the whole loop (snapshot from live Pyth → mock-proof
attest → challenge window → finalize → settle → execute through devnet-swap): vault 2's first epoch turned
100 test USDC into 80 USDC + 0.2087 SOL. Proofs on devnet are mock until a GPU prover is attached.
Vault 1 (`devnet/devnet-vault1.json`) traded 51 of 57 epochs. Its 240 s snapshot window was shorter
than devnet Pyth's ~306 s update interval, so 3-4 epochs in every 17 had no price in the window; vault 2
uses 450 s. Each finished epoch's job account (0.0239 SOL of rent) is closed by the keeper and the
rent goes back to whoever paid for the snapshot (`close_job`: only the requester may close, and the
vault only after the epoch is executed or voided); vault 1's 52 jobs returned 1.243 SOL.
`fp-devnet setup` builds it all; `devnet/run_agents.sh` runs the agents;
`fp-agent keeper --reclaim-only` closes a retired vault's finished jobs.

## Layout

| Path | What |
|---|---|
| `programs/proof-registry` | **Layer 1.** Models, prover bonds, jobs, attestations (the program computes the exact request-file hash `cp_verify` must accept), challenges, committee votes, slashing |
| `programs/proven-vault` | **Layer 2.** SOL/USDC vault: locked prompt template, on-chain prompt rendering from Pyth + balances, posts each epoch as a registry job, parses the final reply into a target weight, bounded Jupiter execution, USDC deposits, in-kind withdrawals |
| `crates/fp-core` | Pure Rust shared by both: request-file bytes, digit-token rendering, answer parsing, vault math |
| `tests/request_matches_spool.py` | Byte-for-byte check of fp-core's request files against FlashProve's own `spool.whole_reply` |
| `crates/fp-agent` | Off-chain agent: **keeper** (snapshot, finalize, expire, settle, execute, void), **prover** (mock, or `--prover-cmd` that runs the GPU box script), **verifier** (mock, or real `cp_verify` with FlashProve's acceptance rule; challenges, votes, times out stuck disputes). One `Chain` trait, so it runs over RPC (`--features rpc` binary) or LiteSVM |
| `crates/e2e` | LiteSVM end-to-end tests: both compiled programs, faked Pyth accounts, mock Jupiter, plus the agent roles driven against them |
| `tests/mock-jupiter` | TEST ONLY: deployed at Jupiter v6's id in LiteSVM. Honest swap, or a malicious one |
| `step0/` | Step-0 benchmarks: tokenizer + calibration-set scripts (`fetch_inputs.py`, `check_digits.py`, `make_vault_prompts.py`), WSL scripts (`wsl/`: verifier build and timings, SSH key, `box.sh` to drive the GPU box), GPU-box scripts (`box/`). Runbook: `docs/phase-b-runbook.md` |
| `docs/` | Research context, step-0 benchmark plan, MVP design |
| `FlashProve/` | Upstream clone (v0.16.0, Apache 2.0), not tracked |

## Commands

```bash
cargo test -p fp-core
python -I tests/request_matches_spool.py
env -u CARGO_TARGET_DIR anchor build
env -u CARGO_TARGET_DIR cargo build-sbf --manifest-path tests/mock-jupiter/Cargo.toml
cargo test -p fp-e2e -- --nocapture --test-threads 1
```

End-to-end tests (`crates/e2e/tests/flow.rs`):

| Test | Covers |
|---|---|
| `full_epoch` | snapshot → on-chain prompt equals off-chain render → attest → stored hash equals sha256 of the FlashProve request file → finalize → settle (100% SOL) → execute clamped to +20%, with three bad routes rejected first (2% short = `Slippage`, overspend = `TradeTooBig`, takes vault account ownership = `RouteTampered`) → in-kind withdrawal |
| `guards_and_dispute` | oracle update outside window, past/future epoch index, wide confidence, deposit while open, wrong prover, reply without end token, challenge, non-member/double vote, 2-of-3 reject → prover slashed 50% to challenger → epoch voided → deposits reopen |
| `unknown_answer_holds` | a reply not in the answer table settles as HOLD |
| `dispute_timeout` | a challenge the committee never settles is voided after `dispute_secs`: no slash, challenger bond and fee refunded, prover bond unlocked, vault holds |
| `agents_honest_epoch` | agent code only: keeper snapshots → prover attests → verifier finds nothing → keeper finalizes, settles, executes via mock swap |
| `agents_catch_forged_proof` | a prover posts a fake proof → verifier challenges and votes → second committee verifier votes → rejected → keeper settles as HOLD |
| (in setup) | first deposit below `min_first_deposit` refused; `DEAD_SHARES` locked in a never-signing PDA's account. In `full_epoch`: the escrowed job fee is paid to the prover on finalize. In `guards_and_dispute`: refunded on reject |
| `near_full_window` | 961-token prompt: snapshot **80k CU**, attest **27.5k CU** (limit 1.4M) |

`anchor build` needs `CARGO_TARGET_DIR` unset, because this machine sets it globally to
`D:\cargo-target`. Program keypairs live in `target/deploy/` (ignored by git). Back them up, since
they fix the program IDs.

## Running the agent

```bash
cargo build -p fp-agent --features rpc --release
fp-agent keeper   --rpc URL --keypair keeper.json --vault VAULT --price PYTH_PRICE_ACCOUNT
fp-agent prover   --rpc URL --keypair prover.json --vault VAULT --store ./proofs --mock-answer <answer token ids>
fp-agent verifier --rpc URL --keypair member.json --vault VAULT --store ./proofs --mock --challenge
```

Real mode: the prover takes `--prover-cmd PROG [ARGS..] --`, a script on the GPU box. The
contract is in `crates/fp-agent/src/prover.rs` (prompt ids in → `reply.ids` + `proof` out). The
verifier takes `--cp-verify bin/cp_verify --config DIR --ivk DIR`. It refuses to judge unless
those files hash to the registered `config_hash` / `ivk_key_hash`.

Not done yet: an Arweave/Shadow Drive proof store (`LocalStore` is a shared directory for now);
the GPU-box prover script; a real Jupiter route builder. Jupiter isn't on devnet, so a devnet vault
needs a configurable swap program.

## Epoch flow

```
vault.snapshot ──CPI──▶ registry.post_job        (prompt built on-chain, vault PDA = requester)
        prover (off-chain): integer model → cp_prove → upload proof
registry.attest                                   (stores reply + sha256 of the 4,104-byte request)
registry.challenge → registry.vote (M-of-N)       (or registry.finalize after the window)
vault.settle                                      (reply → target SOL %, anything else = HOLD)
vault.execute ──CPI──▶ Jupiter                    (program-bounded size, slippage vs Pyth)
```
