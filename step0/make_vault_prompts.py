"""Build the vault's prompts as token ids, in Llama 4's chat format, for the GPU box (Phase B, B3/B4).

Output step0/vault_prompts.json:
  template      the on-chain template: literal token ids, with slot markers (0xFFFF0000 | slot)
                where fp-core's render_prompt() puts a number. Ready for `write_template`.
  ends          the model's end-of-reply tokens (generation_config.json)
  prompts       N snapshots, each with its prompt_token_ids, rendered from the template exactly as the
                program does (digit table), and checked against tokenizing the whole text.

The chat format is Meta's chat_template.jinja for one system + one user message, with the
generation prompt: <|begin_of_text|><|header_start|>system<|header_end|>\\n\\n{system}<|eot|>
<|header_start|>user<|header_end|>\\n\\n{user}<|eot|><|header_start|>assistant<|header_end|>\\n\\n

  step0/.venv/Scripts/python.exe step0/make_vault_prompts.py [-n 50]
"""

import argparse
import importlib.util
import json
import random
import string
import sys
from pathlib import Path

from tokenizers import Tokenizer

ROOT = Path(__file__).resolve().parent.parent
TOK = ROOT / "step0" / "data" / "llama4-tokenizer.json"
TABLE = ROOT / "step0" / "digit_table.json"
PROMPT = ROOT / "prompt-lab" / "prompts" / "v1.json"
OUT = ROOT / "step0" / "vault_prompts.json"

SLOT_MARK = 0xFFFF0000
# fp-core render.rs Slot ids, and how each renders.
SLOTS = {"sol_price": (1, "fixed2"), "prev_sol_price": (2, "fixed2"), "sol_pct": (3, "uint"),
         "usdc_pct": (4, "uint"), "nav_usd": (5, "uint"), "epoch": (6, "uint")}
ENDS = [200001, 200007, 200008]  # generation_config.json eos_token_id at the pinned revision


def load_format_test():
    spec = importlib.util.spec_from_file_location("format_test", ROOT / "prompt-lab" / "format_test.py")
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("-n", type=int, default=50)
    ap.add_argument("--seed", type=int, default=11)
    a = ap.parse_args()

    tok = Tokenizer.from_file(str(TOK))
    enc = lambda s: tok.encode(s, add_special_tokens=False).ids
    table = json.loads(TABLE.read_text(encoding="utf-8"))
    digits, dot = table["digits"], table["dot"]
    prompt = json.loads(PROMPT.read_text(encoding="utf-8"))
    sp = table["special"]

    head = f"<|begin_of_text|><|header_start|>system<|header_end|>\n\n{prompt['system'].strip()}<|eot|><|header_start|>user<|header_end|>\n\n"
    tail = "<|eot|><|header_start|>assistant<|header_end|>\n\n"
    chat = head + prompt["user"] + tail

    # Template: literal pieces tokenized alone, slots between them.
    template = []
    for lit, field, _, _ in string.Formatter().parse(chat):
        if lit:
            template += enc(lit)
        if field:
            template.append(SLOT_MARK | SLOTS[field][0])
    assert template[0] == sp["<|begin_of_text|>"] and template.count(sp["<|eot|>"]) == 2

    def groups(n: str):
        return [digits[(0, 0, 10, 110)[len(g)] + int(g)] for g in (n[i:i + 3] for i in range(0, len(n), 3))]

    def render(snap):
        out = []
        for t in template:
            if t < SLOT_MARK:
                out.append(t)
                continue
            field = next(f for f, (i, _) in SLOTS.items() if i == t & 0xFFFF)
            v = str(snap[field])
            if "." in v:
                x, y = v.split(".")
                out += groups(x) + [dot] + groups(y)
            else:
                out += groups(v)
        return out

    ft = load_format_test()
    rng = random.Random(a.seed)
    prompts = []
    for i in range(a.n):
        snap = ft.snapshot(rng, 1 + i)
        ids = render(snap)
        whole = enc(chat.format(**snap))
        if ids != whole:
            sys.exit(f"FAIL: snapshot {i} renders differently from the tokenizer: {snap}")
        if len(ids) + 4 > 1024:
            sys.exit(f"FAIL: prompt {i} is {len(ids)} tokens, too long for the 1,024 window")
        prompts.append({"name": f"s{i:03d}", "snapshot": snap, "prompt_token_ids": ids})

    OUT.write_text(json.dumps({"prompt_version": prompt["name"], "answers": table["answers"], "ends": ENDS,
                               "template": template, "prompts": prompts}) + "\n", encoding="utf-8")
    lens = [len(p["prompt_token_ids"]) for p in prompts]
    print(f"template: {len(template)} tokens, {sum(t >= SLOT_MARK for t in template)} slots")
    print(f"{len(prompts)} prompts, {min(lens)}-{max(lens)} tokens, all equal to whole-text tokenization")
    print(f"wrote {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
