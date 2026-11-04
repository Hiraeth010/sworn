"""Phase B, B4/B5: the committed INTEGER model answers the vault prompts (greedy, no constrained decoding).

Runs on the GPU box with the integer-model package's venv (phase_b.sh intmodel):
  python gen_replies.py MODEL_DIR PROMPTS_JSON OUT_DIR [--max-reply 6] [--limit N]

MODEL_DIR holds policy.txt, KL.bin and integer_model.json (phase_b.sh gen writes it). For each prompt
it writes OUT_DIR/<name>.json = {"prompt_token_ids": [...], "reply_token_ids": [...]}, the format that
integrations/spool.py make-request reads, and OUT_DIR/summary.json with the parse rate the vault
cares about: reply == [one allowed answer token, an end token].
"""

import argparse
import json
import sys
import time
from collections import Counter
from pathlib import Path

import integer_model


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("model_dir")
    ap.add_argument("prompts")
    ap.add_argument("out_dir")
    ap.add_argument("--max-reply", type=int, default=6, help="stop after this many tokens if no end token")
    ap.add_argument("--limit", type=int, default=0)
    a = ap.parse_args()

    spec = json.loads(Path(a.prompts).read_text())
    ends = set(spec["ends"])
    answer_of = {tuple(ids): ans for ans, ids in spec["answers"].items()}
    prompts = spec["prompts"][: a.limit or None]
    out = Path(a.out_dir)
    out.mkdir(mode=0o700, parents=True, exist_ok=False)

    t0 = time.time()
    model = integer_model.load_from_folder(a.model_dir, "cuda")
    load_s = time.time() - t0
    print(f"model loaded in {load_s:.0f} s", flush=True)

    kinds, dist, rows = Counter(), Counter(), []
    for i, p in enumerate(prompts):
        t = time.time()
        seq = model.new_sequence()
        reply = [int(model.extend(seq, p["prompt_token_ids"])[-1])]
        while reply[-1] not in ends and len(reply) < a.max_reply:
            reply.append(int(model.extend(seq, [reply[-1]])[0]))
        model.free(seq)
        dt = time.time() - t
        body, end = reply[:-1], reply[-1]
        if end in ends and tuple(body) in answer_of:
            kind, ans = "strict", answer_of[tuple(body)]
        else:
            kind, ans = "junk", None
        kinds[kind] += 1
        dist[ans or "<junk>"] += 1
        (out / f"{p['name']}.json").write_text(json.dumps({"prompt_token_ids": p["prompt_token_ids"], "reply_token_ids": reply}))
        rows.append({"name": p["name"], "snapshot": p["snapshot"], "reply": reply, "answer": ans, "kind": kind, "secs": round(dt, 2)})
        print(f"  {i + 1:3d}/{len(prompts)} {p['name']} {kind:6s} {ans!s:5s} {reply} ({dt:.1f}s)", flush=True)

    n = len(rows)
    summary = {"n": n, "strict": kinds["strict"], "strict_rate": kinds["strict"] / n, "answers": dict(dist),
               "load_secs": round(load_s, 1), "median_secs": sorted(r["secs"] for r in rows)[n // 2], "rows": rows}
    (out / "summary.json").write_text(json.dumps(summary, indent=1))
    print(f"\nstrict {kinds['strict']}/{n} ({kinds['strict'] / n:.1%})  answers {dict(dist)}  median {summary['median_secs']} s/prompt")
    print("verdict:", "PASS (>= 95% strict)" if kinds["strict"] / n >= 0.95 else "NOT YET")
    sys.exit(0)


if __name__ == "__main__":
    main()
