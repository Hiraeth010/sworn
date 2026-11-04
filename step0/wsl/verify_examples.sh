#!/bin/bash
# Run inside WSL as the non-root user after clone_build.sh: verify FlashProve's published example
# proofs, time them on 1/2/4/8 cores (taskset, like a small VM), and check a tampered request fails.
set -uo pipefail
cd ~/FlashProve
V=bin/cp_verify
run() { # label, cpus, dir, extra args...
  local label=$1 cpus=$2 d=$3; shift 3
  local out; out=$(mktemp)
  /usr/bin/time -f "%e %M" -o "$out.t" taskset -c "$cpus" $V "$d/config" "$d/ivk" "${REQ:-$d/example.req}" "$d/example.y" "$d/example.proof" -id "$(tr -d '\r\n' < "$d/ID.txt")" -q "$@" > "$out" 2>&1
  local code=$?
  read -r secs kb < <(tail -1 "$out.t")
  printf '%-28s exit=%d  last=%-4s  %6.1f s  %5d MiB\n' "$label" "$code" "$(tail -1 "$out")" "$secs" $((kb / 1024))
  [ -n "${SHOW:-}" ] && tail -4 "$out" | cut -c1-200
  rm -f "$out" "$out.t"
}
SHOW=1 run "small example" 0-15 examples/accepted-proof
SHOW=1 run "full-size, 1 core"   0      examples/full-size
run "full-size, 2 cores"  0-1    examples/full-size -j 2
run "full-size, 4 cores"  0-3    examples/full-size -j 4
run "full-size, 8 cores"  0-7    examples/full-size -j 8
# Tamper: change one token of the reply part (byte offset 4*500) in a copy of the request.
t=$(mktemp); cp examples/full-size/example.req "$t"
printf '\x01' | dd of="$t" bs=1 seek=2000 conv=notrunc status=none
SHOW=1 REQ=$t run "full-size, tampered token" 0-7 examples/full-size -j 8
rm -f "$t"
