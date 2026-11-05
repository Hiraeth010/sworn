"""Sworn prover service, on the GPU box. Keeps the committed INTEGER model loaded and feeds a
long-running `cp_prove -spool` service, so a decision costs seconds, not the 20-minute model load.

Runs with the integer-model package's venv, on its own GPU (serve.sh starts it):
  python sworn_prover.py MODEL_DIR SPOOL_DIR JOBS_DIR [--port 8787]

Listens on 127.0.0.1 only; the PC reaches it through an SSH tunnel. Routes (JSON in and out):
  GET  /health                 {"ready": bool, "load_secs": n, "jobs": n}
  POST /job                    {"prompt_ids": [...], "end_tokens": [...], "max_reply": n}
                               -> {"id": REQUEST_ID, "reply": [...], "range": "a:b"}
                               greedy reply from the integer model, then queued for a proof. The same
                               prompt twice returns the first job (agents retry).
  GET  /job/ID                 {"state": "proving" | "done" | "failed", "reply": [...], "range": "a:b"}
  GET  /job/ID/proof           the proof file (application/octet-stream), once done
  POST /answer                 like /job, without a proof (backtests): {"reply": [...]}

The request file is built by FlashProve's own `spool.py make-request`, and the agent rebuilds the same
bytes on its side (fp-core::request_bytes, checked byte for byte by tests/request_matches_spool.py).
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import integer_model

COMMITMENT = "c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46"
WINDOW = 1024
VOCAB = 202_048
REQUEST_ID = re.compile(r"^[0-9a-f]{64}$")

state = {"model": None, "load_secs": None}
model_lock = threading.Lock()
jobs_lock = threading.Lock()


def generate(prompt, ends, max_reply):
    """Greedy reply, exactly as step0/box/gen_replies.py (the B4/B5 runs)."""
    m = state["model"]
    with model_lock:
        seq = m.new_sequence()
        try:
            reply = [int(m.extend(seq, prompt)[-1])]
            while reply[-1] not in ends and len(reply) < max_reply:
                reply.append(int(m.extend(seq, [reply[-1]])[0]))
        finally:
            m.free(seq)
    return reply


def check_ids(v, what, limit):
    if not isinstance(v, list) or not v or len(v) > limit or not all(isinstance(x, int) and 0 <= x < VOCAB for x in v):
        raise ValueError(f"{what}: a list of 1..{limit} token ids")
    return v


class Service:
    def __init__(self, fp, spool, jobs):
        self.fp, self.spool, self.jobs = Path(fp), Path(spool), Path(jobs)
        self.jobs.mkdir(mode=0o700, parents=True, exist_ok=True)
        # spool.py refuses a spool directory that others can read; make it ourselves, private.
        self.spool.mkdir(mode=0o700, parents=True, exist_ok=True)
        os.chmod(self.spool, 0o700)
        self.index = {}  # prompt sha -> request id
        for f in self.jobs.glob("*.json"):
            j = json.loads(f.read_text())
            self.index[j["prompt_sha"]] = j["id"]

    def job(self, body):
        prompt = check_ids(body.get("prompt_ids"), "prompt_ids", WINDOW - 2)
        ends = set(check_ids(body.get("end_tokens"), "end_tokens", 8))
        max_reply = int(body.get("max_reply", 4))
        if not 2 <= max_reply <= 32 or len(prompt) + max_reply > WINDOW:
            raise ValueError("max_reply: 2..32, and prompt + reply must fit 1,024 tokens")
        key = hashlib.sha256(json.dumps([prompt, sorted(ends), max_reply]).encode()).hexdigest()
        with jobs_lock:
            if key in self.index:
                return self.read(self.index[key])
        reply = generate(prompt, ends, max_reply)
        end = str(reply[-1]) if reply[-1] in ends else "none"
        work = self.jobs / key
        work.mkdir(mode=0o700, exist_ok=True)
        (work / "pair.json").write_text(json.dumps({"prompt_token_ids": prompt, "reply_token_ids": reply}))
        req = work / "request.req"
        req.unlink(missing_ok=True)
        rng = self.spool_py("make-request", str(WINDOW), str(work / "pair.json"), str(work / "pair.json"), end, str(req))
        rid = self.spool_py("submit", str(self.spool), str(req), COMMITMENT)
        if not REQUEST_ID.match(rid):
            raise RuntimeError(f"spool.py submit printed {rid!r}")
        rec = {"id": rid, "prompt_sha": key, "reply": reply, "range": rng, "submitted": time.time()}
        with jobs_lock:
            (self.jobs / f"{rid}.json").write_text(json.dumps(rec))
            self.index[key] = rid
        return self.read(rid)

    def spool_py(self, *args):
        r = subprocess.run(["python3", "integrations/spool.py", *args], cwd=self.fp, capture_output=True, text=True, timeout=120)
        if r.returncode != 0:
            raise RuntimeError(f"spool.py {args[0]}: {r.stderr.strip()[-300:]}")
        return r.stdout.strip()

    def read(self, rid):
        if not REQUEST_ID.match(rid):
            raise KeyError(rid)
        f = self.jobs / f"{rid}.json"
        if not f.exists():
            raise KeyError(rid)
        rec = json.loads(f.read_text())
        out = self.spool / "out"
        st = "done" if (out / f"{rid}.proof").exists() else "failed" if (out / f"{rid}.failed").exists() else "proving"
        return {"id": rid, "state": st, "reply": rec["reply"], "range": rec["range"]}

    def proof(self, rid):
        if not REQUEST_ID.match(rid):
            raise KeyError(rid)
        return (self.spool / "out" / f"{rid}.proof").read_bytes()


def handler(svc):
    class H(BaseHTTPRequestHandler):
        def log_message(self, fmt, *a):
            sys.stderr.write("%s %s\n" % (time.strftime("%H:%M:%S"), fmt % a))

        def send(self, code, body, ctype="application/json"):
            data = body if isinstance(body, bytes) else json.dumps(body).encode()
            self.send_response(code)
            self.send_header("content-type", ctype)
            self.send_header("content-length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def body(self):
            n = int(self.headers.get("content-length", "0"))
            if n > 64_000:
                raise ValueError("body too large")
            return json.loads(self.rfile.read(n) or b"{}")

        def do_GET(self):
            try:
                if self.path == "/health":
                    return self.send(200, {"ready": state["model"] is not None, "load_secs": state["load_secs"], "jobs": len(svc.index)})
                m = re.fullmatch(r"/job/([0-9a-f]{64})(/proof)?", self.path)
                if not m:
                    return self.send(404, {"error": "not found"})
                if m.group(2):
                    return self.send(200, svc.proof(m.group(1)), "application/octet-stream")
                return self.send(200, svc.read(m.group(1)))
            except (KeyError, FileNotFoundError):
                return self.send(404, {"error": "no such job or proof yet"})

        def do_POST(self):
            if state["model"] is None:
                return self.send(503, {"error": "model still loading"})
            try:
                b = self.body()
                if self.path == "/job":
                    return self.send(200, svc.job(b))
                if self.path == "/answer":
                    prompt = check_ids(b.get("prompt_ids"), "prompt_ids", WINDOW - 2)
                    ends = set(check_ids(b.get("end_tokens"), "end_tokens", 8))
                    return self.send(200, {"reply": generate(prompt, ends, min(int(b.get("max_reply", 4)), 32))})
                return self.send(404, {"error": "not found"})
            except ValueError as e:
                return self.send(400, {"error": str(e)})
            except Exception as e:  # noqa: BLE001 — report, keep serving
                return self.send(500, {"error": f"{type(e).__name__}: {e}"[:400]})

    return H


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("model_dir")
    ap.add_argument("spool_dir")
    ap.add_argument("jobs_dir")
    ap.add_argument("--fp", default=str(Path.home() / "fp" / "FlashProve"), help="FlashProve checkout (for integrations/spool.py)")
    ap.add_argument("--port", type=int, default=8787)
    a = ap.parse_args()
    svc = Service(a.fp, a.spool_dir, a.jobs_dir)

    def load():
        t = time.time()
        state["model"] = integer_model.load_from_folder(a.model_dir, "cuda")
        state["load_secs"] = round(time.time() - t)
        print(f"model loaded in {state['load_secs']} s; serving", flush=True)

    threading.Thread(target=load, daemon=True).start()
    srv = ThreadingHTTPServer(("127.0.0.1", a.port), handler(svc))
    print(f"listening on 127.0.0.1:{a.port} (model loading)", flush=True)
    srv.serve_forever()


if __name__ == "__main__":
    main()
