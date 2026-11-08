// Publish real FlashProve proofs so anyone can download and check them.
// Uploads every real proof in devnet/proofs (mock proofs are 48 bytes and stay local) to the site's
// Vercel Blob store at proofs/<sha256>.proof, served as https://swornai.io/proofs/<sha256>.
//
//   cd web; npx tsx scripts/upload-proofs.mts           upload what's new, then exit
//   cd web; npx tsx scripts/upload-proofs.mts --watch   keep checking every 30 s (run_agents.sh REAL=1)
//
// Auth: BLOB_READ_WRITE_TOKEN (env or web/.env.local) if set; otherwise the Vercel CLI login (OIDC,
// renewed automatically; needs the store connected to the Development environment). Run from web/.
import { createHash } from "node:crypto";
import { createReadStream, readFileSync, readdirSync, statSync, appendFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { head, put } from "@vercel/blob";

process.env.BLOB_STORE_ID ||= "store_3PknySYWeMAAsOVA";
const ENV_LOCAL = join(import.meta.dirname, "..", ".env.local");
const token =
  process.env.BLOB_READ_WRITE_TOKEN ||
  (existsSync(ENV_LOCAL) ? /^BLOB_READ_WRITE_TOKEN="?([^"\r\n]+)"?/m.exec(readFileSync(ENV_LOCAL, "utf8"))?.[1] : undefined);
const auth = token ? { token } : {};
const DIR = join(import.meta.dirname, "..", "..", "devnet", "proofs");
const DONE = join(DIR, "uploaded.txt"); // one sha per line
const MIN_REAL = 1_000_000; // real proofs are ~18.8 MB

function sha256File(path: string): Promise<string> {
  return new Promise((resolve, reject) => {
    const h = createHash("sha256");
    createReadStream(path).on("data", (c) => h.update(c)).on("end", () => resolve(h.digest("hex"))).on("error", reject);
  });
}

async function pass() {
  const done = new Set(existsSync(DONE) ? readFileSync(DONE, "utf8").split(/\s+/).filter(Boolean) : []);
  for (const f of readdirSync(DIR)) {
    const m = /^([0-9a-f]{64})\.proof$/.exec(f);
    if (!m || done.has(m[1])) continue;
    const path = join(DIR, f);
    if (statSync(path).size < MIN_REAL) continue;
    const sha = m[1];
    if ((await sha256File(path)) !== sha) {
      console.error(`${new Date().toISOString()} skip ${f}: contents don't match its sha256 name`);
      continue;
    }
    const name = `proofs/${sha}.proof`;
    const there = await head(name, auth).catch(() => null);
    if (!there) {
      const b = await put(name, createReadStream(path), {
        ...auth,
        access: "public",
        addRandomSuffix: false,
        allowOverwrite: true,
        multipart: true,
        contentType: "application/octet-stream",
        cacheControlMaxAge: 31536000, // content-addressed: never changes
      });
      console.log(`${new Date().toISOString()} uploaded ${sha.slice(0, 12)} ${(statSync(path).size / 1e6).toFixed(1)} MB ${b.url}`);
    } else {
      console.log(`${new Date().toISOString()} already public ${sha.slice(0, 12)}`);
    }
    appendFileSync(DONE, sha + "\n");
  }
}

if (process.argv.includes("--watch")) {
  for (;;) {
    await pass().catch((e) => console.error(`${new Date().toISOString()} upload pass failed: ${e?.message ?? e}`));
    await new Promise((r) => setTimeout(r, 30_000));
  }
} else {
  await pass();
}
