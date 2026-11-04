#!/bin/bash
# B6: verify the vault proof brought home from the GPU box (step0/results/results/sample) with this
# PC's cp_verify (~/FlashProve, clone_build.sh), as a challenger would: 1 and 2 cores, y = served and 0,
# plus the request with its answer swapped. Copies to the Linux disk first (cp_verify wants a local fs).
set -uo pipefail
ID=c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46
S=/mnt/d/flashprove-vault/step0/results/results/sample
T=$(mktemp -d); cp -r "$S/." "$T/"; chmod -R go-w "$T"
printf '\0\0\0\0' > "$T/zero.y"
python3 -I - "$T/request.req" "$T/tampered.req" <<'PY'
import struct, sys
b = bytearray(open(sys.argv[1], "rb").read()); w = struct.unpack("<1026I", bytes(b)); p = w[1024] + 1
struct.pack_into("<I", b, 4 * p, 28 if w[p] != 28 else 451); open(sys.argv[2], "wb").write(bytes(b))
print("request: r=%d e=%d, answer token %d" % (w[1024], w[1025], w[p]))
PY
V=~/FlashProve/bin/cp_verify
run() { # label cpus req y [-j N]
  local label=$1 cpus=$2 req=$3 y=$4; shift 4
  /usr/bin/time -f "%e %M" -o "$T/t" taskset -c "$cpus" $V "$T/config" "$T/ivk" "$T/$req" "$T/$y" "$T/proof" -id $ID "$@" > "$T/out" 2>/dev/null
  local code=$?; read -r s kb < <(tail -1 "$T/t")
  printf '%-34s exit=%d  last=%-18s %6.1f s %5d MiB\n' "$label" $code "$(tail -1 "$T/out")" "$s" $((kb / 1024))
}
run "vault proof, 1 core"            0   request.req y
run "vault proof, 2 cores"           0-1 request.req y -j 2
run "vault proof, y = 0 (fp-agent)"  0-1 request.req zero.y -j 2
run "answer swapped"                 0-1 tampered.req y -j 2
$V "$T/config" "$T/ivk" "$T/request.req" "$T/zero.y" "$T/proof" -id $ID -j 2 2>/dev/null > /mnt/d/flashprove-vault/crates/fp-agent/tests/fixtures/vault_yes.txt
grep '^covered:' /mnt/d/flashprove-vault/crates/fp-agent/tests/fixtures/vault_yes.txt | cut -c1-120
rm -rf "$T"
