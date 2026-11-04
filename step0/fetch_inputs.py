"""Download the three calibration-set inputs at FlashProve's pinned revisions and check their sums.

The two Llama tokenizers are Meta-gated: log in first with `hf auth login` (your own token, read access).
Files land in step0/data/ (gitignored).

  step0/.venv/Scripts/python.exe step0/fetch_inputs.py
"""

import hashlib
import shutil
import sys
from pathlib import Path

from huggingface_hub import hf_hub_download
from huggingface_hub.errors import GatedRepoError, RepositoryNotFoundError

DATA = Path(__file__).resolve().parent / "data"

# Same pins as FlashProve/scales/make_calibration_set.py INPUTS.
INPUTS = [
    ("wikitext-train.parquet", "Salesforce/wikitext", "dataset", "b08601e04326c79dfdd32d625aee71d232d685c3",
     "wikitext-2-raw-v1/train-00000-of-00001.parquet", "e83889baabc497075506f91975be5fac0d45c5290b6b20582c8cd1e853d0c9f7"),
    ("llama2-tokenizer.json", "meta-llama/Llama-2-7b-hf", "model", "01c7f73d771dfac7d292323805ebc428287df4f9",
     "tokenizer.json", "bcd04f0eadf90287bd26e1a183ac487d8a141b09b06aecb7725bbdd343640f2e"),
    ("llama4-tokenizer.json", "meta-llama/Llama-4-Maverick-17B-128E-Instruct", "model", "73d14711bcc77c16df3470856949c3764056b617",
     "tokenizer.json", "172c9eb4beafc72601690da3ccfcede5c2e6806a8d5ec1fca33e22acea8023a4"),
]


def sha256(p: Path) -> str:
    h = hashlib.sha256()
    with p.open("rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def main():
    DATA.mkdir(exist_ok=True)
    ok = True
    for name, repo, kind, rev, path, want in INPUTS:
        dest = DATA / name
        if not (dest.exists() and sha256(dest) == want):
            try:
                got = hf_hub_download(repo, path, repo_type=kind, revision=rev, local_dir=DATA / "_hf")
            except (GatedRepoError, RepositoryNotFoundError) as e:
                print(f"NO ACCESS  {repo}: log in with `hf auth login` using the account Meta approved ({type(e).__name__})")
                ok = False
                continue
            shutil.copyfile(got, dest)
        s = sha256(dest)
        good = s == want
        ok &= good
        print(f"{'OK' if good else 'BAD SUM':9s}  {name}  {dest.stat().st_size:,} bytes")
    shutil.rmtree(DATA / "_hf", ignore_errors=True)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
