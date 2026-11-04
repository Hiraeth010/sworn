# Step 0 — FlashProve setup and benchmark plan

Goal: prove to ourselves, on rented hardware, that FlashProve does what the post says **for a
vault-shaped request** (≈1,000-token prompt built from on-chain numbers, ≈5–20-token answer), and get
real numbers for latency, cost, and who can afford to verify.

Repo cloned at `D:\flashprove-vault\FlashProve` (v0.16.0, Apache 2.0, research artifact, not
maintained). Everything below is from its docs (`README.md`, `AGENTS.md`, `guide/performance.md`,
`examples/maverick/README.md`, `guide/verify-a-proof.md`).

---

## What the repo docs changed versus the research notes

| Topic | Research notes said | Repo docs say |
|---|---|---|
| Hardware | 1× H100 + 24 cores | 1× H100 80 GB **and 330 GB free host RAM** to commit (290 GB to prove), 245 GB local disk, x86 CPU with **SHA extensions**, Linux |
| Toolchain | — | CUDA **13.2 Update 2 (nvcc 13.2.86)** pinned, gcc/g++ 13, Python **3.13**; timed runs used driver 580.178.04 |
| Weights | download from HF | `unsloth/Llama-4-Maverick-17B-128E-Instruct-GGUF`, 4-bit `UD-Q4_K_XL`, 232 GB, pinned checksums |
| Access | — | Calibration set needs **Meta-gated Llama 2 and Llama 4 tokenizers**. Request access *before* renting |
| Commitment | ~39 min | 39–43 min; the published **public-weights** commitment ID is `c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46` and anyone can reproduce it |
| Batch of 1 | — | **58.8 s per request** (17.4 tok/s), the case that matters for a once-a-day vault |
| Verify | ~17–21 s | ~21 s on 1 thread on the prover box; **36–44 s on a shared VM**, ~3.5 GB RAM |
| Exact match | greedy only | A reply passes only if **every token is the *integer* model's top choice**. Stock vLLM replies (FP8/16-bit) passed **0 of 96**. You must generate with the integer model (vLLM integer plug-in, ~0.6 s/token) |
| Tokenizer | — | "prompts go in as token IDs, since no real tokenizer has been tested" |
| Lifetime | ~16M requests | One leaf table = 688,127 batches. Proving **uses batches up for good**, so benchmark on a throwaway commitment |

Two consequences for the vault design:

1. **Use the public-weights commitment.** The registry's commitment ID can be re-derived by anyone
   from the public weights and published seed. That removes trust in "which model". Weight hiding
   (the "zk" part) buys us nothing here. What we get is **cheap checking**: a 20–40 s CPU check
   instead of re-running a 400B model on an H100 with 330 GB RAM.
2. **No constrained decoding.** Grammar masking changes the argmax, so the proof would fail. The
   model must emit the action format by prompt alone, and the program must treat bad output as `HOLD`.

---

## Phase A — free / before renting (do this first)

**Status 2026-11-03: Phase A done.** Tokenizer work ran on Windows with
`step0/fetch_inputs.py` (pinned downloads, sums match) and `step0/check_digits.py`.
- Calibration set built with Python 3.13.15 / numpy 2.3.5 / pyarrow 23.0.1 / tokenizers 0.22.2:
  `the set is as expected` (SHA-256 `a2ce04bd…6c2c02`). File in `step0/data/` (gitignored); copy it to the GPU box.
- Tokenizer check PASS: all 1,110 digit strings are one token each, long numbers split left-aligned
  in groups of 3, and 5,000/5,000 random prompts tokenize identically to the on-chain rendering.
  Ids saved in `step0/digit_table.json` (`.` = 26; answers 0/20/40/60/80/100 = 28/451/1391/1642/1982/1135,
  one token each; `<|eot|>` = 200008, `<|eom|>` = 200007, `<|end_of_text|>` = 200001).
- Prompt format pre-screen (hosted Maverick, `prompt-lab`): 200/200 strict, 20/20 repeat-identical.
- Verifier on this PC's WSL (Ubuntu 24.04 at `D:/WSL/Ubuntu-24.04`, user `dev`, clean LF clone at
  `~/FlashProve` commit 9e2bdd8f; scripts in `step0/wsl/`). `verifier/build.sh`: 55 s, 1.3 GB peak.
  CPU has `sha_ni`. Results (`taskset` to mimic small VMs):

  | Proof | Cores | Result | Time | Peak RAM |
  |---|---|---|---|---|
  | small example | 16 | YES | 1.3 s | 153 MiB |
  | full-size (1,001 tokens) | 1 | YES | 21.4 s | 3.3 GiB |
  | full-size | 2 (`-j 2`) | YES | 18.1 s | 3.3 GiB |
  | full-size | 4 (`-j 4`) | YES | 17.7 s | 3.3 GiB |
  | full-size | 8 (`-j 8`) | YES | 15.8 s | 3.3 GiB |
  | full-size, one request byte changed | 8 | **NO: proof-refused**, exit 1 | 2.4 s | 545 MiB |

  So a 2-vCPU / 4 GB VM verifies a full proof in ~20 s: challengers are cheap (answers Phase D q4,
  pending B6 on a real proof of ours). fp-agent's acceptance rule passes on the real output
  (`crates/fp-agent/tests/real_cp_verify_output.rs`).

- [x] Request Meta access on Hugging Face to the **Llama 2** and **Llama 4** tokenizer repos.
      Both are needed for `scales/make_calibration_set.py`. This can take days.
- [x] Get the WikiText-2 raw train parquet (`Salesforce/wikitext`).
- [x] Build the calibration set **on any machine, no GPU** (needs Python 3.13 and `requirements.txt`):
      `python3 scales/make_calibration_set.py TRAIN_PARQUET LLAMA2_TOKENIZER_JSON LLAMA4_TOKENIZER_JSON calibration_set.npy`.
      It must print `the set is as expected`.
- [x] **Route 1 + 2 on a cheap Linux VM** (Ubuntu 24.04, ≥2 GB RAM, g++ 13). This is also the
      challenger's machine, so time it:
      ```
      verifier/build.sh
      bin/cp_verify examples/accepted-proof/config examples/accepted-proof/ivk examples/accepted-proof/example.req examples/accepted-proof/example.y examples/accepted-proof/example.proof -id "$(cat examples/accepted-proof/ID.txt)"
      ```
      Then `examples/full-size/` (a full-size stored proof, 1,001 tokens, no GPU) for a realistic
      verify time and RAM on 2, 4, and 8 vCPUs.
      Local WSL is currently broken (its Ubuntu disk image under `C:\Users\Admin\AppData\Local\wsl\…`
      is missing), so use a VM or reinstall the distro onto D:.
- [x] Check the Llama 4 tokenizer (once access is granted): are the strings `0`…`999` each a
      **single token**? Write down the 1,000 IDs. This decides whether the Solana program can build
      the prompt on-chain (see the MVP design doc).

## Phase B — rent the GPU box

Box checklist. **Most single-H100 cloud instances ship with too little RAM**, so check RAM first:

- 1× H100 80 GB (SXM or PCIe) with nothing else on it
- **≥ 330 GB available host RAM** (the timed runs used a 463 GB container). A 2×/4×/8× H100 node
  where you use one GPU is often the easiest way to get the RAM.
- ≥ 300 GB **local** NVMe (not network storage). `cp_commit` re-reads the 232 GB of weights from disk.
- CPU with SHA extensions (`grep -m1 -ow sha_ni /proc/cpuinfo`), ≥ 24 cores on the GPU's NUMA node
- Ubuntu 24.04, driver ≥ 580, root to install packages, then a non-root user for everything else
- Run inside `tmux`

Rough time budget for one box session: download ~0.5–1 h, build ~30 min, fit ~10 min, commit ~45 min,
prove + verify ~5 min, benchmarks ~1.5 h. **Plan for 4–6 hours.**

## Phase C — benchmarks to run (in order)

| # | What | Command / method | Pass condition | Records |
|---|---|---|---|---|
| B1 | Reproduce the published commitment | `examples/maverick/run.sh all $M --weights $F` (background form in its README) | `compare` prints `Your commitment is the published one.`, `prove` ends `YES` | each stage's time, peak RAM |
| B2 | Steady rate, batch 24 and batch 1 | `driver/measure_rate.py` (3 lines in `guide/performance.md` → "Reproduce the numbers"), with `--batch 1 --batches 6` for batch 1, on a **separate throwaway commitment** | prints `STEADY RATE:` | tok/s, s/request, proof size |
| B3 | **Vault-shaped request, exact match** | (a) build a ~950-token prompt from a real on-chain snapshot. (b) Generate the answer with the integer model (`integrations/vllm/integer_model`, integer serving). (c) `integrations/spool.py make-request 1024 PROMPT REPLY END OUT`. (d) `cp_prove` on it. (e) `cp_verify` | `YES`, `covered: r=P-1 e=P+R-1 policy=exact`, `tokens=` = reply | prove time, verify time, proof MB |
| B4 | Does the model follow the action format? | 50 snapshots (varied prices/positions) through the integer model | ≥ 95% parse as the action grammar, with no constrained decoding | parse rate, answer distribution, sanity |
| B5 | Determinism | rerun B3 prompts on a 2nd run (and ideally a 2nd box) | identical reply tokens | — |
| B6 | Verifier on challenger hardware | copy the B3 proof + `ivk` + config to the Phase A VM, time `cp_verify` | `YES`, < 2 min | wall time, RAM |
| B7 | Proof storage | upload one 18.8 MB proof to Arweave (via Irys) and to Shadow Drive | retrievable by hash | cost per proof |
| B8 | Tamper test | flip one reply token / one prompt token, re-verify | `NO: …` exit 1 | — |

B3–B5 are the ones that matter for the vault. B1–B2 just confirm the setup isn't broken.

## Phase D — write-up (go / no-go)

Answer these with numbers:

1. End-to-end latency from snapshot slot to verified attestation (target: < 10 min).
2. Cost per decision = box $/h × (prove time + amortised idle). Once a day, the box is idle almost
   all day, so price a **spot/on-demand rental per epoch** against a reserved box.
3. Format-follow rate (B4). If < 95%, rethink the prompt or answer encoding before building anything.
4. Can a $5–20/month VM verify inside the challenge window? (B6)
5. Exact-match reliability: any honest proof rejected?

## Rules to keep (from the repo's `AGENTS.md`)

- Never run as root. Never `sudo`/`chmod` past an error.
- Never take a commitment ID from files that came with a proof. Pin it (on-chain registry).
- Accept a proof only when the exit code is 0, the last line is exactly `YES`, `covered:` shows our
  `r`, `e`, `policy=exact`, `sh=8`, and `proof of work: up to 32 bits`.
- Don't kill `cp_prove`. Press Ctrl-C once and wait.
- Benchmark runs use up leaf-table batches. Use a commitment made for benchmarking.
