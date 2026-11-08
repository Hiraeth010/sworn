#!/bin/bash
# Stop the supervised devnet agents and BONK Bot (supervisor loops first, then their children).
cd "$(dirname "$0")/.."
for f in devnet/logs/{keeper,prover,verifier,agent-bot,uploader}.pid; do
  [ -f "$f" ] || continue
  p=$(cat "$f"); kill "$p" 2>/dev/null; pkill -P "$p" 2>/dev/null; rm -f "$f"
done
# Anything left from older, unsupervised runs.
taskkill //F //IM fp-agent.exe >/dev/null 2>&1 || true
# BONK Bot copies (Windows node processes that pkill can't see): end each one's supervisor loop
# (the parent of its npx process) together with the bot, so nothing restarts it.
powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name='node.exe'\" | Where-Object { \$_.CommandLine -match 'npx-cli' -and (\$_.CommandLine -match 'agent-bot.ts' -or \$_.CommandLine -match 'upload-proofs.mts') } | ForEach-Object { taskkill /PID \$_.ParentProcessId /T /F | Out-Null }" 2>/dev/null || true
echo "stopped"
