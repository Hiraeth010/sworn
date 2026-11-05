// Print each recent epoch's recorded proof (kind + URI) for the given vaults.
//   npx tsx scripts/epoch-proofs.ts VAULT [VAULT...]
import { Connection, PublicKey } from "@solana/web3.js";
import { decodeEpoch, pdas, RPC_URL } from "../lib/program";

async function main() {
  const c = new Connection(RPC_URL, "confirmed");
  for (const v of process.argv.slice(2)) {
    for (let i = 1; i <= 40; i++) {
      const k = pdas.epoch(new PublicKey(v), i);
      const a = await c.getAccountInfo(k);
      if (!a) continue;
      const e = decodeEpoch(k.toBase58(), a.data);
      console.log(v.slice(0, 8), `epoch ${i}`, `${a.data.length} B`, e.state, `target ${e.targetPct}`, e.proofKind, e.proofUri.slice(0, 24));
    }
  }
}
main();
