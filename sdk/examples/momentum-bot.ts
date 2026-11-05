// A small momentum agent on Sworn (devnet). Every few minutes it shows the model the tSOL price
// history and its holdings, gets a proven BUY / SELL / HOLD, and executes exactly that.
//
//   npx tsx examples/momentum-bot.ts           one decision, start to finish
//   npx tsx examples/momentum-bot.ts --loop    keep deciding every EVERY_MIN minutes
//
// Env: OPERATOR_KEY (path to a keypair JSON; created if missing), SOLANA_RPC (your own RPC; the
// public devnet one rate-limits), EVERY_MIN (default 15).
import fs from "node:fs";
import path from "node:path";
import { Keypair } from "@solana/web3.js";
import { Sworn, buy, sell, hold } from "../src/index.js";

const KEY = process.env.OPERATOR_KEY ?? ".state/operator.json";
const STATE = ".state/momentum.json";
const EVERY_MIN = Number(process.env.EVERY_MIN ?? 15);

const log = (...a: unknown[]) => console.log(new Date().toISOString().slice(11, 19), ...a);
const sworn = new Sworn({ connection: process.env.SOLANA_RPC, log });
const sol = sworn.network.tokens.find((t) => t.symbol === "tSOL")!;

function loadKey(): Keypair {
  if (fs.existsSync(KEY)) return Keypair.fromSecretKey(Uint8Array.from(JSON.parse(fs.readFileSync(KEY, "utf8"))));
  fs.mkdirSync(path.dirname(KEY), { recursive: true });
  const k = Keypair.generate();
  fs.writeFileSync(KEY, JSON.stringify([...k.secretKey]));
  return k;
}

type State = { agent: string; prices: number[] };
const save = (s: State) => fs.writeFileSync(STATE, JSON.stringify(s, null, 2));

async function setup(op: Keypair): Promise<State> {
  if (fs.existsSync(STATE)) return JSON.parse(fs.readFileSync(STATE, "utf8"));
  // Test SOL for fees and test USDC to trade with.
  const f = await sworn.faucet(op.publicKey).catch((e) => ({ gave: [], note: (e as Error).message }));
  log("faucet:", f.gave.length ? f.gave.join(", ") : f.note);

  // The allowed replies and what each does are fixed when the agent is created.
  const { agent } = await sworn.createAgent(op, {
    name: "Momentum Bot",
    tokens: [sol.mint],
    replies: [
      { reply: "BUY", action: buy(0, 25) }, // spend 25% of the USDC on tSOL
      { reply: "SELL", action: sell(0, 50) }, // sell half the tSOL
      { reply: "HOLD", action: hold() },
    ],
  });
  const a = await sworn.getAgent(agent);
  const usdc = 500n * 10n ** 6n;
  await sworn.deposit(op, a, sworn.network.usdcMint, usdc);
  log(`deposited 500 tUSDC; agent page: ${sworn.links(agent).agent}`);
  const s = { agent: agent.toBase58(), prices: [] };
  save(s);
  return s;
}

async function once(op: Keypair, s: State) {
  const a = await sworn.getAgent(s.agent);
  if (a.open) {
    // A decision from an earlier run: finish it first.
    const r = await sworn.waitForProof(a, a.openIndex);
    await sworn.execute(op, a, a.openIndex);
    return log(`decision ${r.index}: ${r.status}, ${r.action.kind}`);
  }
  const px = (await sworn.price(sol)).usd;
  s.prices = [...s.prices, px].slice(-8);
  save(s);
  const bal = await sworn.balances(a);
  const usdc = Number(bal.usdc) / 1e6;
  const tsol = Number(bal.tokens[0]) / 10 ** sol.decimals;
  const fmt = (x: number) => "$" + x.toFixed(2);
  const prompt = {
    system: "You are Momentum Bot, a trading agent for a small SOL/USDC portfolio. Buy into strength, sell into weakness. Answer with one word: BUY, SELL or HOLD.",
    user: [
      `SOL price now: ${fmt(px)}`,
      `SOL price at your last ${s.prices.length} checks, oldest first: ${s.prices.map(fmt).join(", ")}`,
      `You hold ${usdc.toFixed(2)} USDC and ${tsol.toFixed(4)} SOL (worth ${fmt(tsol * px)}).`,
      "",
      "BUY spends a quarter of the USDC on SOL. SELL sells half of the SOL. HOLD does nothing.",
      "Reply with exactly one word: BUY, SELL or HOLD.",
    ].join("\n"),
  };
  const r = await sworn.decide(op, a, prompt, { slippageBps: 100 });
  log(`decision ${r.index}: proven reply → ${r.action.kind}; check it at ${r.verifyUrl}`);
  if (sworn.network.simulatedProofs) log("(devnet: proofs are simulated by a mock prover until the GPU prover is on)");
}

async function main() {
  const op = loadKey();
  log("operator", op.publicKey.toBase58());
  const s = await setup(op);
  do {
    try {
      await once(op, s);
    } catch (e) {
      log("error:", (e as Error).stack ?? e);
    }
    if (process.argv.includes("--loop")) await new Promise((r) => setTimeout(r, EVERY_MIN * 60_000));
  } while (process.argv.includes("--loop"));
}

main();
