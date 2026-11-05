import "server-only";
import { SERVER_RPC_URL } from "./rpc";
import { cacheLife } from "next/cache";
import {
  VAULT_PROGRAM,
  HOLD,
  decodeVault,
  decodeEpoch,
  decodeTemplate,
  discriminator,
  readPythPrice,
  pythFeedAccount,
  tokenByMint,
  pdas,
  type VaultAccount,
  type EpochAccount,
  type TemplateAccount,
} from "./program";
import { PublicKey } from "@solana/web3.js";
import { promptParts } from "./template";
import type { Values } from "./render";

const bs58 = (b: Buffer) => new PublicKey(b.length === 32 ? b : Buffer.concat([b, Buffer.alloc(32 - b.length)])).toBase58();

async function rpc<T>(method: string, params: unknown[]): Promise<T> {
  const res = await fetch(SERVER_RPC_URL, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params }),
  });
  const j = await res.json();
  if (j.error) throw new Error(`${method}: ${j.error.message}`);
  return j.result as T;
}

type Raw = { pubkey: string; account: { data: [string, string] } };
const b64 = (s: string) => Buffer.from(s, "base64");

// base58 of an 8-byte discriminator (memcmp wants base58)
function b58(bytes: Buffer): string {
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
void bs58;

async function getMultiple(keys: string[]): Promise<(Buffer | null)[]> {
  const out: (Buffer | null)[] = [];
  for (let i = 0; i < keys.length; i += 100) {
    const r = await rpc<{ value: ({ data: [string, string] } | null)[] }>("getMultipleAccounts", [keys.slice(i, i + 100), { encoding: "base64" }]);
    out.push(...r.value.map((a) => (a ? b64(a.data[0]) : null)));
  }
  return out;
}

const tokenAmount = (d: Buffer | null) => (d && d.length >= 72 ? d.readBigUInt64LE(64) : 0n);
const mintSupply = (d: Buffer | null) => (d && d.length >= 44 ? d.readBigUInt64LE(36) : 0n);

export type VaultSummary = VaultAccount & {
  symbol: string;
  usdc: number;
  base: number;
  priceUsd: number;
  navUsd: number;
  basePct: number;
  sharePrice: number;
  supply: number;
  epochs: number;
};

async function summarize(vaults: VaultAccount[]): Promise<VaultSummary[]> {
  const feeds = [...new Set(vaults.map((v) => v.feedId))];
  const keys = [...vaults.flatMap((v) => [v.usdcVault, v.baseVault, v.shareMint]), ...feeds.map((f) => pythFeedAccount(f).toBase58())];
  const data = await getMultiple(keys);
  const prices = new Map(feeds.map((f, i) => [f, readPythPrice(data[vaults.length * 3 + i] ?? new Uint8Array())]));
  return vaults.map((v, i) => {
    const usdc = Number(tokenAmount(data[i * 3])) / 1e6;
    const base = Number(tokenAmount(data[i * 3 + 1])) / 10 ** v.baseDecimals;
    const supply = Number(mintSupply(data[i * 3 + 2])) / 1e6;
    const priceUsd = Number(prices.get(v.feedId)?.pico ?? 0n) / 1e12;
    const navUsd = usdc + base * priceUsd;
    return {
      ...v,
      symbol: tokenByMint(v.baseMint)?.symbol ?? v.baseMint.slice(0, 4),
      usdc,
      base,
      priceUsd,
      navUsd,
      basePct: navUsd > 0 ? Math.round(((base * priceUsd) / navUsd) * 100) : 0,
      sharePrice: supply > 0 ? navUsd / supply : 1,
      supply,
      epochs: Number(v.nextEpoch) - 1,
    };
  });
}

/** Every v2 vault, re-read at most every 30 s. */
export async function listVaults(): Promise<VaultSummary[]> {
  "use cache";
  cacheLife({ stale: 30, revalidate: 30, expire: 3600 });
  try {
    const raw = await rpc<Raw[]>("getProgramAccounts", [
      VAULT_PROGRAM.toBase58(),
      { encoding: "base64", filters: [{ memcmp: { offset: 0, bytes: b58(discriminator("Vault")) } }] },
    ]);
    const vaults: VaultAccount[] = [];
    for (const r of raw) {
      try {
        vaults.push(decodeVault(r.pubkey, b64(r.account.data[0])));
      } catch {
        // v1 vaults (old layout) are skipped
      }
    }
    vaults.sort((a, b) => b.genesisTs - a.genesisTs);
    return await summarize(vaults);
  } catch (e) {
    console.error("listVaults", e);
    return [];
  }
}

export type PromptView = {
  epoch: EpochAccount;
  turns: { role: string; parts: { text: string; slot?: string }[] }[];
  answer: string | null;
};

export type VaultDetail = {
  vault: VaultSummary;
  epochs: EpochAccount[];
  template: TemplateAccount | null;
  latest: PromptView | null;
  creatorFeeShares: number;
  protocolFeeShares: number;
  fetchedAt: number;
};

/** Values the program used for epoch `e`, rebuilt from the epochs before it. */
function valuesFor(v: VaultAccount, e: EpochAccount, earlier: EpochAccount[]): Values {
  const history = earlier.map((x) => x.price).slice(0, 24); // newest first
  const lastSettled = earlier.find((x) => (x.state === "executed" || x.state === "settled") && x.targetPct !== HOLD);
  return {
    price: e.price,
    priceDecimals: v.priceDecimals,
    history,
    basePct: BigInt(e.basePct),
    usdcPct: BigInt(100 - Math.min(100, e.basePct)),
    nav: e.navUsd,
    epoch: BigInt(e.index),
    lastTarget: BigInt(lastSettled ? lastSettled.targetPct : e.basePct),
    hour: BigInt(Math.floor(e.publishTime / 3600) % 24),
  };
}

export async function getVault(address: string): Promise<VaultDetail | null> {
  "use cache";
  cacheLife({ stale: 30, revalidate: 30, expire: 3600 });
  try {
    const [acc] = await getMultiple([address]);
    if (!acc) return null;
    const v = decodeVault(address, acc);
    const [summary] = await summarize([v]);
    const raw = await rpc<Raw[]>("getProgramAccounts", [
      VAULT_PROGRAM.toBase58(),
      {
        encoding: "base64",
        filters: [{ memcmp: { offset: 0, bytes: b58(discriminator("Epoch")) } }, { memcmp: { offset: 8, bytes: address } }],
      },
    ]);
    const epochs = raw.map((r) => decodeEpoch(r.pubkey, b64(r.account.data[0]))).sort((a, b) => b.index - a.index);
    const templateKeys = [...new Set([v.template, ...epochs.slice(0, 1).map((e) => e.template)])].filter((k) => k !== "11111111111111111111111111111111");
    const [tplData, cf, pf] = [await getMultiple(templateKeys), ...(await getMultiple([v.creatorFees, v.protocolFees])).map((d) => Number(tokenAmount(d)) / 1e6)];
    const templates = new Map(templateKeys.map((k, i) => [k, tplData[i] ? decodeTemplate(tplData[i]!) : null]));
    const template = templates.get(v.template) ?? null;

    let latest: PromptView | null = null;
    const e = epochs.find((x) => x.state !== "proving") ?? epochs[0];
    if (e) {
      const t = templates.get(e.template);
      if (t) {
        const earlier = epochs.filter((x) => x.index < e.index);
        const turns = promptParts(t.tokens, valuesFor(v, e, earlier));
        const ans = e.targetPct === HOLD ? null : t.answers.find((a) => a.targetPct === e.targetPct);
        latest = { epoch: e, turns, answer: ans ? String(e.targetPct) : null };
      }
    }
    return {
      vault: summary,
      epochs,
      template,
      latest,
      creatorFeeShares: cf as number,
      protocolFeeShares: pf as number,
      fetchedAt: Date.now(),
    };
  } catch (e) {
    console.error("getVault", e);
    return null;
  }
}

export { pdas };
