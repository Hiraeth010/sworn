#!/bin/bash
# Step 2 serving, on the GPU box, after phase_b.sh b1 (the published commitment) and intmodel:
#   bash ~/fpv/box/serve.sh start    model service on GPU 0 (sworn_prover.py), then a warm-up job,
#                                    then cp_prove as a spool service on GPU 1; ends with SERVE READY
#   bash ~/fpv/box/serve.sh model    only start loading the model (after fit; can run while commit is still going)
#   bash ~/fpv/box/serve.sh status   health, queue, last log lines
#   bash ~/fpv/box/serve.sh stop     asks cp_prove to finish its batch and exit (it wipes its secrets), stops the model service
# The PC reaches the model service with: ssh -N -L 8787:127.0.0.1:8787 ubuntu@IP
set -euo pipefail
. "$HOME/fp/env.sh"   # PATH, BASE FP W M F FPV, cd $FP
ID=c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46
K=$BASE/model IM=$FP/integrations/vllm/integer_model
D=$BASE/serve S=$BASE/serve/spool
newest() { ls -d "$1".[0-9]* 2>/dev/null | sort -t. -k2 -n | tail -1; }
log() { printf '\n== %s  [%s]\n' "$*" "$(date +%H:%M:%S)"; }
die() { printf '\nSTOP: %s\n' "$*" >&2; exit 1; }

MODEL_GPU=${MODEL_GPU:-0}   # model service GPU; cp_prove uses GPU 1
FIT=$(newest "$M/fit") COMMIT=$(newest "$M/commitment")
[ -n "$FIT" ] && [ -f "$FIT/config/KL.bin" ] || die "no finished fit: run phase_b.sh b1 first"
[ -x "$IM/.venv/bin/python" ] || die "run phase_b.sh intmodel first"
need_commit() {
  [ -f "$COMMIT/ivk/leaf/0.bin" ] || die "no finished commitment: run phase_b.sh b1 first"
  grep -q "$ID" "$COMMIT/cp_commit.log" || die "$COMMIT is not the published commitment"
  ISK=$COMMIT/isk IVK=$COMMIT/ivk
}
model_up() { [ -f "$D/prover.pid" ] && kill -0 "$(cat "$D/prover.pid")" 2>/dev/null; }

start_model() {
  mkdir -p -m 700 "$D" "$D/tmp"
  if [ ! -d "$K" ]; then # same model folder as phase_b.sh gen
    mkdir -m 700 "$K"
    cp "$FIT/config/policy.txt" "$FIT/config/KL.bin" "$FIT/config/layout.txt" "$K/"
    "$BASE/venv/bin/python" -I - "$K" "$F" <<'EOF'
import json, sys
from pathlib import Path
k, f = sys.argv[1], Path(sys.argv[2])
shards = sorted(str(p) for p in f.glob("*.gguf"))
assert len(shards) == 5, shards
json.dump({"weights": "blocks", "weight_settings": {"blocks": "gguf", "setup_folder": str(f), "shards": shards, "verify_sums": True}},
          open(f"{k}/integer_model.json", "x"), indent=1)
EOF
  fi
  if model_up; then echo "model service already running (pid $(cat "$D/prover.pid"))"; return; fi
  log "model service on GPU $MODEL_GPU (loading the integer model takes ~20 min)"
  CUDA_VISIBLE_DEVICES=$MODEL_GPU nohup "$IM/.venv/bin/python" -I "$FPV/box/sworn_prover.py" "$K" "$S" "$D/jobs" --fp "$FP" >"$D/prover.log" 2>&1 &
  echo $! >"$D/prover.pid"
}

case ${1:-} in
model)   # start loading the model only (needs the fit, not the commitment; can run beside commit)
  start_model
  ;;
start)
  need_commit
  start_model
  until curl -sf 127.0.0.1:8787/health | grep -q '"ready": true'; do
    kill -0 "$(cat "$D/prover.pid")" 2>/dev/null || die "model service exited: $(tail -5 "$D/prover.log")"
    sleep 30
  done
  curl -s 127.0.0.1:8787/health; echo
  log "warm-up: the first vault prompt from step 0, through the service (creates the spool)"
  body=$(python3 -I -c 'import json,sys; s=json.load(open(sys.argv[1])); print(json.dumps({"prompt_ids": s["prompts"][0]["prompt_token_ids"], "end_tokens": s["ends"], "max_reply": 4}))' "$FPV/vault_prompts.json")
  job=$(curl -sf -X POST 127.0.0.1:8787/job -H 'content-type: application/json' -d "$body") || die "warm-up job refused"
  echo "$job"
  rid=$(python3 -I -c 'import json,sys; print(json.loads(sys.argv[1])["id"])' "$job")
  rng=$(python3 -I -c 'import json,sys; print(json.loads(sys.argv[1])["range"])' "$job")
  log "proving service on GPU 1 (cp_prove -spool, batches of up to 8)"
  CUDA_VISIBLE_DEVICES=1 TMPDIR="$D/tmp" nohup prover/build/hc/cp_prove -isk "$ISK" -public-weights examples/maverick/public-seed.bin \
    -spool "$S" -batch 8 -in-step 4 -memory lean,tensor-rooms=8 >"$D/cp_prove.log" 2>&1 &
  echo $! >"$D/cp_prove.pid"
  until [ -e "$S/out/$rid.proof" ] || [ -e "$S/out/$rid.failed" ]; do
    kill -0 "$(cat "$D/cp_prove.pid")" 2>/dev/null || die "cp_prove exited: $(tail -5 "$D/cp_prove.log")"
    sleep 10
  done
  [ -e "$S/out/$rid.proof" ] || die "warm-up got no proof (out/$rid.failed)"
  log "check the warm-up proof (exact match, end token, range)"
  code=0
  python3 integrations/check_proof.py "$S/out/$rid.proof" "$D/jobs/"*/request.req --range "$rng" --end-token 200001,200007,200008 \
    --commitment-id "$ID" --public-key-dir "$IVK" --parameter-file "$K/policy.txt" --scales-file "$K/KL.bin" >"$D/warmup.check.txt" 2>&1 || code=$?
  tail -1 "$D/warmup.check.txt"
  [ $code -eq 0 ] || die "warm-up proof did not verify (exit $code): see $D/warmup.check.txt"
  log "SERVE READY: tunnel 127.0.0.1:8787 from the PC"
  ;;
status)
  curl -s 127.0.0.1:8787/health || echo "model service down"; echo
  echo "queued: $(ls "$S/in" 2>/dev/null | wc -l)  in work: $(ls "$S/work" 2>/dev/null | wc -l)  proofs: $(ls "$S/out"/*.proof 2>/dev/null | wc -l)  failed: $(ls "$S/out"/*.failed 2>/dev/null | wc -l)"
  for f in prover cp_prove; do echo "-- $f.log"; tail -n 4 "$D/$f.log" 2>/dev/null; done
  nvidia-smi --query-gpu=index,memory.used,utilization.gpu --format=csv,noheader
  ;;
stop)
  [ -d "$S" ] && : >"$S/stop" && echo "asked cp_prove to stop after its batch (it wipes its secrets on the way out)"
  [ -f "$D/prover.pid" ] && kill "$(cat "$D/prover.pid")" 2>/dev/null && echo "model service stopped"
  ;;
*) sed -n '2,8p' "$0"; exit 2 ;;
esac
