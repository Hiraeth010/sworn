# Phase B runbook: one rented GPU box, one session

Goal: on real hardware, (B1) reproduce the published Maverick commitment, (B4/B5) have the
**integer** model answer the vault's own prompts, (B3/B2) prove those answers, (B8) check that a
changed answer is refused, and bring one proof home to verify on the PC (B6). Plan for 5-6 hours,
about $45-55 on Lambda 2x H100 SXM ($8.38/h). Nothing here touches Solana.

Scripts: `step0/box/setup.sh`, `step0/box/phase_b.sh`, `step0/box/gen_replies.py` run on the box.
`step0/wsl/box.sh` runs in WSL on the PC (`wsl -d Ubuntu-24.04`) and drives the box over SSH.

## Before renting (done)

- Meta access + calibration set (`step0/data/calibration_set.npy`, "the set is as expected")
- `step0/vault_prompts.json`: 50 vault prompts as token ids in Llama 4's chat format, built by
  `step0/make_vault_prompts.py` from the same template the program renders on-chain
- SSH key in WSL (`step0/wsl/make_ssh_key.sh`); its public half goes into Lambda

## 1. Rent (you)

1. lambda.ai → Instances → Launch: **2x H100 SXM** (fallback: 4x H100 SXM), image **Ubuntu 24.04**,
   your SSH key `flashprove-gpu-box`. Any region.
2. Send the IP. Billing runs until you **terminate** (step 5).

## 2. Set up (about 30-45 min, mostly downloads and pip)

From the PC, in WSL:

```bash
B=/mnt/d/flashprove-vault/step0/wsl/box.sh
$B push IP
$B start IP setup 'bash ~/fpv/box/setup.sh 2>&1 | tee ~/fpv/setup.log'
$B tail IP setup
```

It must end with `SETUP DONE`. It stops early, with the reason, if the box lacks anything:
H100, driver ≥ 580, SHA extensions, 330 GB of free RAM, 300 GB of local disk, Ubuntu 24.04.

## 3. B1: the published commitment (2-3 h)

```bash
$B start IP b1 'bash ~/fpv/box/phase_b.sh b1'
$B start IP intmodel 'bash ~/fpv/box/phase_b.sh intmodel'   # beside b1
```

FlashProve's `run.sh all` builds (~30 min), downloads 232 GB, checks the sums, fits (~10 min),
commits (~40 min), checks that the commitment ID is the published one
(`c7982f8a…271f46`), and proves its own example request. `b1` must end with `B1 PASS`.

## 4. The vault benchmarks (about 1 h)

```bash
$B start IP after 'bash ~/fpv/box/phase_b.sh after'
```

That runs, in order:

| Stage | Benchmark | Pass |
|---|---|---|
| `gen` | **B4**: the integer model answers the 50 prompts, greedy, no constrained decoding. **B5**: a second pass | ≥ 95% replies are exactly one allowed answer + an end token; both passes identical |
| `prove` | **B3/B2**: request files from `spool.py make-request`, proved alone (batch 1) then 24 at once | proofs written; times in `timings.tsv` |
| `check` | `check_proof.py` on every proof; `cp_verify` on one as fp-agent runs it, with the served `y` and with `y = 0` | `check_proof: verified` for each |
| `tamper` | **B8**: the first request with its answer swapped | refused |
| `pack` | results + one proof, its request, `ivk/` and `config/` | `results.tgz` |

## 5. Bring the results home, then terminate (you)

```bash
$B pull IP
```

Then **terminate the instance** in Lambda's console. Everything needed is in
`step0/results/results/` (gitignored), and B6 runs on the PC in WSL against `sample/`.

## Things that can go wrong

- **Sold out.** Try another region, or 4x H100 SXM ($16.36/h, same scripts).
- **Driver too old** (setup stops at "older than 580"). On Lambda's image, `sudo apt-get install
  -y nvidia-driver-580-server` or Lambda Stack's update, then reboot. Ask before doing it.
- **A stage stops.** Each stage logs to `~/fp/results/<stage>.log`, and `run.sh` logs to
  `~/fp/maverick/work/logs/`. Don't kill `cp_commit` or `cp_prove`: Ctrl-C once and wait, as
  FlashProve's docs say. A full-size exit can take a few minutes.
- **The integer model doesn't answer in format** (B4 below 95%). That's a finding, not a failure:
  note the replies (`~/fp/b3/replies.1/summary.json`), try a prompt variant later. The proofs in
  `prove` still work on whatever it answered.
- **Rerunning `prove`**: move `~/fp/b3/requests` and `~/fp/b3/spool` away first.
