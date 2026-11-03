"""Check that fp-core builds request files byte for byte like FlashProve's own tools.

Takes the functions pack / make_request / whole_reply verbatim from
FlashProve/integrations/spool.py (the whole module imports POSIX-only pieces, so only these three
are compiled), and compares spool's whole_reply(prompt, reply, 1024, end_token) with the output of
`cargo run -p fp-core --example dump_request` on random cases, including edge lengths.

Run from the repo root:  python -I tests/request_matches_spool.py
"""

import ast
import os
import random
import struct
import subprocess
import sys
import types

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SPOOL = os.path.join(ROOT, "FlashProve", "integrations", "spool.py")

with open(SPOOL, encoding="utf-8") as f:
    tree = ast.parse(f.read())
wanted = {"pack", "make_request", "whole_reply"}
funcs = [n for n in tree.body if isinstance(n, ast.FunctionDef) and n.name in wanted]
assert {n.name for n in funcs} == wanted, "spool.py no longer has the expected functions"
spool = types.SimpleNamespace()
ns = {"struct": struct}
exec(compile(ast.Module(body=funcs, type_ignores=[]), SPOOL, "exec"), ns)
spool.whole_reply = ns["whole_reply"]

EOT = 200_008
WINDOW = 1024

subprocess.run(["cargo", "build", "-q", "-p", "fp-core", "--example", "dump_request"], cwd=ROOT, check=True)
target = __import__("json").loads(subprocess.run(
    ["cargo", "metadata", "--format-version", "1", "--no-deps"], cwd=ROOT, capture_output=True, text=True, check=True
).stdout)["target_directory"]
exe = os.path.join(target, "debug", "examples", "dump_request" + (".exe" if os.name == "nt" else ""))


def ours(prompt, reply):
    out = subprocess.run([exe, ",".join(map(str, prompt)), ",".join(map(str, reply)), str(EOT)],
                         capture_output=True, text=True, check=True).stdout.strip()
    return None if out.startswith("ERR") else bytes.fromhex(out)


def theirs(prompt, reply):
    try:
        return spool.whole_reply(prompt, reply, WINDOW, end_token=EOT, fill=0)
    except ValueError:
        return None


rng = random.Random(1)
cases = [([1], [EOT]), ([5] * 1023, [EOT]), ([5] * 1022, [7, EOT]), ([5] * 1024, [EOT]),
         ([1, 2], [3]), ([1, 2], [EOT, 3, EOT]), (list(range(1, 11)), [11, 12, 13, 14, EOT])]
for _ in range(40):
    p = [rng.randrange(1, 202_000) for _ in range(rng.randrange(1, 1000))]
    r = [rng.randrange(1, 202_000) for _ in range(rng.randrange(0, 8))] + [EOT]
    cases.append((p, r))

bad = 0
for p, r in cases:
    a, b = ours(p, r), theirs(p, r)
    if a != b:
        bad += 1
        print("MISMATCH prompt_len=%d reply=%s ours=%s spool=%s" % (len(p), r[:4], a is not None, b is not None))
print("%d cases, %d mismatches" % (len(cases), bad))
sys.exit(1 if bad else 0)
