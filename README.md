# flashprove-vault

Provable AI vault on Solana, built on Anthropic's FlashProve: each trade decision comes with a proof
that the committed model (Llama 4 Maverick, public-weights commitment) made it.

Status: **step 0**, validating FlashProve on rented hardware before writing the program.

- `docs/research-context.md`: the research summary this started from
- `docs/step0-benchmark-plan.md`: hardware, access, and the benchmarks to run (B1–B8)
- `docs/mvp-vault-anchor-layout.md`: Anchor accounts, instructions, attestation and challenge flow
- `FlashProve/`: upstream clone (v0.16.0, Apache 2.0), not tracked in this repo
