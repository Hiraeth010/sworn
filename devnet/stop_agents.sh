#!/bin/bash
# Stop the supervised devnet agents and BONK Bot (supervisor loops first, then their children).
cd "$(dirname "$0")/.."
for f in devnet/logs/{keeper,prover,verifier,agent-bot}.pid; do
  [ -f "$f" ] || continue
  p=$(cat "$f"); kill "$p" 2>/dev/null; pkill -P "$p" 2>/dev/null; rm -f "$f"
done
# Anything left from older, unsupervised runs.
taskkill //F //IM fp-agent.exe >/dev/null 2>&1 || true
pkill -f "agent-bot.ts" 2>/dev/null || true
echo "stopped"
