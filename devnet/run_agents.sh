#!/bin/bash
# Run keeper, prover (mock proofs) and verifier (mock) for EVERY vault and agent on devnet, each under a
# supervisor loop that restarts it if it exits (crash, panic, lost RPC), logging to devnet/logs/.
# Stop with: bash devnet/stop_agents.sh
cd "$(dirname "$0")/.."
A=D:/cargo-target/debug/fp-agent.exe
# Private RPC (keys/devnet-rpc.url, gitignored) if present; the public one rate-limits.
RPC=${SOLANA_RPC:-$(cat keys/devnet-rpc.url 2>/dev/null || echo https://api.devnet.solana.com)}
PROVER_MODE=${PROVER_MODE:---mock-pick}   # or: --remote http://127.0.0.1:8787
VERIFIER_MODE=${VERIFIER_MODE:---mock}
# Real proofs: REAL=1 bash devnet/run_agents.sh (GPU box serving, tunnel open: docs/step2-gpu-prover.md)
if [ "${REAL:-}" = 1 ]; then
  S=step0/results/results/sample
  export MSYS2_ARG_CONV_EXCL=/home/   # keep cp_verify's WSL path as is (Git Bash rewrites /home/... to C:/Program Files/Git/home/...)
  PROVER_MODE="--remote http://127.0.0.1:8787"
  VERIFIER_MODE="--cp-verify /home/dev/FlashProve/bin/cp_verify --config $S/config --ivk $S/ivk --wsl Ubuntu-24.04"
fi
supervise() { # name, command...: run it forever, restarting after an exit
  local name=$1; shift
  (
    while true; do
      echo "$(date -u +%FT%TZ) supervisor: starting $name" >> "devnet/logs/$name.log"
      "$@" >> "devnet/logs/$name.log" 2>&1
      echo "$(date -u +%FT%TZ) supervisor: $name exited ($?), restarting in 10 s" >> "devnet/logs/$name.log"
      sleep 10
    done
  ) &
  echo $! > "devnet/logs/$name.pid"
}
supervise keeper   $A keeper   --rpc "$RPC" --keypair keys/devnet-deployer.json --all --devnet-swap --interval 20
supervise prover   $A prover   --rpc "$RPC" --keypair keys/devnet-prover.json   --all --store devnet/proofs $PROVER_MODE --interval 20
supervise verifier $A verifier --rpc "$RPC" --keypair keys/devnet-verifier.json --all --store devnet/proofs $VERIFIER_MODE --challenge --interval 20
# Real proofs go public as they're made: swornai.io/proofs/<sha256> (web/scripts/upload-proofs.mts).
if [ "${REAL:-}" = 1 ]; then
  supervise uploader bash -c 'cd web && exec npx tsx scripts/upload-proofs.mts --watch'
fi
echo "agents started (supervised): $(cat devnet/logs/{keeper,prover,verifier}.pid | tr '\n' ' ')"
