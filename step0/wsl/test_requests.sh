#!/bin/bash
# No-GPU check of phase_b.sh's request steps: make-request on a vault prompt + a fake "40" reply,
# the end-token pick, and the tamper edit. Uses ~/FlashProve (clone_build.sh) and python3 in WSL.
set -euo pipefail
cd ~/FlashProve
T=$(mktemp -d)
python3 -I - /mnt/d/flashprove-vault/step0/vault_prompts.json "$T/s000.json" <<'PY'
import json, sys
spec = json.load(open(sys.argv[1])); p = spec["prompts"][0]
json.dump({"prompt_token_ids": p["prompt_token_ids"], "reply_token_ids": spec["answers"]["40"] + [200008]}, open(sys.argv[2], "x"))
print("prompt tokens", len(p["prompt_token_ids"]))
PY
end=$(python3 -I -c 'import json, sys; last = json.load(open(sys.argv[1]))["reply_token_ids"][-1]; print(last if str(last) in sys.argv[2].split(",") else "none")' "$T/s000.json" 200001,200007,200008)
echo "end token: $end"
range=$(python3 integrations/spool.py make-request 1024 "$T/s000.json" "$T/s000.json" "$end" "$T/s000.req")
echo "range: $range  size: $(stat -c %s "$T/s000.req")  sha256: $(sha256sum "$T/s000.req" | cut -c1-16)"
python3 -I - "$T/s000.req" "$T/tampered.req" /mnt/d/flashprove-vault/step0/vault_prompts.json "$T/s000.json" <<'PY'
import json, struct, sys
src, dst, spec, rep = sys.argv[1:5]
b = bytearray(open(src, "rb").read())
r = json.load(open(rep)); p = len(r["prompt_token_ids"])
answers = [ids[0] for ids in json.load(open(spec))["answers"].values()]
old = struct.unpack_from("<I", b, 4 * p)[0]
new = next(a for a in answers if a != old)
struct.pack_into("<I", b, 4 * p, new)
open(dst, "xb").write(bytes(b))
print(f"position {p}: answer token {old} -> {new}")
words = struct.unpack("<1026I", bytes(b)); print("r, e =", words[1024], words[1025])
PY
echo "bytes changed: $(cmp -l "$T/s000.req" "$T/tampered.req" | wc -l || true)"
rm -rf "$T"
