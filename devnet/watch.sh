#!/bin/bash
# Wait until the keeper executes (or voids) an epoch, or an agent logs an error; print the logs.
cd "$(dirname "$0")/.."
for i in $(seq 1 240); do
  if grep -qE "Execute|VoidStale" devnet/logs/keeper.log 2>/dev/null; then break; fi
  sleep 15
done
for f in keeper prover verifier; do echo "== $f"; tail -n 12 devnet/logs/$f.log; done
