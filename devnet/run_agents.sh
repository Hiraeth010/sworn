#!/bin/bash
# Run keeper, prover (mock proofs) and verifier (mock) for EVERY vault on devnet, logging to devnet/logs/.
# Stop with: kill $(cat devnet/logs/*.pid)
cd "$(dirname "$0")/.."
A=D:/cargo-target/debug/fp-agent.exe
RPC=https://api.devnet.solana.com
$A keeper   --rpc $RPC --keypair keys/devnet-deployer.json --all --devnet-swap --interval 15 >> devnet/logs/keeper.log 2>&1 & echo $! > devnet/logs/keeper.pid
$A prover   --rpc $RPC --keypair keys/devnet-prover.json --all --store devnet/proofs --mock-pick --interval 15 >> devnet/logs/prover.log 2>&1 & echo $! > devnet/logs/prover.pid
$A verifier --rpc $RPC --keypair keys/devnet-verifier.json --all --store devnet/proofs --mock --challenge --interval 15 >> devnet/logs/verifier.log 2>&1 & echo $! > devnet/logs/verifier.pid
echo "agents started: $(cat devnet/logs/*.pid | tr '\n' ' ')"
