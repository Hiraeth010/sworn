"""Does the real Llama 4 tokenizer split numbers the way the vault's on-chain renderer assumes?

fp-core/src/render.rs builds the prompt on-chain from token ids: literal template pieces, plus each
number as left-aligned groups of up to 3 digits looked up in a 1,110-entry table ("0".."9",
"00".."99", "000".."999"). That is only correct if:

  1. every one of those 1,110 strings encodes to exactly one token, and
  2. tokenizing the whole prompt text gives the same ids as tokenizing the literal pieces on their
     own and dropping the digit-group tokens in between.

This script checks both against step0/data/llama4-tokenizer.json, using the vault prompt
(prompt-lab/prompts/v1.json) and thousands of random snapshots. On success it writes
step0/digit_table.json: the 1,110 ids in table order plus the "." id, ready for `write_digits`.

  step0/.venv/Scripts/python.exe step0/check_digits.py
"""

import json
import random
import string
import sys
from pathlib import Path

from tokenizers import Tokenizer

ROOT = Path(__file__).resolve().parent.parent
TOK = ROOT / "step0" / "data" / "llama4-tokenizer.json"
PROMPT = ROOT / "prompt-lab" / "prompts" / "v1.json"
OUT = ROOT / "step0" / "digit_table.json"

SLOTS = ["sol_price", "prev_sol_price", "sol_pct", "usdc_pct", "nav_usd", "epoch"]


def digit_strings():
    return [str(i) for i in range(10)] + [f"{i:02d}" for i in range(100)] + [f"{i:03d}" for i in range(1000)]


def groups(s: str):
    return [s[i : i + 3] for i in range(0, len(s), 3)]


def main():
    if not TOK.exists():
        sys.exit(f"missing {TOK}: run step0/fetch_inputs.py first")
    tok = Tokenizer.from_file(str(TOK))
    enc = lambda s: tok.encode(s, add_special_tokens=False).ids

    # 1. Single tokens.
    table, bad = [], []
    for s in digit_strings():
        ids = enc(s)
        if len(ids) != 1:
            bad.append((s, ids))
        table.append(ids[0] if len(ids) == 1 else None)
    dot = enc(".")
    print(f"1. digit strings that are one token: {1110 - len(bad)}/1110")
    for s, ids in bad[:10]:
        print(f"     {s!r} -> {ids}")
    print(f"   '.' -> {dot}")
    if bad or len(dot) != 1:
        sys.exit("FAIL: the on-chain digit table can't work with this tokenizer as is")
    dot = dot[0]
    index = {s: t for s, t in zip(digit_strings(), table)}

    # Raw splitting of long digit runs (should be left-aligned groups of 3).
    for s in ["7", "1234", "1234567", "000123", "05", "12345678901234567890"]:
        got = [tok.decode([i]) for i in enc(s)]
        want = groups(s)
        print(f"   {s!r:24} -> {got}  {'ok' if got == want else 'DIFFERENT (expected ' + str(want) + ')'}")

    # 2. Whole prompt vs pieces. Split the user text at its {slot} markers.
    prompt = json.loads(PROMPT.read_text(encoding="utf-8"))
    fmt = list(string.Formatter().parse(prompt["user"]))
    pieces = [(lit, field) for lit, field, _, _ in fmt]
    piece_ids = [(enc(lit) if lit else [], field) for lit, field in pieces]

    def render(snap):
        out = []
        for ids, field in piece_ids:
            out += ids
            if field:
                v = snap[field]
                if "." in v:
                    a, b = v.split(".")
                    out += [index[g] for g in groups(a)] + [dot] + [index[g] for g in groups(b)]
                else:
                    out += [index[g] for g in groups(v)]
        return out

    rng = random.Random(7)
    n, mism = 5000, []
    for i in range(n):
        sol = rng.randint(0, 100)
        snap = {
            "epoch": str(rng.choice([1, 9, 10, 99, 100, 999, 1000, rng.randint(1, 10**7)])),
            "sol_price": f"{rng.randint(1, 99999)}.{rng.randint(0, 99):02d}",
            "prev_sol_price": f"{rng.randint(1, 99999)}.{rng.randint(0, 99):02d}",
            "sol_pct": str(sol),
            "usdc_pct": str(100 - sol),
            "nav_usd": str(rng.choice([0, 7, rng.randint(10, 10**4), rng.randint(10**4, 10**12)])),
        }
        whole = enc(prompt["user"].format(**snap))
        if whole != render(snap):
            mism.append((snap, whole))
    print(f"2. whole-prompt tokenization equals on-chain rendering: {n - len(mism)}/{n}")
    for snap, whole in mism[:3]:
        print(f"     mismatch at {snap}")
        r = render(snap)
        k = next(j for j in range(min(len(r), len(whole))) if r[j] != whole[j]) if r[: len(whole)] != whole[: len(r)] else min(len(r), len(whole))
        print(f"       first diff at token {k}: tokenizer {[tok.decode([x]) for x in whole[k:k+4]]} vs render {[tok.decode([x]) for x in r[k:k+4]]}")
    print(f"   prompt text tokens (example): {len(enc(prompt['system'])) + len(whole)} (system + user, before chat-template markers)")
    if mism:
        sys.exit("FAIL: the prompt template pieces don't tokenize independently; see mismatches")

    answers = {a: enc(a) for a in prompt["answers"]}
    print(f"3. answer token ids: {answers}")
    special = {s: tok.token_to_id(s) for s in ["<|begin_of_text|>", "<|header_start|>", "<|header_end|>", "<|eot|>", "<|eom|>", "<|end_of_text|>"]}
    print(f"   special tokens: {special}")

    OUT.write_text(json.dumps({"tokenizer_sha256": "172c9eb4beafc72601690da3ccfcede5c2e6806a8d5ec1fca33e22acea8023a4",
                               "dot": dot, "answers": answers, "special": special, "digits": table}, indent=None) + "\n", encoding="utf-8")
    print(f"PASS. wrote {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
