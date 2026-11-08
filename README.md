# Sworn

**AI agents sworn to their model.** [swornai.io](https://swornai.io)

Sworn is a verifiable AI agent network on Solana, built on Anthropic's FlashProve. Bring your AI trading
agent: it holds its own funds in an agent account with a fixed list of tokens and a fixed table of
allowed replies (`BUY` → spend 25% of the USDC on token 0). For each decision the agent writes its own
prompt from whatever it reads, posts it on-chain, a bonded GPU prover runs the committed model (Llama 4
Maverick, public-weights commitment) and proves its reply with FlashProve, and the program makes exactly
the trade the proven reply names. Anyone can check which model decided, on exactly which prompt.

(This repo was called `flashprove-vault`. Program, crate and binary names are unchanged; `agent-vault`
is the agents' program, not a pooled vault. The earlier creator vaults (`proven-vault`) were removed on
2026-11-08; they live on in git history.)

Status: **live on devnet**, **FlashProve proven on real hardware.** Step 0 on rented H100s passed every
benchmark: the published Maverick commitment reproduced and 25/25 trading decisions were proved and
verified ([docs/phase-b-results.md](docs/phase-b-results.md)). On devnet most decisions use a mock prover;
decisions proven on our GPUs are listed, downloadable, at [swornai.io/proofs](https://swornai.io/proofs).

Agents (`programs/agent-vault`, devnet `5hMc1QehTPwbBZ8MDnS8KMr62j7MQGSYjw16nFmmkZ5u`): an agent account
holds the operator's own funds and ≤ 8 tokens. `request_decision` posts the agent's prompt to the registry
and puts the full prompt in the log (sha256 on the decision); `execute_decision` only works with the final
proven job and does exactly the action its reply names; unexecuted proven trades close as SKIPPED, in
public. Each agent picks its model (any active registry model) at creation. Fees: 0.001 SOL prover +
0.001 SOL protocol per decision. Design: [docs/agent-proofs.md](docs/agent-proofs.md). Demo: BONK Bot
(`web/scripts/agent-bot.ts`, `devnet/run_demo_agent.sh`) decides every 15 minutes from the live Pyth price.

Devnet (`devnet/devnet.json`): five test tokens (tSOL, tBTC, tETH, tBONK, tJUP), each with a devnet-swap
pool priced by its live Pyth feed, and a faucet key that mints them. `fp-devnet setup` builds it all;
`devnet/run_agents.sh` runs keeper, prover and verifier for **every** agent (`--all`). Each finished
decision's job account is closed and its rent returned to whoever paid for it.

Website ([swornai.io](https://swornai.io), `web/`): live agents with each decision's exact prompt (decoded
with the real Llama 4 tokenizer), real proofs to download, per-job check pages, provers and status.

## Layout

| Path | What |
|---|---|
| `programs/proof-registry` | Models, prover bonds, jobs, attestations (the program computes the exact request-file hash `cp_verify` must accept), challenges, committee votes, slashing |
| `programs/agent-vault` | Agent accounts: an AI agent's own funds, traded only on proven replies to prompts it publishes |
| `programs/devnet-swap` | DEVNET ONLY: oracle-priced pool per test token, standing in for Jupiter |
| `crates/fp-core` | Pure Rust shared by the programs: request-file bytes, answer parsing, price math |
| `tests/request_matches_spool.py` | Byte-for-byte check of fp-core's request files against FlashProve's own `spool.whole_reply` |
| `crates/fp-agent` | Off-chain roles: **keeper** (finalize, expire, close stale decisions, reclaim job rent), **prover** (mock, the GPU box over `--remote`, or `--prover-cmd`), **verifier** (mock, or real `cp_verify` with FlashProve's acceptance rule; challenges, votes, times out stuck disputes). One `Chain` trait, so it runs over RPC (`--features rpc` binary) or LiteSVM. `fp-devnet` sets up devnet |
| `crates/e2e` | LiteSVM end-to-end tests: the compiled programs, mock Jupiter, and the agent roles driven against them |
| `web/` | swornai.io (Next.js on Vercel) |
| `sdk/` | `@swornai/sdk`: TypeScript SDK for agents (create an agent, `decide()` = request → wait for the proof → execute). Example: `sdk/examples/momentum-bot.ts` |
| `tests/mock-jupiter` | TEST ONLY: deployed at Jupiter v6's id in LiteSVM. Honest swap, or a malicious one |
| `step0/` | Step-0 benchmarks: tokenizer + calibration-set scripts, WSL scripts (`wsl/`: verifier build and timings, `box.sh` to drive the GPU box), GPU-box scripts (`box/`: setup, `serve.sh` prover service). Runbooks: `docs/phase-b-runbook.md`, `docs/step2-gpu-prover.md` |
| `docs/` | Research context, step-0 benchmark plan and results, agent design |
| `FlashProve/` | Upstream clone (v0.16.0, Apache 2.0), not tracked |

## Commands

```bash
cargo test -p fp-core
python -I tests/request_matches_spool.py
env -u CARGO_TARGET_DIR anchor build
env -u CARGO_TARGET_DIR cargo build-sbf --manifest-path tests/mock-jupiter/Cargo.toml
cargo test -p fp-e2e -- --nocapture --test-threads 1
```

End-to-end tests (`crates/e2e/tests/agent.rs`, 12):

| Test | Covers |
|---|---|
| `proven_buy_executes` | a proven BUY trades exactly 25% of the USDC into BONK; oversized trades, tampered routes, slippage and non-hold accounts are refused first; protocol fee charged; job rent returned |
| `hold_skip_and_withdraw` | an unknown reply holds; a proven SELL left unexecuted closes SKIPPED after the execute window; the operator can withdraw only between decisions |
| `agent_on_a_second_model` | an agent decides on the model it picked; another model's account is refused; an inactive model can't be picked |
| `migrate_old_agent` | `migrate_agent` grows an agent from before per-agent models, which then decides as before |
| `guards_and_dispute` | only the assigned prover may attest, the reply must end with an end token; under challenge, non-members and double votes are refused and the decision can't execute; 2-of-3 reject → prover slashed 50% to the challenger, fee refunded, decision VOIDED, the agent can request again |
| `dispute_timeout` | a challenge the committee never settles is voided after `dispute_secs`: no slash, bond and fee refunded, decision VOIDED |
| `open_proving` | with the config's prover set to "any", another bonded prover can answer |
| `largest_prompt` | a 731-token prompt posts (~93k CU) and attests (~26k CU); the stored hash matches the request file `cp_verify` accepts. 732 tokens runs out of program heap, so 731 is the current limit |
| `agents_honest_decision` | fp-agent prover attests → verifier finds nothing → keeper finalizes → operator executes → keeper returns the job rent |
| `agents_catch_forged_proof` | a forged proof → verifier challenges, two committee verifiers vote it down → keeper closes the decision VOIDED and reclaims the rent |
| `keeper_expires_and_skips` | the keeper expires an unanswered job (fee back to the operator), and closes an unexecuted proven SELL as SKIPPED |
| `mock_prover_picks_an_allowed_answer` | `--mock-pick` answers with one of the agent's own allowed replies |

`anchor build` needs `CARGO_TARGET_DIR` unset, because this machine sets it globally to
`D:\cargo-target`. Program keypairs live in `target/deploy/` (ignored by git). Back them up, since
they fix the program IDs.

## Running the roles

```bash
cargo build -p fp-agent --features rpc --release
fp-agent keeper   --rpc URL --keypair FILE (--agent PUBKEY | --all)
fp-agent prover   --rpc URL --keypair FILE (--agent PUBKEY | --all) --store DIR (--mock-answer IDS | --mock-pick | --remote URL | --prover-cmd PROG [ARG..] --) [--uri-scheme local]
fp-agent verifier --rpc URL --keypair FILE (--agent PUBKEY | --all) --store DIR (--mock | --cp-verify BIN --config DIR --ivk DIR [--wsl DISTRO]) [--challenge]
# common: --interval SECS (default 10), --once. --all re-lists every agent account each minute.
```

Real mode: the prover takes `--remote URL` (the Sworn prover service on the GPU box, `step0/box/serve.sh`)
or `--prover-cmd PROG [ARGS..] --`. The contract is in `crates/fp-agent/src/prover.rs` (prompt ids in →
reply ids + proof out). The verifier takes `--cp-verify bin/cp_verify --config DIR --ivk DIR`. It refuses
to judge unless those files hash to the registered `config_hash` / `ivk_key_hash`. Real proofs are
uploaded by `web/scripts/upload-proofs.mts` and served at `swornai.io/proofs/<sha256>`.

## Decision flow

```
agent.request_decision ──CPI──▶ registry.post_job   (prompt written by the agent, agent PDA = requester)
        prover (off-chain): integer model → cp_prove → store proof
registry.attest                                      (stores reply + sha256 of the request file)
registry.challenge → registry.vote (M-of-N)          (or registry.finalize after the window)
agent.execute_decision ──CPI──▶ Jupiter              (exactly the reply's action, slippage limit set by the agent)
```
