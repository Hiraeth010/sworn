import "server-only";
import { SERVER_RPC_URL } from "./rpc";
import { cacheLife } from "next/cache";
import { Connection, PublicKey } from "@solana/web3.js";
import { TOKENS, pdas, pythFeedAccount, readPythPrice, decodeEpoch, epochLabel } from "./program";
import { listVaults } from "./vaults";
import { listAgents } from "./agents-data";
import { agentPdas, decodeDecision } from "./agent";

export type Level = "ok" | "warn" | "down";
export type Check = { group: string; name: string; href?: string; level: Level; detail: string };
export type Status = { level: Level; checks: Check[]; chainTime: number; checkedAt: number };

const worst = (a: Level, b: Level): Level => (a === "down" || b === "down" ? "down" : a === "warn" || b === "warn" ? "warn" : "ok");
const ago = (s: number) => (s < 90 ? `${Math.round(s)} s` : s < 5400 ? `${Math.round(s / 60)} min` : `${(s / 3600).toFixed(1)} h`);

/** Health of the devnet deployment, judged from the chain itself (re-checked every 30 s). */
export async function getStatus(): Promise<Status> {
  "use cache";
  cacheLife({ stale: 30, revalidate: 30, expire: 600 });
  const checks: Check[] = [];
  const conn = new Connection(SERVER_RPC_URL, "confirmed");
  let now = Math.floor(Date.now() / 1000);
  try {
    const slot = await conn.getSlot();
    now = (await conn.getBlockTime(slot)) ?? now;
    checks.push({ group: "Network", name: "Solana devnet RPC", level: "ok", detail: `answering, slot ${slot.toLocaleString("en-US")}` });
  } catch (e) {
    checks.push({ group: "Network", name: "Solana devnet RPC", level: "down", detail: `not answering: ${(e as Error).message.slice(0, 80)}` });
    return { level: "down", checks, chainTime: now, checkedAt: Date.now() };
  }

  // Price feeds: every vault and agent trade depends on them.
  const feeds = await conn.getMultipleAccountsInfo(TOKENS.map((t) => pythFeedAccount(t.feed_id)));
  TOKENS.forEach((t, i) => {
    const p = readPythPrice(feeds[i]?.data ?? new Uint8Array());
    const age = p ? now - p.publishTime : Infinity;
    checks.push({
      group: "Price feeds (Pyth)",
      name: `${t.symbol.slice(1)}/USD`,
      level: age < 600 ? "ok" : age < 1800 ? "warn" : "down",
      detail: p ? `last update ${ago(age)} ago` : "unreadable",
    });
  });

  // Vaults: the keeper should snapshot every epoch, and no epoch should sit open for long.
  const vaults = await listVaults();
  const latest = await conn.getMultipleAccountsInfo(vaults.map((v) => pdas.epoch(new PublicKey(v.address), v.nextEpoch - 1n)));
  vaults.forEach((v, i) => {
    const a = latest[i];
    const e = a ? decodeEpoch("", a.data) : null;
    const since = e ? now - e.publishTime : now - v.genesisTs;
    const cadence = v.epochSecs;
    let level: Level = "ok";
    let detail = e ? `epoch ${e.index} ${ago(since)} ago (${epochLabel(cadence)}), ${e.state === "proving" ? "proving" : e.state}` : `no epoch yet, created ${ago(since)} ago`;
    if (e && e.state === "proving" && since > 900) {
      level = since > 1800 ? "down" : "warn";
      detail = `epoch ${e.index} waiting for a proof for ${ago(since)}`;
    } else if (since > 2 * cadence + 600) {
      level = since > 4 * cadence ? "down" : "warn";
      detail = `last epoch ${ago(since)} ago, expected ${epochLabel(cadence)}`;
    }
    checks.push({ group: "Vaults (keeper + prover)", name: v.name || v.address.slice(0, 8), href: `/vaults/${v.address}`, level, detail });
  });

  // Agents: an open decision should finish within the attest + challenge + execute windows.
  const agents = await listAgents();
  const open = await conn.getMultipleAccountsInfo(agents.map((a) => agentPdas.decision(new PublicKey(a.address), Math.max(0, a.nextDecision - 1))));
  agents.forEach((a, i) => {
    const d = open[i] ? decodeDecision("", open[i]!.data) : null;
    if (!d) {
      checks.push({ group: "Agents", name: a.name, href: `/agents/${a.address}`, level: "ok", detail: "no decisions yet" });
      return;
    }
    const since = now - d.requestedTs;
    const level: Level = d.state === "requested" ? (since > 3600 ? "down" : since > 1800 ? "warn" : "ok") : "ok";
    checks.push({
      group: "Agents",
      name: a.name,
      href: `/agents/${a.address}`,
      level,
      detail: d.state === "requested" ? `decision ${d.index} open for ${ago(since)}` : `decision ${d.index} ${d.state} (${ago(since)} ago)`,
    });
  });

  return { level: checks.reduce<Level>((l, c) => worst(l, c.level), "ok"), checks, chainTime: now, checkedAt: Date.now() };
}
