// Devnet end-to-end check of the site's create/deposit code path, signed by a throwaway key instead
// of a browser wallet. Run from web/ with the dev server up:  npx tsx scripts/e2e-create.ts
import fs from "node:fs";
import { Connection, Keypair, LAMPORTS_PER_SOL, SystemProgram, Transaction, sendAndConfirmTransaction } from "@solana/web3.js";
import { createAssociatedTokenAccountIdempotentInstruction, createMintToInstruction, getAssociatedTokenAddressSync } from "@solana/spl-token";
import { buildCreateVault, buildDeposit, prepare, sendAll } from "../lib/tx";
import { TOKENS, USDC_MINT, decodeVault, pdas, RPC_URL } from "../lib/program";

const key = (p: string) => Keypair.fromSecretKey(Uint8Array.from(JSON.parse(fs.readFileSync(p, "utf8"))));

async function main() {
  const conn = new Connection(RPC_URL, "confirmed");
  const deployer = key("../keys/devnet-deployer.json");
  const faucet = key("../keys/devnet-faucet.json");
  const user = Keypair.generate();
  console.log("test creator", user.publicKey.toBase58());

  // Fund like the faucet would.
  const ata = getAssociatedTokenAddressSync(USDC_MINT, user.publicKey);
  await sendAndConfirmTransaction(conn, new Transaction().add(SystemProgram.transfer({ fromPubkey: deployer.publicKey, toPubkey: user.publicKey, lamports: 0.08 * LAMPORTS_PER_SOL })), [deployer]);
  await sendAndConfirmTransaction(
    conn,
    new Transaction().add(createAssociatedTokenAccountIdempotentInstruction(faucet.publicKey, ata, user.publicKey, USDC_MINT), createMintToInstruction(USDC_MINT, ata, faucet.publicKey, 1_000_000_000n)),
    [faucet],
  );

  const bonk = TOKENS.find((t) => t.symbol === "tBONK")!;
  const body = {
    system: "You are a cautious crypto fund manager. You always answer with a single number and nothing else.",
    user:
      "BONK price now: ${price}. Four epochs ago: ${price_ago:4}. Over the last 12 epochs the high was ${high:12} and the low ${low:12}.\n" +
      "The vault holds {base_pct}% BONK and {usdc_pct}% USDC, worth ${nav}. Your last target was {last_target}% BONK. It is hour {hour} UTC.\n\n" +
      "Choose the BONK allocation from exactly these options: 0, 25, 50, 75, 100. Reply with only the number.",
    answers: ["0", "25", "50", "75", "100"].map((a) => ({ text: a, pct: Number(a) })),
    priceDecimals: bonk.price_decimals,
  };
  const built = await fetch("http://localhost:3064/api/template", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) }).then((r) => r.json());
  if (!built.ok) throw new Error("template: " + built.errors.join("; "));
  console.log(`template ${built.template.length} tokens (worst case ${built.worstLen}), inputs: ${built.slots.join(", ")}`);

  const { vault, txs } = await buildCreateVault(
    conn,
    user.publicKey,
    { name: "BONK momentum (test)", token: bonk, epochSecs: 900, maxMoveBps: 2500, maxSlippageBps: 100, creatorMgmtBps: 200, creatorPerfBps: 2000, maxNavUsd: 50_000, priceDecimals: bonk.price_decimals, priceStep: bonk.price_step },
    built,
  );
  await prepare(conn, user.publicKey, txs);
  txs.forEach((t) => t.partialSign(user));
  console.log(`signing ${txs.length} transactions (one wallet approval in the browser)`);
  await sendAll(conn, txs, (i, sig) => console.log(`  tx ${i + 1}/${txs.length} ${sig.slice(0, 12)}…`));
  console.log("vault", vault.toBase58());

  const acc = await conn.getAccountInfo(vault);
  const v = decodeVault(vault.toBase58(), acc!.data);
  console.log("decoded:", v.name, v.baseMint === bonk.mint ? "tBONK" : "?", `fees ${v.creatorMgmtBps}/${v.creatorPerfBps} bps`, "template", v.template === pdas.template(vault, 1).toBase58() ? "active" : "NOT ACTIVE");

  const dep = await buildDeposit(conn, user.publicKey, v, 250_000_000n);
  await prepare(conn, user.publicKey, [dep]);
  dep.partialSign(user);
  await sendAll(conn, [dep]);
  const shares = await conn.getTokenAccountBalance(getAssociatedTokenAddressSync(pdas.shares(vault), user.publicKey));
  console.log("deposited 250 tUSDC, shares:", shares.value.uiAmountString);
  fs.writeFileSync("../devnet/e2e-vault.json", JSON.stringify({ vault: vault.toBase58(), creator: user.publicKey.toBase58() }, null, 2) + "\n");
}

main().catch((e) => {
  console.error(e.message ?? e);
  if (e.logs) console.error(e.logs.join("\n"));
  process.exit(1);
});
