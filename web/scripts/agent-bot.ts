// BONK Bot: a demo AI agent that trades through an agent vault, the way any outside agent would.
// Each cycle it writes a prompt from live data (Pyth tBONK price, its price history, its holdings),
// asks for a proven decision, and when the proof is final executes exactly what the reply says.
//
//   npx tsx scripts/agent-bot.ts            one step (create if needed, then request or execute)
//   npx tsx scripts/agent-bot.ts --loop     keep going (checks every minute, decides every 15 minutes)
//
// Env: SWORN_API (default https://swornai.io) for /api/tokenize. Devnet only: funds itself from the
// deployer key and the test-token faucet key.
import fs from "node:fs";
import { Connection, Keypair, LAMPORTS_PER_SOL, PublicKey, SystemProgram, Transaction, sendAndConfirmTransaction } from "@solana/web3.js";
import { createMintToInstruction } from "@solana/spl-token";
import { RPC_URL, TOKENS, USDC_MINT, readPythPrice, pythFeedAccount } from "../lib/program";
import { KIND, agentPdas, buildCreateAgent, buildExecuteDecision, buildRequestDecision, decodeAgent, type AgentAccount } from "../lib/agent";

const API = process.env.SWORN_API ?? "https://swornai.io";
const STATE = "../devnet/agent-demo.json";
const KEY = "../keys/devnet-agent-demo.json";
const EVERY_SECS = 15 * 60;
const JOB_STATUS = ["posted", "attested", "challenged", "final", "rejected", "expired", "voided"];
const bonk = TOKENS.find((t) => t.symbol === "tBONK")!;

const readKey = (p: string) => Keypair.fromSecretKey(Uint8Array.from(JSON.parse(fs.readFileSync(p, "utf8"))));
function loadOrMakeKey(p: string) {
  if (fs.existsSync(p)) return readKey(p);
  const k = Keypair.generate();
  fs.writeFileSync(p, JSON.stringify([...k.secretKey]));
  return k;
}
const log = (...a: unknown[]) => console.log(new Date().toISOString().slice(11, 19), ...a);

async function api(path: string, body: unknown) {
  const r = await fetch(`${API}${path}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  const j = await r.json();
  if (!r.ok || j.error) throw new Error(`${path}: ${j.error ?? r.status}`);
  return j;
}

async function send(conn: Connection, txs: Transaction[], signer: Keypair) {
  for (const t of txs) await sendAndConfirmTransaction(conn, t, [signer], { commitment: "confirmed" });
}

type State = { agent: string; id: string; lastRequest: number; prices: { t: number; p: number }[] };

async function ensureAgent(conn: Connection, op: Keypair): Promise<State> {
  const deployer = readKey("../keys/devnet-deployer.json");
  if ((await conn.getBalance(op.publicKey)) < 0.1 * LAMPORTS_PER_SOL) {
    await sendAndConfirmTransaction(conn, new Transaction().add(SystemProgram.transfer({ fromPubkey: deployer.publicKey, toPubkey: op.publicKey, lamports: 0.4 * LAMPORTS_PER_SOL })), [deployer]);
    log("funded operator with 0.4 devnet SOL");
  }
  if (fs.existsSync(STATE)) return JSON.parse(fs.readFileSync(STATE, "utf8"));
  const { answers } = await api("/api/tokenize", { answers: ["BUY", "SELL", "HOLD"] });
  const table = [
    { tokens: answers[0], kind: KIND.BUY, slot: 0, pct: 25 },
    { tokens: answers[1], kind: KIND.SELL, slot: 0, pct: 50 },
    { tokens: answers[2], kind: KIND.HOLD, slot: 0, pct: 0 },
  ];
  const maxReply = Math.max(...table.map((a) => a.tokens.length)) + 1;
  const { agent, id, txs } = await buildCreateAgent(conn, op.publicKey, { name: "BONK Bot", mints: [bonk.mint], maxReply, answers: table });
  await send(conn, txs, op);
  // Starting money: 1,000 tUSDC into the agent's own USDC account (its operator's funds).
  const faucet = readKey("../keys/devnet-faucet.json");
  await sendAndConfirmTransaction(conn, new Transaction().add(createMintToInstruction(USDC_MINT, agentPdas.hold(agent, USDC_MINT), faucet.publicKey, 1_000_000_000n)), [faucet]);
  const st: State = { agent: agent.toBase58(), id: id.toString(), lastRequest: 0, prices: [] };
  fs.writeFileSync(STATE, JSON.stringify(st, null, 2));
  log("created agent", st.agent, "replies", answers.map((a: number[]) => a.join("+")).join(" / "));
  return st;
}

async function balances(conn: Connection, a: AgentAccount) {
  const [u, b] = await Promise.all([a.usdcHold, a.holds[0]].map((k) => conn.getTokenAccountBalance(new PublicKey(k)).then((x) => BigInt(x.value.amount))));
  return { usdc: u, bonk: b };
}

async function step(conn: Connection, op: Keypair, st: State) {
  const acc = await conn.getAccountInfo(new PublicKey(st.agent));
  const a = decodeAgent(st.agent, acc!.data);
  const px = readPythPrice((await conn.getAccountInfo(pythFeedAccount(bonk.feed_id)))!.data)!;
  const now = Math.floor(Date.now() / 1000);

  if (a.open) {
    const idx = a.openIndex;
    const job = await conn.getAccountInfo(agentPdas.job(new PublicKey(st.agent), idx));
    if (!job) return log(`decision ${idx}: no job yet`);
    const d = job.data.subarray(8);
    const status = d[342];
    if (JOB_STATUS[status] !== "final") return log(`decision ${idx}: job ${JOB_STATUS[status]}`);
    const replyLen = d.readUInt16LE(340);
    const reply = Array.from({ length: replyLen }, (_, i) => d.readUInt32LE(344 + i * 4));
    const body = reply.slice(0, -1);
    const i = a.answers.findIndex((x) => x.tokens.length === body.length && x.tokens.every((t, k) => t === body[k]));
    const ans = i >= 0 ? a.answers[i] : { kind: KIND.HOLD, slot: 0, pct: 0 };
    const bal = await balances(conn, a);
    const src = ans.kind === KIND.BUY ? bal.usdc : bal.bonk;
    const amountIn = (src * BigInt(ans.pct)) / 100n;
    // Our own slippage limit: 1% under the oracle.
    const fair = ans.kind === KIND.BUY ? (amountIn * 1_000_000n * 10n ** BigInt(bonk.decimals)) / px.pico : (amountIn * px.pico) / 10n ** BigInt(bonk.decimals) / 1_000_000n;
    const minOut = (fair * 99n) / 100n;
    const label = i < 0 ? "an unknown reply" : ["HOLD", "BUY", "SELL"][ans.kind];
    log(`decision ${idx}: proven reply = ${label}; executing`);
    const tx = await buildExecuteDecision(conn, op.publicKey, a, idx, ans, amountIn, minOut, ans.kind === KIND.HOLD || amountIn === 0n ? undefined : bonk);
    await send(conn, [tx], op);
    return log(`decision ${idx}: done`);
  }

  if (now - st.lastRequest < EVERY_SECS) return;
  const usd = Number(px.pico) / 1e12;
  st.prices = [...st.prices, { t: now, p: usd }].slice(-12);
  const bal = await balances(conn, a);
  const usdc = Number(bal.usdc) / 1e6;
  const bk = Number(bal.bonk) / 10 ** bonk.decimals;
  const fmt = (p: number) => p.toPrecision(4);
  const first = st.prices[0].p;
  const change = ((usd - first) / first) * 100;
  const system = "You are BONK Bot, an autonomous trading agent managing a small portfolio of BONK and USDC. You always answer with exactly one word: BUY, SELL or HOLD.";
  const user = [
    `Time (UTC): ${new Date(now * 1000).toISOString().slice(0, 16).replace("T", " ")}`,
    `BONK price now: $${fmt(usd)}`,
    `BONK price at each of your last ${st.prices.length} checks, oldest first: ${st.prices.map((x) => "$" + fmt(x.p)).join(", ")}`,
    `Change since the oldest: ${change >= 0 ? "up" : "down"} ${Math.abs(change).toFixed(2)}%`,
    `You hold ${usdc.toFixed(2)} USDC and ${bk.toLocaleString("en-US", { maximumFractionDigits: 0 })} BONK (worth $${(bk * usd).toFixed(2)}).`,
    "",
    "BUY spends a quarter of the USDC on BONK. SELL sells half of the BONK. HOLD does nothing.",
    "Reply with exactly one word: BUY, SELL or HOLD.",
  ].join("\n");
  const { ids, count, fits } = await api("/api/tokenize", { system, user });
  if (!fits) throw new Error(`prompt too long: ${count} tokens`);
  const { index, txs } = await buildRequestDecision(conn, op.publicKey, a, ids);
  await send(conn, txs, op);
  st.lastRequest = now;
  fs.writeFileSync(STATE, JSON.stringify(st, null, 2));
  log(`decision ${index}: requested (${count}-token prompt, BONK $${fmt(usd)})`);
}

async function main() {
  const conn = new Connection(RPC_URL, "confirmed");
  const op = loadOrMakeKey(KEY);
  const st = await ensureAgent(conn, op);
  log("BONK Bot", st.agent, "operator", op.publicKey.toBase58());
  do {
    try {
      await step(conn, op, st);
    } catch (e) {
      log("error:", (e as Error).message?.split("\n")[0]);
    }
    if (process.argv.includes("--loop")) await new Promise((r) => setTimeout(r, 60_000));
  } while (process.argv.includes("--loop"));
}

main();
