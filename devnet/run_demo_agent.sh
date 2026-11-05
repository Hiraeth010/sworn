#!/bin/bash
# Run BONK Bot (web/scripts/agent-bot.ts): a demo AI agent that trades tBONK through an agent vault,
# deciding every 15 minutes. Logs to devnet/logs/agent-bot.log. Stop with: kill $(cat devnet/logs/agent-bot.pid)
cd "$(dirname "$0")/../web"
nohup npx tsx scripts/agent-bot.ts --loop >> ../devnet/logs/agent-bot.log 2>&1 &
echo $! > ../devnet/logs/agent-bot.pid
echo "BONK Bot started: $(cat ../devnet/logs/agent-bot.pid)"
