# flashprove-vault

A verifiable AI agent network on Solana, built on Anthropic's FlashProve. GPU operators bond, serve
a committed model, and prove its replies. The flagship app on top is an AI-run vault whose every
trade decision provably came from the stated model (Llama 4 Maverick, public-weights commitment).

Status: **MVP scaffold, tested in LiteSVM.** Both programs run end to end against a mock Jupiter
and faked Pyth accounts. Nothing has run on devnet or a GPU yet.

## Layout

| Path | What |
|---|---|
| `programs/proof-registry` | **Layer 1.** Models, prover bonds, jobs, attestations (the program computes the exact request-file hash `cp_verify` must accept), challenges, committee votes, slashing |
| `programs/proven-vault` | **Layer 2.** SOL/USDC vault: locked prompt template, on-chain prompt rendering from Pyth + balances, posts each epoch as a registry job, parses the final reply into a target weight, bounded Jupiter execution, USDC deposits, in-kind withdrawals |
| `crates/fp-core` | Pure Rust shared by both: request-file bytes, digit-token rendering, answer parsing, vault math |
| `tests/request_matches_spool.py` | Byte-for-byte check of fp-core's request files against FlashProve's own `spool.whole_reply` |
| `crates/e2e` | LiteSVM end-to-end tests: both compiled programs, faked Pyth accounts, mock Jupiter |
| `tests/mock-jupiter` | TEST ONLY: deployed at Jupiter v6's id in LiteSVM. Honest swap, or a malicious one |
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
| (in setup) | first deposit below `min_first_deposit` refused; `DEAD_SHARES` locked in a never-signing PDA's account. In `full_epoch`: the escrowed job fee is paid to the prover on finalize. In `guards_and_dispute`: refunded on reject |
| `near_full_window` | 961-token prompt: snapshot **80k CU**, attest **27.5k CU** (limit 1.4M) |

`anchor build` needs `CARGO_TARGET_DIR` unset, because this machine sets it globally to
`D:\cargo-target`. Program keypairs live in `target/deploy/` (ignored by git). Back them up, since
they fix the program IDs.

## Epoch flow

```
vault.snapshot ──CPI──▶ registry.post_job        (prompt built on-chain, vault PDA = requester)
        prover (off-chain): integer model → cp_prove → upload proof
registry.attest                                   (stores reply + sha256 of the 4,104-byte request)
registry.challenge → registry.vote (M-of-N)       (or registry.finalize after the window)
vault.settle                                      (reply → target SOL %, anything else = HOLD)
vault.execute ──CPI──▶ Jupiter                    (program-bounded size, slippage vs Pyth)
```
