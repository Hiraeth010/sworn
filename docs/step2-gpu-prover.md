# Step 2: a real GPU prover for the devnet vaults

Goal: devnet vault decisions come from Llama 4 Maverick (the committed integer model) with real
FlashProve proofs, checked by a real `cp_verify` on the PC, instead of the mock prover.

## What runs where

```text
GPU box (rented)                                      PC (Windows + WSL)
  sworn_prover.py  GPU 0  integer model, HTTP 127.0.0.1:8787  <--ssh tunnel--  fp-agent prover --remote
  cp_prove -spool  GPU 1  batches of up to 8                                   fp-agent verifier --cp-verify (WSL)
```

- `step0/box/sworn_prover.py` keeps the integer model loaded (the 20-minute load happens once),
  answers each prompt greedily, builds the request file with FlashProve's own `spool.py
  make-request`, queues it for `cp_prove`, and serves the proof when it's ready. Same prompt twice →
  same job (the agent may retry).
- `step0/box/serve.sh start` starts both, runs one warm-up job, checks that proof with
  `check_proof.py`, and prints `SERVE READY`. `status` and `stop` do what they say (`stop` lets
  `cp_prove` finish its batch and wipe its secrets).
- The agent's `RemoteProver` posts the job, polls, downloads the proof (~19 MB), stores it under
  `devnet/proofs/`, and attests on-chain with URI `sworn:<sha256>`. Settle copies the proof's sha256
  and URI into the epoch, so the site can mark each epoch as a real proof or a simulated one.
- The verifier runs the real `cp_verify` (built in WSL at `~/FlashProve/bin/cp_verify`) through
  `devnet/cp_verify_wsl.sh`, against the public files from Phase B (`step0/results/results/sample/`),
  whose hashes are the ones registered on-chain.

Tested without a GPU: `step0/box/standin/` replaces the integer model and `cp_prove` with stand-ins
(answer "0", mock proof), so the HTTP service, FlashProve's `spool.py`, the agent client and the
on-chain flow ran end to end on devnet.

## Machine and cost

The model service (~213 GiB host RAM) and `cp_prove` (~235–298 GB) run at the same time, so the box
needs ~520 GB+ of RAM: **Lambda 4x H100 SXM** (885 GiB, $16.36/h at Phase B prices). The 2x H100
box doesn't have the RAM for both at once.

| Part | Time | Cost at $16.36/h |
|---|---|---|
| Setup, build, weights (`hf download`), checksums, fit, commit | ~1.5 h | ~$25 |
| Model load + warm-up proof | ~25 min | ~$7 |
| Serving | per hour | $16.36 |

A 4-hour session (about 2 h serving) is about **$65**. Running it all month would be ~$11.8k, so
for devnet we run sessions, not a permanent box. On mainnet one warm box serves many vaults (a batch
of 24 proves in ~16 s per decision).

## Runbook

1. **Rent (you).** lambda.ai → 4x H100 SXM, Ubuntu 24.04, SSH key `flashprove-gpu-box`. Send the IP.
2. **Set up (WSL):**
   ```bash
   B=/mnt/d/flashprove-vault/step0/wsl/box.sh
   $B push IP
   $B start IP setup 'bash ~/fpv/box/setup.sh 2>&1 | tee ~/fpv/setup.log'
   $B start IP fastdl 'bash ~/fpv/box/phase_b.sh fastdl'          # after setup
   $B start IP b1 'bash ~/fpv/box/phase_b.sh b1rest'               # after fastdl: commit (~1 h)
   $B start IP intmodel 'bash ~/fpv/box/phase_b.sh intmodel'       # beside b1
   ```
3. **Serve:** `$B start IP serve 'bash ~/fpv/box/serve.sh start'`, wait for `SERVE READY`
   (`$B tail IP serve`).
4. **Tunnel:** `$B tunnel IP` (leave it open). Check from Windows: `curl 127.0.0.1:8787/health`.
5. **Switch the agents** (PC, repo root): stop the mock prover and verifier, then
   ```bash
   A=D:/cargo-target/debug/fp-agent.exe RPC=https://api.devnet.solana.com S=step0/results/results/sample
   $A prover   --rpc $RPC --keypair keys/devnet-prover.json   --all --store devnet/proofs --remote http://127.0.0.1:8787 --interval 15
   $A verifier --rpc $RPC --keypair keys/devnet-verifier.json --all --store devnet/proofs --challenge --interval 15 \
     --cp-verify /home/dev/FlashProve/bin/cp_verify --config $S/config --ivk $S/ivk --wsl Ubuntu-24.04
   ```
6. **End:** switch the prover back to `--mock-pick` (and the verifier to `--mock`), then
   `$B start IP stop 'bash ~/fpv/box/serve.sh stop'`, and **terminate the instance (you)**.

## Not done yet

- **Public proof hosting.** Proofs stay on the PC (`devnet/proofs/`). For anyone to download and
  check them, they need public storage (e.g. Cloudflare R2: ~$0.015 per GB-month, free downloads;
  each proof is ~19 MB).
- **Backtests.** `POST /answer` (no proof) is ready for them; the site doesn't call it yet.
