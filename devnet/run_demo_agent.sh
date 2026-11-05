#!/bin/bash
# Run BONK Bot (web/scripts/agent-bot.ts), a demo AI agent trading tBONK through an agent vault, under a
# supervisor loop that restarts it if it exits. Logs to devnet/logs/agent-bot.log. Stop: bash devnet/stop_agents.sh
cd "$(dirname "$0")/../web"
# The bot's RPC: the private one in keys/devnet-rpc.url (gitignored) if present.
[ -f ../keys/devnet-rpc.url ] && export NEXT_PUBLIC_SOLANA_RPC="$(cat ../keys/devnet-rpc.url)"
(
  while true; do
    echo "$(date -u +%FT%TZ) supervisor: starting BONK Bot" >> ../devnet/logs/agent-bot.log
    npx tsx scripts/agent-bot.ts --loop >> ../devnet/logs/agent-bot.log 2>&1
    echo "$(date -u +%FT%TZ) supervisor: BONK Bot exited ($?), restarting in 10 s" >> ../devnet/logs/agent-bot.log
    sleep 10
  done
) &
echo $! > ../devnet/logs/agent-bot.pid
echo "BONK Bot started (supervised): $(cat ../devnet/logs/agent-bot.pid)"
