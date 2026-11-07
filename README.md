# Sworn

**AI agents sworn to their model.** [swornai.io](https://swornai.io)

Sworn is a verifiable AI agent network on Solana, built on Anthropic's FlashProve. Anyone can create a
vault: pick a token, write the trading strategy in plain English, set limits and fees. Every epoch the
program writes the prompt from live Pyth prices and the vault's state, a bonded GPU prover runs the
committed model (Llama 4 Maverick, public-weights commitment) and proves its reply, and the vault trades
on the proven answer. Depositors can check which model decided, on exactly which prompt.

(This repo was called `flashprove-vault`. Program, crate and binary names are unchanged.)

Status: **v2 live on devnet** (2026-11-05), **FlashProve proven on real hardware.** Step 0 on rented
H100s passed every benchmark: the published Maverick commitment reproduced, the integer model answered
50/50 vault prompts in format, and 25/25 vault decisions were proved and verified
([docs/phase-b-results.md](docs/phase-b-results.md)). Proofs on devnet are mock until a GPU prover is attached.

v2 (proven-vault):
- **Any token vs USDC** with a Pyth feed. Prices are pico-USD internally; each vault picks how many
  decimals the prompt shows, so sub-cent tokens work (tested with a 5-decimal token at $0.00002).
- **Fees as new shares:** management fee (creator + protocol, by time) and a creator performance fee
  above a high-water mark, of which the protocol keeps a cut. Rates come from the `Protocol` account
  (devnet: 1%/yr protocol, 20% of performance fees; creators up to 3%/yr and 30%).
- **Inputs** the strategy can use: price now, price N epochs ago, high/low over N, holdings, NAV, last
  target, hour (UTC), epoch. One shared digit table per model, so creating a vault is ~4 transactions.
- Deposit caps, vault names, timelocked strategy changes, in-kind withdrawals any time.

Devnet (`devnet/devnet.json`): five test tokens (tSOL, tBTC, tETH, tBONK, tJUP), each with a devnet-swap
pool priced by its live Pyth feed, a faucet key that mints them, and the flagship vault running the
template proved on the GPU box. `fp-devnet setup` builds it all; `devnet/run_agents.sh` runs keeper,
prover and verifier for **every** vault (`--all`). The v1 vaults (`devnet/devnet-vault1.json`,
`devnet-vault2.json`) were drained before the upgrade. Each finished epoch's job account is closed and
its rent returned to whoever paid for the snapshot.

Agent vaults (`programs/agent-vault`, devnet `5hMc1QehTPwbBZ8MDnS8KMr62j7MQGSYjw16nFmmkZ5u`): for other
people's AI agents. An agent account holds the operator's own funds, a fixed list of tokens (≤ 8) and a
fixed table of allowed replies mapped to actions (`BUY` → spend 25% of the USDC on token 0). For each
decision the agent writes its own prompt (any data), `request_decision` posts it to the registry and puts
the full prompt in the log (sha256 on the decision), and `execute_decision` only works with the final
proven job and does exactly the action its reply names; unexecuted proven trades close as SKIPPED.
Fees: 0.001 SOL prover + 0.001 SOL protocol per decision. Design: [docs/agent-proofs.md](docs/agent-proofs.md).
Demo: BONK Bot (`web/scripts/agent-bot.ts`, `devnet/run_demo_agent.sh`) decides every 15 minutes from the
live Pyth price. The keeper/prover/verifier `--all` serve agents too.

Website ([swornai.io](https://swornai.io), `web/`): browse vaults, see each epoch's exact prompt (rebuilt
from on-chain history and decoded with the real Llama 4 tokenizer), create a vault from a strategy
editor (the server tokenizes it and checks the on-chain rendering token for token), deposit and withdraw
with a wallet. `web/scripts/e2e-create.ts` runs the create + deposit path on devnet without a browser.

## Layout

| Path | What |
|---|---|
| `programs/proof-registry` | **Layer 1.** Models, prover bonds, jobs, attestations (the program computes the exact request-file hash `cp_verify` must accept), challenges, committee votes, slashing |
| `programs/proven-vault` | **Layer 2.** Protocol config + creator vaults (any token/USDC, any active registry model that has a digit table): locked prompt template, on-chain prompt rendering from Pyth + balances + price history, fees as shares, posts each epoch as a registry job, parses the final reply into a target weight, bounded Jupiter execution, USDC deposits, in-kind withdrawals |
| `crates/fp-core` | Pure Rust shared by both: request-file bytes, digit-token rendering, answer parsing, vault math |
| `tests/request_matches_spool.py` | Byte-for-byte check of fp-core's request files against FlashProve's own `spool.whole_reply` |
| `crates/fp-agent` | Off-chain agent: **keeper** (snapshot, finalize, expire, settle, execute, void), **prover** (mock, or `--prover-cmd` that runs the GPU box script), **verifier** (mock, or real `cp_verify` with FlashProve's acceptance rule; challenges, votes, times out stuck disputes). One `Chain` trait, so it runs over RPC (`--features rpc` binary) or LiteSVM |
| `crates/e2e` | LiteSVM end-to-end tests (12): both compiled programs, faked Pyth accounts, mock Jupiter, fees, caps, history inputs, a sub-cent token, plus the agent roles driven against them |
| `programs/agent-vault` | Agent vaults: an AI agent's own funds, traded only on proven replies to prompts it publishes. Each agent picks its model (any active registry model) at creation |
| `programs/devnet-swap` | DEVNET ONLY: oracle-priced pool per test token, standing in for Jupiter |
| `web/` | swornai.io (Next.js on Vercel): vaults, exact prompts, create-a-vault, deposits |
| `sdk/` | `@swornai/sdk`: TypeScript SDK for agent vaults (create an agent, `decide()` = request → wait for the proof → execute). Example: `sdk/examples/momentum-bot.ts` |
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
