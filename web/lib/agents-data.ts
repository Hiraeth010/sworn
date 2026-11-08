import "server-only";
import { SERVER_RPC_URL } from "./rpc";
import { cacheLife } from "next/cache";
import { Connection, PublicKey } from "@solana/web3.js";
import { readPythPrice, pythFeedAccount, tokenByMint } from "./program";
import { AGENT_PROGRAM, agentDiscriminator, decodeAgent, decodeDecision, fetchDecisionPrompt, type AgentAccount, type DecisionAccount } from "./agent";
import { chatTurns } from "./template";
import { decode } from "./tokenizer";

const conn = () => new Connection(SERVER_RPC_URL, "confirmed");

function encode58(bytes: Buffer): string {
  const A = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
  const d = [0];
  for (const x of bytes) {
    let c = x;
    for (let i = 0; i < d.length; i++) {
      c += d[i] << 8;
      d[i] = c % 58;
      c = (c / 58) | 0;
    }
    while (c) {
      d.push(c % 58);
      c = (c / 58) | 0;
    }
  }
  let o = "";
  for (const x of bytes) {
    if (x) break;
    o += "1";
  }
  for (let i = d.length - 1; i >= 0; i--) o += A[d[i]];
  return o;
}

export type Holding = { mint: string; symbol: string; amount: number; usd: number; price: number };
export type AgentSummary = AgentAccount & { holdings: Holding[]; valueUsd: number; replies: string[] };

async function summarize(c: Connection, agents: AgentAccount[]): Promise<AgentSummary[]> {
  const holdKeys = agents.flatMap((a) => [a.usdcHold, ...a.holds]);
  const mints = [...new Set(agents.flatMap((a) => a.mints))];
  const feeds = mints.map((m) => tokenByMint(m)).map((t) => (t ? pythFeedAccount(t.feed_id) : PublicKey.default));
  const accs = await c.getMultipleAccountsInfo([...holdKeys, ...feeds].map((k) => new PublicKey(k)));
  const amount = (i: number) => {
    const d = accs[i]?.data;
    return d && d.length >= 72 ? Number(Buffer.from(d).readBigUInt64LE(64)) : 0;
  };
  const prices = new Map(mints.map((m, i) => [m, Number(readPythPrice(accs[holdKeys.length + i]?.data ?? new Uint8Array())?.pico ?? 0n) / 1e12]));
  let k = 0;
  return agents.map((a) => {
    const usdc = amount(k++) / 1e6;
    const holdings: Holding[] = [{ mint: "USDC", symbol: "tUSDC", amount: usdc, usd: usdc, price: 1 }];
    for (const m of a.mints) {
      const t = tokenByMint(m);
      const amt = amount(k++) / 10 ** (t?.decimals ?? 0);
      const price = prices.get(m) ?? 0;
      holdings.push({ mint: m, symbol: t?.symbol ?? m.slice(0, 4), amount: amt, usd: amt * price, price });
    }
    const replies = a.answers.map((x) => decode(x.tokens));
    return { ...a, holdings, valueUsd: holdings.reduce((s, h) => s + h.usd, 0), replies };
  });
}

export async function listAgents(): Promise<AgentSummary[]> {
  "use cache";
  cacheLife({ stale: 30, revalidate: 30, expire: 3600 });
  try {
    const c = conn();
    const raw = await c.getProgramAccounts(AGENT_PROGRAM, { filters: [{ memcmp: { offset: 0, bytes: encode58(agentDiscriminator("Agent")) } }] });
    const agents = raw.map((r) => decodeAgent(r.pubkey.toBase58(), r.account.data)).sort((a, b) => b.createdTs - a.createdTs);
    return await summarize(c, agents);
  } catch (e) {
    console.error("listAgents", e);
    return [];
  }
}

export type DecisionView = DecisionAccount & {
  reply: string | null;
  turns: { role: string; parts: { text: string }[] }[] | null;
};

export type AgentDetail = { agent: AgentSummary; decisions: DecisionView[] };

export async function getAgent(address: string): Promise<AgentDetail | null> {
  "use cache";
  cacheLife({ stale: 30, revalidate: 30, expire: 3600 });
  try {
    const c = conn();
    const acc = await c.getAccountInfo(new PublicKey(address));
    if (!acc || !acc.owner.equals(AGENT_PROGRAM)) return null;
    const a = decodeAgent(address, acc.data);
    const [agent] = await summarize(c, [a]);
    const raw = await c.getProgramAccounts(AGENT_PROGRAM, {
      filters: [{ memcmp: { offset: 0, bytes: encode58(agentDiscriminator("Decision")) } }, { memcmp: { offset: 8, bytes: address } }],
    });
    const ds = raw.map((r) => decodeDecision(r.pubkey.toBase58(), r.account.data)).sort((x, y) => y.index - x.index);
    // The full prompt of the latest few decisions, read back from the request's log.
    const decisions: DecisionView[] = await Promise.all(
      ds.map(async (d, i) => {
        const reply = d.answer !== 255 && agent.answers[d.answer] ? decode(agent.answers[d.answer].tokens) : null;
        let turns: DecisionView["turns"] = null;
        if (i < 6 || d.proofKind === "real") {
          const ids = await fetchDecisionPrompt(c, d).catch(() => null);
          turns = ids ? chatTurns(ids) : null;
        }
        return { ...d, reply, turns };
      }),
    );
    return { agent, decisions };
  } catch (e) {
    console.error("getAgent", e);
    return null;
  }
}

