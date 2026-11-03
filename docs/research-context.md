# Research context (pasted 2026-11-03)

Summary of a research chat on Anthropic's FlashProve (published 2026-11-02) and how it could back a
provable AI agent vault on Solana. "Verified" items came from Anthropic's post. "Ideas" are
unvalidated. Corrections from reading the repo itself are in `step0-benchmark-plan.md`.

- Post: https://www.anthropic.com/research/provable-inference
- Repo (Apache 2.0): https://github.com/anthropics/FlashProve (cloned to `../FlashProve`, v0.16.0)
- Technical report: https://www.anthropic.com/document/flashprove-technical-report

## FlashProve in short
Commit to model weights once (~39 min). Prove after the fact, in batches, that the committed model
produced given tokens for a given prompt. Anyone verifies on a CPU without the weights. Benchmarked
on Llama 4 Maverick (400B MoE, 4-bit): ~110 tok/s prefill at batch 24 on 1× H100, ~18.8 MB proofs,
~17–21 s to verify, ~72–94× the GPU cost of vLLM. Limits: greedy + integer model only, 1,024-token
context, MoE only, C++ verifier not formally tied to the Lean proofs, research prototype.

## Landscape (as of 2026-11-03)
Nothing found that zk-proves LLM-scale decisions for a Solana vault. Nearby projects: Inference Labs
(Bittensor SN2, small LSTM), Giza ARMA (Base, AI yield agents), Ritual Infernet, Lagrange DeepProve
(GPT-2 scale), Inference.net (Solana GPU network, no proofs), and TEE-based "verifiable agents" (the
main narrative competitor).

## Constraint
A ~19 MB proof can't be verified on Solana. Prove and verify off-chain, then post an attestation
on-chain: optimistic (bond + challenge window) now, recursive Groth16 wrapping later.

## Flagship idea
Provable AI agent vault: the vault snapshots on-chain state into a locked prompt, the committed
model decides greedily, the proof is attested and open to challenge, then the vault executes via
Jupiter. Later, a prover network with a model registry, job market (x402/USDC escrow), staked provers
and disputes.

Other fits: verified LLM resolver for wagers/prediction markets, AI scoring for fee-routing hooks,
x402 agent escrow paid on proof, verifiable rug-check score.
