#!/bin/bash
# Save cp_verify's stdout (no -q, as fp-agent runs it) on the full-size example, as a test fixture.
set -uo pipefail
cd ~/FlashProve
d=examples/full-size
bin/cp_verify $d/config $d/ivk $d/example.req $d/example.y $d/example.proof -id "$(tr -d '\r\n' < $d/ID.txt)" -j 8 \
  > /mnt/d/flashprove-vault/crates/fp-agent/tests/fixtures/fullsize_yes.txt 2>/dev/null
echo "exit=$?"
