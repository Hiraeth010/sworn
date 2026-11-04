#!/bin/bash
# Phase B, part 2: the benchmarks on the GPU box, one stage per call (run each in tmux):
#
#   bash ~/fpv/box/phase_b.sh b1        B1: build, download 232 GB, fit, commit, compare with the
#                                       published commitment, prove FlashProve's example (2-3 h)
#   bash ~/fpv/box/phase_b.sh fastdl    the 5 weight files with Hugging Face's xet downloader (~15x faster
#                                       than run.sh's curl on Lambda), moved into the weights directory
#   bash ~/fpv/box/phase_b.sh b1rest    B1 from stage download on (after build, or after fastdl)
#   bash ~/fpv/box/phase_b.sh intmodel  install the integer-model package (can run beside b1)
#   bash ~/fpv/box/phase_b.sh gen       B4 + B5: the integer model answers the 50 vault prompts, twice
#   bash ~/fpv/box/phase_b.sh prove     B3 + B2: prove the vault replies (1 alone, then a batch of 24)
#   bash ~/fpv/box/phase_b.sh check     check every proof (check_proof.py and cp_verify), save outputs
#   bash ~/fpv/box/phase_b.sh tamper    B8: change the model's answer in a request, check is refused
#   bash ~/fpv/box/phase_b.sh pack      results.tgz for the PC (step0/wsl/box.sh pull), B6 runs there
#   bash ~/fpv/box/phase_b.sh after     gen, prove, check, tamper, pack in a row
#
# Every stage logs to ~/fp/results/<stage>.log and stops at the first failure.
set -euo pipefail
trap 'echo "STOP: line $LINENO failed: $BASH_COMMAND" >&2' ERR
umask 022
[ -n "${1:-}" ] || { sed -n '2,16p' "$0"; exit 2; }
[ -f "$HOME/fp/env.sh" ] || { echo "no ~/fp/env.sh: run ~/fpv/box/setup.sh first" >&2; exit 1; }
. "$HOME/fp/env.sh"   # PATH (nvcc, venv), BASE FP W M F FPV, cd $FP
ID=c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46   # published public-weights commitment
ENDS=200001,200007,200008
RES=$BASE/results R=$BASE/b3 K=$BASE/model
IM=$FP/integrations/vllm/integer_model
mkdir -p "$RES"

log() { printf '\n== %s  [%s]\n' "$*" "$(date +%H:%M:%S)"; }
die() { printf '\nSTOP: %s\n' "$*" >&2; exit 1; }
newest() { ls -d "$1".[0-9]* 2>/dev/null | sort -t. -k2 -n | tail -1; }
need_b1() {
  FIT=$(newest "$M/fit") COMMIT=$(newest "$M/commitment")
  [ -n "$FIT" ] && [ -f "$COMMIT/ivk/leaf/0.bin" ] || die "no finished fit + commitment in $M: run b1 first"
  grep -q "$ID" "$COMMIT/cp_commit.log" || die "$COMMIT is not the published commitment $ID"
  IVK=$COMMIT/ivk ISK=$COMMIT/isk
  if [ -d "$K" ] && [ ! -f "$K/layout.txt" ]; then cp "$FIT/config/layout.txt" "$K/"; fi
}
timed() { # label, command...: runs it, appends "label secs peakMB exit" to timings.tsv
  local label=$1 t; shift
  t=$(mktemp)
  set +e
  /usr/bin/time -f '%e %M' -o "$t" "$@"
  local code=$?
  set -e
  read -r secs kb < <(tail -1 "$t")
  printf '%s\t%s\t%s\t%s\n' "$label" "$secs" "$((kb / 1024))" "$code" | tee -a "$RES/timings.tsv"
  rm -f "$t"
  return $code
}

stage=${1:-}
[ -n "$stage" ] || { sed -n '2,16p' "$0"; exit 2; }
exec > >(tee -a "$RES/$stage.log") 2>&1

case $stage in

b1)
  log "B1: examples/maverick/run.sh all (prints each stage's expected and actual result)"
  timed b1_all examples/maverick/run.sh all "$M" --weights "$F"
  grep -h "finished as expected, in" "$M"/logs/run.*.log | tee "$RES/b1_stage_times.txt" || true
  need_b1
  log "B1 PASS: commitment $COMMIT is the published one"
  ;;

fastdl)
  log "weights via hf download (same repository and revision as run.sh), then into $F"
  REV=$(sed -n 's/^revision=//p' examples/maverick/run.sh)
  [ -x "$BASE/hfvenv/bin/hf" ] || { uv venv -q --python 3.13.15 "$BASE/hfvenv" && uv pip install -q --python "$BASE/hfvenv" "huggingface_hub[hf_xet]"; }
  HF_XET_HIGH_PERFORMANCE=1 timed fastdl "$BASE/hfvenv/bin/hf" download unsloth/Llama-4-Maverick-17B-128E-Instruct-GGUF \
    --revision "$REV" --include 'UD-Q4_K_XL/*.gguf' --local-dir "$BASE/dl"
  [ -z "$(pgrep -f 'curl --disable' || true)" ] || die "run.sh's curl is still appending to $F: stop b1 first (Ctrl-C once)"
  for g in "$BASE"/dl/UD-Q4_K_XL/*.gguf; do mv -f "$g" "$F/"; done
  ls -la "$F"
  ;;

b1rest)
  log "B1 from stage download (complete files are not fetched again) to prove"
  for s in download checksums fit commit compare prove; do
    timed "b1_$s" examples/maverick/run.sh "$s" "$M" --weights "$F"
  done
  grep -h "finished as expected, in" "$M"/logs/run.*.log | tee "$RES/b1_stage_times.txt" || true
  need_b1
  log "B1 PASS: commitment $COMMIT is the published one"
  ;;

intmodel)
  log "integer-model package in $IM/.venv (vLLM 0.29.0 + torch 2.13.0, pinned by hash)"
  cd "$IM"
  [ -x .venv/bin/python ] || uv venv -q --seed --python 3.13.15 .venv
  .venv/bin/pip install -q --require-hashes -r ../requirements.txt
  .venv/bin/pip install -q --no-deps --no-build-isolation .
  .venv/bin/python -c 'import integer_model, torch; print("integer_model OK, torch", torch.__version__, "cuda", torch.cuda.is_available())'
  ;;

gen)
  need_b1
  [ -x "$IM/.venv/bin/python" ] || die "run intmodel first"
  log "model directory $K from $FIT"
  if [ ! -d "$K" ]; then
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
  nvidia-smi --query-gpu=memory.used --format=csv,noheader -i 0
  for pass in 1 2; do
    log "B4 pass $pass: 50 vault prompts through the integer model"
    timed "gen_pass$pass" "$IM/.venv/bin/python" -I "$FPV/box/gen_replies.py" "$K" "$FPV/vault_prompts.json" "$R/replies.$pass"
  done
  log "B5: are both passes identical?"
  if diff -rq "$R/replies.1" "$R/replies.2" --exclude summary.json; then
    echo "B5 PASS: identical reply tokens on both passes" | tee "$RES/b5.txt"
  else
    echo "B5 FAIL: passes differ" | tee "$RES/b5.txt"
  fi
  cp "$R/replies.1/summary.json" "$RES/gen_summary.json"
  ;;

prove)
  need_b1
  [ -d "$R/replies.1" ] || die "run gen first"
  S=$R/spool
  [ ! -e "$R/requests" ] || die "$R/requests exists: a prove stage already ran (move $R/requests and $S away to rerun)"
  mkdir -m 700 "$R/requests"
  log "B3: one request file per reply (spool.py make-request 1024), queued in $S"
  n=0
  for f in "$R"/replies.1/s[0-9]*.json; do
    name=$(basename "$f" .json)
    end=$(python3 -I -c 'import json, sys; last = json.load(open(sys.argv[1]))["reply_token_ids"][-1]; print(last if str(last) in sys.argv[2].split(",") else "none")' "$f" "$ENDS")
    range=$(python3 integrations/spool.py make-request 1024 "$f" "$f" "$end" "$R/requests/$name.req")
    echo "$name $range $end" >>"$R/requests/all.txt"
    n=$((n + 1))
  done
  echo "$n request files"
  submit() { # names...: queue them, append "name range request_id end" to list.txt
    for name in "$@"; do
      read -r _ range end < <(grep "^$name " "$R/requests/all.txt")
      rid=$(python3 integrations/spool.py submit "$S" "$R/requests/$name.req" "$ID")
      echo "$name $range $rid $end" >>"$R/requests/list.txt"
    done
  }
  run_prover() { # label, cp_prove options...
    local label=$1 tmp; shift
    tmp=$(mktemp -d "$R/tmp.XXXXXX")
    TMPDIR="$tmp" timed "$label" prover/build/hc/cp_prove -isk "$ISK" -public-weights examples/maverick/public-seed.bin \
      -spool "$S" "$@" -end-when-empty
  }
  mapfile -t names < <(awk '{print $1}' "$R/requests/all.txt")
  log "B2/B3: batch of 1 (the once-a-day vault case)"
  submit "${names[0]}"
  run_prover prove_batch1 -batch 1 -in-step 1 -memory lean
  log "B2/B3: batch of 24"
  submit "${names[@]:1:24}"
  run_prover prove_batch24 -batch 24 -in-step 6 -memory lean,tensor-rooms=8
  ls -la "$S/out" | head -60
  cp "$R/requests/list.txt" "$RES/list.txt"
  ;;

check)
  need_b1
  S=$R/spool
  log "check every response with check_proof.py (exact match, end token, range)"
  : >"$RES/check.txt"
  while read -r name range rid end; do
    code=0
    python3 integrations/check_proof.py "$S/out/$rid.proof" "$R/requests/$name.req" --range "$range" --end-token "$ENDS" \
      --commitment-id "$ID" --public-key-dir "$IVK" --parameter-file "$K/policy.txt" --scales-file "$K/KL.bin" \
      >"$R/requests/$name.check.txt" 2>&1 || code=$?
    echo "$name range=$range exit=$code: $(tail -n 1 "$R/requests/$name.check.txt")" | tee -a "$RES/check.txt"
  done <"$R/requests/list.txt"
  ok=$(grep -c 'exit=0' "$RES/check.txt" || true)
  echo "verified $ok of $(wc -l <"$R/requests/list.txt")"
  ! grep -q 'exit=2' "$RES/check.txt" || die "check_proof could not run on some proofs (exit 2): see $RES/check.txt"
  log "B3: cp_verify directly on the first, as fp-agent will run it (stdout only), with the served y and with y = 0"
  read -r name range rid end < <(head -1 "$R/requests/list.txt")
  for y in served zero; do
    yf=$S/out/$rid.y
    if [ $y = zero ]; then yf=$R/zero.y; printf '\0\0\0\0' >"$yf"; fi
    code=0
    timed "cp_verify_$y" bin/cp_verify "$FIT/config" "$IVK" "$R/requests/$name.req" "$yf" "$S/out/$rid.proof" -id "$ID" \
      >"$RES/cp_verify_$y.stdout" 2>"$RES/cp_verify_$y.stderr" || code=$?
    echo "y=$y: exit $code, last line: $(tail -1 "$RES/cp_verify_$y.stdout")"
  done
  grep -h '^covered:' "$RES/cp_verify_served.stdout" | cut -c1-200 || true
  ;;

tamper)
  need_b1
  S=$R/spool
  log "B8: the first vault request with the model's answer swapped for another allowed answer"
  read -r name range rid end < <(head -1 "$R/requests/list.txt")
  python3 -I - "$R/requests/$name.req" "$R/tampered.req" "$FPV/vault_prompts.json" "$R/replies.1/$name.json" <<'EOF'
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
EOF
  code=0
  python3 integrations/check_proof.py "$S/out/$rid.proof" "$R/tampered.req" --range "$range" --end-token "$ENDS" \
    --commitment-id "$ID" --public-key-dir "$IVK" --parameter-file "$K/policy.txt" --scales-file "$K/KL.bin" \
    >"$RES/tamper.txt" 2>&1 || code=$?
  echo "check_proof on the tampered request: exit $code: $(tail -1 "$RES/tamper.txt")"
  case $code in
    1) echo "B8 PASS: refused" | tee -a "$RES/tamper.txt" ;;
    0) echo "B8 FAIL: accepted a changed answer" | tee -a "$RES/tamper.txt" ;;
    *) echo "B8 ERROR: check_proof could not run (exit $code), see $RES/tamper.txt" | tee -a "$RES/tamper.txt"; exit 1 ;;
  esac
  ;;

pack)
  need_b1
  S=$R/spool
  log "pack results for the PC"
  read -r name range rid end < <(head -1 "$R/requests/list.txt")
  P=$RES/sample
  mkdir -p "$P/config" "$P/ivk"
  cp "$R/requests/$name.req" "$P/request.req"
  cp "$S/out/$rid.proof" "$P/proof"
  cp "$S/out/$rid.y" "$P/y"
  echo "$name $range $end" >"$P/range.txt"
  cp "$FIT/config/"* "$P/config/"
  cp -r "$IVK/." "$P/ivk/"
  cp "$COMMIT/cp_commit.log" "$RES/" 2>/dev/null || true
  cp "$M.out" "$RES/" 2>/dev/null || true
  du -sh "$P"
  tar -C "$BASE" -czf "$BASE/results.tgz" results
  ls -la "$BASE/results.tgz"
  ;;

after)
  for s in gen prove check tamper pack; do bash "$0" "$s"; done
  ;;

*) sed -n '2,16p' "$0"; exit 2 ;;
esac
log "stage $stage done"
