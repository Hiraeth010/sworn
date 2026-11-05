"""TEST STAND-IN for `cp_prove -spool` (no GPU): answers each queued request with fp-agent's mock proof.

  python3 fake_cp_prove.py SPOOL_DIR

Writes out/ID.y and out/ID.proof like the real service, where the proof is
b"FP-MOCK-PROOF-v1" + sha256(request file), which fp-agent's MockVerifier accepts. Never use it for
anything but plumbing tests: it proves nothing.
"""

import hashlib
import os
import struct
import sys
import time
from pathlib import Path

NONCE = 32


def main():
    spool = Path(sys.argv[1])
    inn, out = spool / "in", spool / "out"
    while not (spool / "mark.txt").exists():  # like serve.sh: start after the first submit made the spool
        time.sleep(1)
    out.mkdir(mode=0o700, parents=True, exist_ok=True)
    print("fake cp_prove watching", inn, flush=True)
    while not (spool / "stop").exists():
        for f in sorted(inn.glob("*.req")) if inn.exists() else []:
            data = f.read_bytes()[:-NONCE]
            rid = f.stem
            words = struct.unpack("<%dI" % (len(data) // 4), data)
            end = words[words[1024] + 1] if len(words) > 1025 else 0  # next token after the checked range
            time.sleep(2)  # a little proving time
            (out / f"{rid}.y").write_bytes(struct.pack("<I", end))
            (out / f"{rid}.proof").write_bytes(b"FP-MOCK-PROOF-v1" + hashlib.sha256(data).digest())
            os.remove(f)
            print("proved", rid[:12], flush=True)
        time.sleep(1)


if __name__ == "__main__":
    main()
