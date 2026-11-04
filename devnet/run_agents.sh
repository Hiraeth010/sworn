#!/bin/bash
# Run keeper, prover (mock proofs) and verifier (mock) against the devnet vault, logging to devnet/logs/.
# Stop with: kill $(cat devnet/logs/*.pid)
cd "$(dirname "$0")/.."
A=D:/cargo-target/debug/fp-agent.exe
RPC=https://api.devnet.solana.com
V=$(python -c 'import json;print(json.load(open("devnet/devnet.json"))["vault"])')
P=$(python -c 'import json;print(json.load(open("devnet/devnet.json"))["price"])')
POOL=$(python -c 'import json;print(json.load(open("devnet/devnet.json"))["pool"])')
$A keeper   --rpc $RPC --keypair keys/devnet-deployer.json --vault $V --price $P --devnet-swap $POOL --interval 10 > devnet/logs/keeper.log 2>&1 & echo $! > devnet/logs/keeper.pid
$A prover   --rpc $RPC --keypair keys/devnet-prover.json --vault $V --store devnet/proofs --mock-answer 1391 --interval 10 > devnet/logs/prover.log 2>&1 & echo $! > devnet/logs/prover.pid
$A verifier --rpc $RPC --keypair keys/devnet-verifier.json --vault $V --store devnet/proofs --mock --challenge --interval 10 > devnet/logs/verifier.log 2>&1 & echo $! > devnet/logs/verifier.pid
echo "agents started: $(cat devnet/logs/*.pid | tr '\n' ' ')"
