"""Prompt-format tester: does hosted Llama 4 Maverick answer in the vault's exact format?

The vault only acts on replies that are exactly one of the allowed answers followed by the end
token (no constrained decoding is possible under FlashProve's exact-match proofs). This script
renders the vault prompt from random-but-realistic snapshots, asks a hosted Maverick at
temperature 0, and reports:

  strict   reply is exactly an allowed answer ("40")             <- what the vault accepts
  lenient  allowed after stripping spaces / "%" / "."             <- fixable by prompt tweaks
  junk     anything else

plus the answer distribution, repeat consistency, prompt size and latency.

This is a PRE-SCREEN. Hosted Maverick runs FP8/BF16, not the committed integer model that
FlashProve proves (they disagree on ~7% of top tokens). Final numbers come from step-0 B4 on the GPU.

Usage (PowerShell; set your own key, don't paste it anywhere else):
  $env:OPENROUTER_API_KEY = "..."
  python prompt-lab/format_test.py --provider openrouter -n 200

  python prompt-lab/format_test.py --dry-run          # print 3 rendered prompts, no API calls
  python prompt-lab/format_test.py --mock -n 50       # exercise the pipeline with a fake model
"""

import argparse
import json
import os
import random
import statistics
import sys
import time
import urllib.error
import urllib.request
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent

# Model ids differ per provider and change over time; override with --model if one 404s.
PROVIDERS = {
    "openrouter": ("https://openrouter.ai/api/v1", "OPENROUTER_API_KEY", "meta-llama/llama-4-maverick"),
    "together": ("https://api.together.xyz/v1", "TOGETHER_API_KEY", "meta-llama/Llama-4-Maverick-17B-128E-Instruct-FP8"),
    "groq": ("https://api.groq.com/openai/v1", "GROQ_API_KEY", "meta-llama/llama-4-maverick-17b-128e-instruct"),
}


def round_price_cents(price_usd: float, step_cents: int = 50) -> int:
    """Same rounding as fp_core::math::round_price_cents (nearest multiple of step)."""
    cents = int(price_usd * 100 + 0.5)
    return (cents + step_cents // 2) // step_cents * step_cents


def fixed2(cents: int) -> str:
    return f"{cents // 100}.{cents % 100:02d}"


def snapshot(rng: random.Random, epoch: int) -> dict:
    """A plausible daily snapshot, rendered exactly as the on-chain slots render numbers."""
    prev = rng.uniform(60, 320)
    move = rng.choice([rng.gauss(0, 0.03), rng.gauss(0, 0.08)])  # calm and volatile days
    now = max(1.0, prev * (1 + move))
    sol_pct = rng.choice([0, 20, 40, 60, 80, 100, rng.randint(0, 100)])
    return {
        "epoch": epoch,
        "sol_price": fixed2(round_price_cents(now)),
        "prev_sol_price": fixed2(round_price_cents(prev)),
        "sol_pct": sol_pct,
        "usdc_pct": 100 - sol_pct,
        "nav_usd": rng.choice([rng.randint(500, 5_000), rng.randint(5_000, 250_000)]),
    }


def render(prompt: dict, snap: dict) -> list:
    return [
        {"role": "system", "content": prompt["system"]},
        {"role": "user", "content": prompt["user"].format(**snap)},
    ]


def classify(reply: str, answers: list) -> str:
    if reply in answers:
        return "strict"
    if reply.strip().rstrip(".").rstrip("%").strip() in answers:
        return "lenient"
    return "junk"


def call(base: str, key: str, model: str, messages: list, max_tokens: int, timeout: int = 60) -> tuple:
    body = json.dumps({"model": model, "messages": messages, "temperature": 0, "max_tokens": max_tokens}).encode()
    req = urllib.request.Request(
        base.rstrip("/") + "/chat/completions",
        data=body,
        headers={"Authorization": f"Bearer {key}", "Content-Type": "application/json", "User-Agent": "fp-prompt-lab/1"},
    )
    t0 = time.time()
    with urllib.request.urlopen(req, timeout=timeout) as r:
        d = json.load(r)
    dt = time.time() - t0
    msg = d["choices"][0]["message"].get("content") or ""
    return msg, d.get("usage", {}), d["choices"][0].get("finish_reason"), dt


def mock_call(messages: list, rng: random.Random) -> tuple:
    """A fake model: mostly obeys, sometimes adds junk, to exercise the reporting."""
    r = rng.random()
    base = rng.choice(["0", "20", "40", "60", "80", "100"])
    reply = base if r < 0.85 else (base + "%" if r < 0.93 else f"I'd go {base}% SOL.")
    return reply, {"prompt_tokens": len(messages[1]["content"]) // 4, "completion_tokens": 2}, "stop", 0.0


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--provider", choices=PROVIDERS, default="openrouter")
    ap.add_argument("--model", help="override the provider's default model id")
    ap.add_argument("--prompt", default=str(HERE / "prompts" / "v1.json"))
    ap.add_argument("-n", type=int, default=200, help="number of snapshots")
    ap.add_argument("--repeats", type=int, default=20, help="snapshots re-asked twice to check consistency")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--max-tokens", type=int, default=8, help="the vault allows few reply tokens; keep this small")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--mock", action="store_true")
    a = ap.parse_args()

    prompt = json.loads(Path(a.prompt).read_text(encoding="utf-8"))
    answers = prompt["answers"]
    rng = random.Random(a.seed)
    snaps = [snapshot(rng, i + 1) for i in range(a.n)]

    if a.dry_run:
        for s in snaps[:3]:
            for m in render(prompt, s):
                print(f"--- {m['role']} ---\n{m['content']}")
            print()
        return

    base, env, default_model = PROVIDERS[a.provider]
    model = a.model or default_model
    key = os.environ.get(env, "")
    if not a.mock and not key:
        sys.exit(f"set {env} first (your own key), or use --dry-run / --mock")

    out_dir = HERE / "results"
    out_dir.mkdir(exist_ok=True)
    tag = "mock" if a.mock else f"{a.provider}-{model.split('/')[-1]}"
    out = out_dir / f"{prompt['name']}-{tag}-{time.strftime('%Y%m%d-%H%M%S')}.jsonl"
    mrng = random.Random(a.seed + 1)

    def ask(s):
        msgs = render(prompt, s)
        if a.mock:
            return mock_call(msgs, mrng)
        for attempt in range(4):
            try:
                return call(base, key, model, msgs, a.max_tokens)
            except urllib.error.HTTPError as e:
                detail = e.read().decode(errors="replace")[:300]
                if e.code in (429, 500, 502, 503) and attempt < 3:
                    time.sleep(2 ** attempt * 2)
                    continue
                sys.exit(f"HTTP {e.code} from {a.provider}: {detail}")
            except (urllib.error.URLError, TimeoutError) as e:
                if attempt < 3:
                    time.sleep(2 ** attempt * 2)
                    continue
                sys.exit(f"network error: {e}")

    rows, kinds, dist, lat, ptoks, ctoks, finish = [], Counter(), Counter(), [], [], [], Counter()
    print(f"asking {'mock model' if a.mock else f'{a.provider} {model}'}: {a.n} snapshots + {min(a.repeats, a.n)} repeats", flush=True)
    with out.open("w", encoding="utf-8") as f:
        for i, s in enumerate(snaps):
            reply, usage, fin, dt = ask(s)
            k = classify(reply, answers)
            print(f"  {i + 1:4d}/{a.n}  {k:7s} {reply!r}  ({dt:.1f}s)", flush=True)
            kinds[k] += 1
            dist[reply.strip() if k != "junk" else "<junk>"] += 1
            lat.append(dt)
            finish[fin] += 1
            if usage.get("prompt_tokens"):
                ptoks.append(usage["prompt_tokens"])
            if usage.get("completion_tokens"):
                ctoks.append(usage["completion_tokens"])
            row = {"snapshot": s, "reply": reply, "kind": k, "usage": usage, "finish": fin, "secs": round(dt, 3)}
            rows.append(row)
            f.write(json.dumps(row) + "\n")
            f.flush()
            if (i + 1) % 25 == 0:
                print(f"  -- strict so far {kinds['strict'] / (i + 1):.1%}", flush=True)

        same = 0
        rep = snaps[: min(a.repeats, len(snaps))]
        for j, s in enumerate(rep):
            again, *_ = ask(s)
            same += again == rows[j]["reply"]
            f.write(json.dumps({"repeat_of": j, "reply": again}) + "\n")

    n = len(rows)
    print(f"\nprompt {prompt['name']} | {'mock model' if a.mock else f'{a.provider} {model}'} | {n} snapshots")
    print(f"  strict  {kinds['strict']:4d}  {kinds['strict'] / n:6.1%}   <- vault accepts only these")
    print(f"  lenient {kinds['lenient']:4d}  {kinds['lenient'] / n:6.1%}   (would pass after a prompt tweak)")
    print(f"  junk    {kinds['junk']:4d}  {kinds['junk'] / n:6.1%}")
    print("  answers: " + ", ".join(f"{k}: {v}" for k, v in sorted(dist.items(), key=lambda x: -x[1])))
    if rep:
        print(f"  repeat consistency: {same}/{len(rep)} identical at temperature 0")
    if ptoks:
        print(f"  prompt tokens: median {statistics.median(ptoks):.0f}, max {max(ptoks)} (on-chain budget ~1,000)")
    if ctoks:
        print(f"  reply tokens: {dict(Counter(ctoks))}")
    print(f"  finish reasons: {dict(finish)}")
    if not a.mock:
        print(f"  latency: median {statistics.median(lat):.2f}s")
    examples = [r["reply"] for r in rows if r["kind"] != "strict"][:5]
    if examples:
        print("  non-strict examples: " + " | ".join(repr(x) for x in examples))
    verdict = "PASS (>= 95% strict)" if kinds["strict"] / n >= 0.95 else "NOT YET: iterate on the prompt"
    print(f"  verdict: {verdict}")
    print(f"  details: {out}")


if __name__ == "__main__":
    main()
