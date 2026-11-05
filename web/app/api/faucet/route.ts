import fs from "node:fs";
import path from "node:path";
import { Connection, Keypair, LAMPORTS_PER_SOL, PublicKey, SystemProgram, Transaction } from "@solana/web3.js";
import { createAssociatedTokenAccountIdempotentInstruction, createMintToInstruction, getAssociatedTokenAddressSync } from "@solana/spl-token";
import { RPC_URL, USDC_MINT } from "@/lib/program";

// Devnet only: test USDC (and a little SOL for rent) so anyone can try creating and using vaults.
// The faucet key is the mint authority of the test tokens; it holds no real value.
const USDC_GRANT = 10_000n * 1_000_000n;
const SOL_FLOOR = 0.06 * LAMPORTS_PER_SOL;
const SOL_GRANT = 0.08 * LAMPORTS_PER_SOL;
const recent = new Map<string, number>();

function faucetKey(): Keypair | null {
  const env = process.env.FAUCET_SECRET;
  if (env) return Keypair.fromSecretKey(Uint8Array.from(JSON.parse(env)));
  const local = path.join(process.cwd(), "..", "keys", "devnet-faucet.json");
  if (process.env.NODE_ENV !== "production" && fs.existsSync(local)) {
    return Keypair.fromSecretKey(Uint8Array.from(JSON.parse(fs.readFileSync(local, "utf8"))));
  }
  return null;
}

export async function POST(req: Request) {
  let wallet: PublicKey;
  try {
    wallet = new PublicKey((await req.json()).wallet);
  } catch {
    return Response.json({ error: "Send { wallet } as a Solana address." }, { status: 400 });
  }
  const w = wallet.toBase58();
  const last = recent.get(w) ?? 0;
  if (Date.now() - last < 60_000) return Response.json({ error: "One request a minute, please." }, { status: 429 });
  recent.set(w, Date.now());

  const faucet = faucetKey();
  if (!faucet) return Response.json({ error: "Faucet isn't configured on this server." }, { status: 503 });
  const conn = new Connection(RPC_URL, "confirmed");
  const ata = getAssociatedTokenAddressSync(USDC_MINT, wallet);
  const [sol, usdc] = await Promise.all([
    conn.getBalance(wallet),
    conn.getTokenAccountBalance(ata).then((b) => BigInt(b.value.amount)).catch(() => 0n),
  ]);
  const tx = new Transaction();
  const gave: string[] = [];
  if (sol < SOL_FLOOR) {
    tx.add(SystemProgram.transfer({ fromPubkey: faucet.publicKey, toPubkey: wallet, lamports: SOL_GRANT }));
    gave.push(`${SOL_GRANT / LAMPORTS_PER_SOL} SOL`);
  }
  if (usdc < USDC_GRANT / 10n) {
    tx.add(
      createAssociatedTokenAccountIdempotentInstruction(faucet.publicKey, ata, wallet, USDC_MINT),
      createMintToInstruction(USDC_MINT, ata, faucet.publicKey, USDC_GRANT),
    );
    gave.push("10,000 tUSDC");
  }
  if (gave.length === 0) return Response.json({ gave: [], note: "You already have enough test funds." });
  try {
    const sig = await conn.sendTransaction(tx, [faucet]);
    await conn.confirmTransaction(sig, "confirmed");
    return Response.json({ gave, signature: sig });
  } catch (e) {
    console.error("faucet", e);
    return Response.json({ error: "Faucet transaction failed. Try again in a minute." }, { status: 502 });
  }
}
