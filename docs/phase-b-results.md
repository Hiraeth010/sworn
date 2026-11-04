# Phase B results (2026-11-04)

One Lambda **4x H100 SXM** box (us-southeast-1; Xeon 8480+, 885 GiB RAM, driver 580.105.08,
Ubuntu 24.04.5), FlashProve 0.16.0 at 9e2bdd8f, run with `step0/box/` and driven from WSL. The
2x H100 box was sold out. Box time ≈ 4 h ≈ $65. Raw logs and the sample proof are in
`step0/results/results/` (gitignored).

**Verdict: GO.** Every benchmark passed on the first real run of each step.

## What passed

| # | Test | Result |
|---|---|---|
| B1 | Reproduce the published public-weights commitment | ✅ `compare` matched `c7982f8a…271f46`; example proof `YES` |
| B4 | Integer model answers the vault prompt in format, no constrained decoding | ✅ **50/50** = one allowed answer token + `<|eot|>` (answers: 40×18, 80×13, 0×8, 20×8, 60×3) |
| B5 | Determinism | ✅ two passes identical, token for token |
| B3 | Prove the vault's own decisions | ✅ 25/25 proofs; `check_proof: verified: exact match … the last checked token is the end token 200008` for all 25 |
| B8 | Answer swapped in the request | ✅ `rejected: cp_verify printed NO: proof-refused` (box and PC) |
| B6 | Verify on challenger hardware (this PC, WSL, `taskset`) | ✅ 22.3 s on 1 core, 18.0 s on 2, 3.3 GiB; also with fp-agent's `y = 0` |

`covered:` on a vault proof: `r=157 e=159 T=1024 … sh=8 positions=157..158 tokens=158..159 y=no
… policy=exact-match`: exactly the answer token and the end token, after a 158-token prompt
rendered from the same template the program builds on-chain (`step0/vault_prompts.json`).
fp-agent's acceptance rule passes on that real output (`crates/fp-agent/tests/real_cp_verify_output.rs`).

## Numbers

| Step | Time | Peak host RAM |
|---|---|---|
| Build (prover + verifier) | 973 s | — |
| Download 232 GB, run.sh's curl | ~28 MB/s → would be ~2.3 h | — |
| Download 232 GB, `hf download` (xet) | **~7 min** (0.4–1.6 GB/s) | — |
| Checksums | 156 s | — |
| Fit | 306 s | 206 GiB |
| Commit (one leaf table) | 2,013 s | 267 GiB |
| Prove FlashProve's example | 250 s | 235 GiB |
| Integer model: load | 1,187 s (first) / ~1,050 s (second) | 213 GiB |
| Integer model: one vault answer (158-token prompt + 2 tokens) | **6.3 s** | — |
| Prove 1 vault decision alone (incl. ~70 s start-up) | **103 s** | 235 GiB |
| Prove 24 vault decisions in one batch | 377 s = **15.7 s each** | 239 GiB |
| cp_verify, box, one vault proof | 18.5 s | 3.3 GiB |
| Proof size | 18.76–18.78 MB | — |

## Phase D answers

1. **Latency, snapshot → proof** (warm box): ~6 s answer + ~103 s proof ≈ **2 min**, plus the
   challenge window. Target was < 10 min. ✅
2. **Cost per decision**, at $8.38/h (2x H100) and a warm, busy box: batch of 24 ≈ 22 s of GPU per
   decision (answer + proof) ≈ **$0.05**. Alone (batch 1) ≈ 110 s ≈ **$0.25**. Cold starts dominate a
   once-a-day vault: loading the integer model takes ~20 min and `cp_prove` ~70 s. So keep one warm
   box for many vaults, or rent per window.
3. **Format-follow rate** of the integer model: 100% (B4). ✅
4. **Can a cheap VM verify in the challenge window?** Yes: ~20 s on 1–2 cores, 3.3 GiB. ✅
5. **Honest proofs rejected?** None: 25/25 verified, plus the example.

## What we learned that changes the plan

- **Use `hf download` for the weights**, not run.sh's curl: 15–50× faster on Lambda. Done in
  `phase_b.sh fastdl`; the checksum stage still proves the files are the published ones.
- **The integer model's choices differ from hosted Maverick's**: it uses 0 (hosted never did), and its
  mix leans to 40/80. Strategy work has to be judged on the integer model, not on OpenRouter.
- **Generation and proving share one GPU and ~220–240 GiB of RAM each.** On a 2x box they run one
  after the other. A 4x box (885 GiB) could keep the integer model loaded on one GPU and prove on
  another, which removes the 20-minute load from each epoch.
- **The commitment is reusable.** Keep `commitment.1/` (`isk` 2.15 GB) and `fit.1/` from a box to skip the
  34-minute commit next time. With `-public-weights` nothing in them is secret.
- fp-agent's verifier, writing `y = 0`, gets the same `YES` as with the prover's `y` for whole-reply
  requests (`y=no` in `covered:`).
