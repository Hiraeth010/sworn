#!/bin/bash
# Syntax + shellcheck for the box scripts (run in WSL).
command -v shellcheck >/dev/null || { echo "installing shellcheck needs root: wsl -d Ubuntu-24.04 -u root apt-get install -y shellcheck"; exit 1; }
cd /mnt/d/flashprove-vault
for f in step0/box/setup.sh step0/box/phase_b.sh step0/wsl/box.sh; do bash -n "$f" && echo "syntax ok: $f"; done
shellcheck -S warning step0/box/setup.sh step0/box/phase_b.sh step0/wsl/box.sh && echo "shellcheck: no warnings"
echo "--- phase_b.sh with no stage (should print usage, exit 2)"; bash step0/box/phase_b.sh; echo "exit $?"
echo "--- setup.sh dry run on this PC (should stop at the H100 check)"; bash step0/box/setup.sh 2>&1 | tail -8
