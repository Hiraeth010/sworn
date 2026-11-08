import "server-only";
import { cacheLife } from "next/cache";
import { Connection, PublicKey } from "@solana/web3.js";
import { SERVER_RPC_URL } from "./rpc";
import { AGENT_PROGRAM, KIND, agentDiscriminator, agentPdas, decodeAgent, decodeDecision } from "./agent";
import { FLAGSHIP, VAULT_PROGRAM, coder, decodeEpoch, decodeVault, pdas, tokenByMint } from "./program";
import { decode } from "./tokenizer";
import { proofPublished } from "./proofs";

/** One decision proven by a real FlashProve proof (on-chain proof URI "sworn:<sha>"). */
export type RealProof = {
  kind: "agent" | "vault";
  /** Agent or vault account, its display name, and the decision/epoch account. */
  owner: string;
  ownerName: string;
  account: string;
  index: number;
  ts: number;
  /** The proven reply as text ("HOLD", "80"), and what it did. */
  reply: string;
  outcome: string;
  sha: string;
  job: string;
  published: boolean;
};

// Byte offset of proof_uri in each account (Borsh, after the 8-byte discriminator).
const DECISION_URI_OFFSET = 183;
const EPOCH_URI_OFFSET = 245;
const REAL = Buffer.from("sworn:");

const b58 = (b: Buffer) => {
  const A = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
  const d = [0];
  for (const x of b) {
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
  for (const x of b) {
    if (x) break;
    o += "1";
  }
  for (let i = d.length - 1; i >= 0; i--) o += A[d[i]];
  return o;
};

const STATE_TEXT: Record<string, string> = { executed: "traded", held: "held", voided: "no trade", skipped: "not executed", settled: "settled", proving: "proving" };

async function agentProofs(c: Connection): Promise<RealProof[]> {
  const raw = await c.getProgramAccounts(AGENT_PROGRAM, {
    filters: [{ memcmp: { offset: 0, bytes: b58(agentDiscriminator("Decision")) } }, { memcmp: { offset: DECISION_URI_OFFSET, bytes: b58(REAL) } }],
  });
  const owners = [...new Set(raw.map((r) => new PublicKey(r.account.data.subarray(8, 40)).toBase58()))];
  const infos = owners.length ? await c.getMultipleAccountsInfo(owners.map((o) => new PublicKey(o))) : [];
  const agents = new Map(owners.map((o, i) => [o, infos[i] ? decodeAgent(o, infos[i]!.data) : null]));
  return raw.map((r) => {
    const owner = new PublicKey(r.account.data.subarray(8, 40)).toBase58();
    const d = decodeDecision(r.pubkey.toBase58(), r.account.data);
    const a = agents.get(owner);
    const ans = a && d.answer !== 255 ? a.answers[d.answer] : undefined;
    const sym = a ? (tokenByMint(a.mints[d.slot] ?? "")?.symbol ?? "token") : "token";
    const did = !ans ? "not an allowed reply" : ans.kind === KIND.HOLD ? "hold" : ans.kind === KIND.BUY ? `buy ${sym} with ${ans.pct}% of USDC` : `sell ${ans.pct}% of ${sym}`;
    return {
      kind: "agent",
      owner,
      ownerName: a?.name || `Agent ${owner.slice(0, 4)}…`,
      account: d.address,
      index: d.index,
      ts: d.requestedTs,
      reply: ans ? decode(ans.tokens) : "—",
      outcome: `${did} · ${STATE_TEXT[d.state] ?? d.state}`,
      sha: d.proofSha,
      job: agentPdas.job(new PublicKey(owner), d.index).toBase58(),
      published: false,
    } satisfies RealProof;
  });
}

async function vaultProofs(c: Connection): Promise<RealProof[]> {
  const disc = Buffer.from(coder.accountDiscriminator("Epoch"));
  const raw = await c.getProgramAccounts(VAULT_PROGRAM, {
    filters: [{ memcmp: { offset: 0, bytes: b58(disc) } }, { memcmp: { offset: EPOCH_URI_OFFSET, bytes: b58(REAL) } }],
  });
  const owners = [...new Set(raw.map((r) => new PublicKey(r.account.data.subarray(8, 40)).toBase58()))];
  const infos = owners.length ? await c.getMultipleAccountsInfo(owners.map((o) => new PublicKey(o))) : [];
  const syms = new Map(
    owners.map((o, i) => {
      try {
        return [o, infos[i] ? (tokenByMint(decodeVault(o, infos[i]!.data).baseMint)?.symbol ?? "token") : "token"];
      } catch {
        return [o, "token"];
      }
    }),
  );
  return raw.map((r) => {
    const owner = new PublicKey(r.account.data.subarray(8, 40)).toBase58();
    const e = decodeEpoch(r.pubkey.toBase58(), r.account.data);
    const sym = syms.get(owner) ?? "token";
    const hold = e.targetPct === 255;
    return {
      kind: "vault",
      owner,
      ownerName: `${owner === FLAGSHIP ? "Flagship " : ""}${sym} vault`,
      account: e.address,
      index: e.index,
      ts: e.publishTime,
      reply: hold ? "—" : String(e.targetPct),
      outcome: `${hold ? "hold" : `rebalance to ${e.targetPct}% ${sym}`} · ${STATE_TEXT[e.state] ?? e.state}`,
      sha: e.proofSha,
      job: pdas.job(new PublicKey(owner), e.index).toBase58(),
      published: false,
    } satisfies RealProof;
  });
}

/** Every decision and vault epoch on devnet that settled on a real FlashProve proof, newest first. */
export async function listRealProofs(): Promise<RealProof[]> {
  "use cache";
  cacheLife({ stale: 60, revalidate: 60, expire: 3600 });
  try {
    const c = new Connection(SERVER_RPC_URL, "confirmed");
    const all = [...(await agentProofs(c)), ...(await vaultProofs(c))].filter((p) => p.sha);
    await Promise.all(all.map(async (p) => (p.published = await proofPublished(p.sha))));
    return all.sort((a, b) => b.ts - a.ts);
  } catch (e) {
    console.error("listRealProofs", e);
    return [];
  }
}
