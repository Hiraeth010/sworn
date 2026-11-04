#!/bin/bash
# Run inside WSL Ubuntu 24.04 as the non-root user: clean LF clone of FlashProve + build cp_verify.
set -euo pipefail
cd ~
if [ ! -d FlashProve/.git ]; then
  git clone -q --depth 1 https://github.com/anthropics/FlashProve.git
fi
cd FlashProve
git log --oneline -1
du -sh --exclude=.git . 
/usr/bin/time -f "build: %e s wall, %M KB peak RAM" verifier/build.sh 2>&1 | tail -5
ls -la bin/cp_verify
