import { cacheLife } from "next/cache";

// Devnet deployment (devnet/devnet.json in the repo).
export const RPC = process.env.SOLANA_RPC ?? "https://api.devnet.solana.com";
export const CLUSTER = "devnet";
export const ADDR = {
  vault: "Hni9uuLCCzNDMqMVaKn4BgFfcQGxsAYkmEVnFj2rLfw6",
  provenVault: "C6xWgqzw4K1UMXR5CfhPTDb29Jn1qE7xK3zjPWjT3YVR",
  proofRegistry: "2K6xEPgBmr9BpRHv1LPLZszDupHnytNzWqB7QKUBeBR4",
  model: "FU36g5HVDbKJkw8iVkqgFgFoJuqnhHshQfHXDeXD1L9Y",
  usdcVault: "HoxXB5CWpQtatMBx9noyjjnSLXFBrFvX1Ak7mawEpA88",
  solVault: "8eVg6qnWa97AkvKBV55nucA9PbFuM15uL51rxNnQvLEk",
};
// Published public-weights Llama 4 Maverick commitment (reproduced on H100s in phase B).
export const MODEL_COMMITMENT = "c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46";

export const explorer = (addr: string) => `https://explorer.solana.com/address/${addr}?cluster=${CLUSTER}`;

const HOLD = 255;
const EPOCH_SIZE = 8 + 197;

export type EpochState = "snapshotted" | "settled" | "executed" | "voided";
export type Decision = { kind: "hold" } | { kind: "buy" | "sell" | "stay"; target: number };

export type Epoch = {
  address: string;
  index: number;
  state: EpochState;
  publishTime: number;
  priceCents: number;
  prevPriceCents: number;
  navUsd: number;
  solPct: number;
  decision: Decision;
  settledTs: number;
  /** USDC (6 dp) or lamports spent / received by the trade. */
  spent: number;
  received: number;
};

export type VaultView = {
  genesisTs: number;
  epochSecs: number;
  maxMoveBps: number;
  maxSlippageBps: number;
  epochOpen: boolean;
  nextEpoch: number;
  lastPriceCents: number;
  usdc: number;
  sol: number;
  epochs: Epoch[];
  fetchedAt: number;
};

async function rpc<T>(method: string, params: unknown[]): Promise<T> {
  const res = await fetch(RPC, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params }),
  });
  const j = await res.json();
  if (j.error) throw new Error(`${method}: ${j.error.message}`);
  return j.result as T;
}

const view = (b64: string) => {
  const buf = Buffer.from(b64, "base64");
  return { buf, dv: new DataView(buf.buffer, buf.byteOffset, buf.byteLength) };
};

function decodeEpoch(address: string, b64: string): Epoch {
  const { dv } = view(b64);
  const u64 = (o: number) => Number(dv.getBigUint64(o, true));
  const i64 = (o: number) => Number(dv.getBigInt64(o, true));
  const stateByte = dv.getUint8(112);
  const solPct = u64(161);
  const target = dv.getUint8(171);
  const decision: Decision =
    target === HOLD
      ? { kind: "hold" }
      : { kind: target > solPct ? "buy" : target < solPct ? "sell" : "stay", target };
  return {
    address,
    index: u64(40),
    state: (["snapshotted", "settled", "executed", "voided"] as const)[stateByte] ?? "voided",
    publishTime: i64(113),
    priceCents: u64(121),
    prevPriceCents: u64(129),
    navUsd: u64(153),
    solPct,
    decision,
    settledTs: i64(172),
    spent: u64(188),
    received: u64(196),
  };
}

type AccountInfo = { data: [string, string] } | null;
type TokenInfo = { data: { parsed: { info: { tokenAmount: { uiAmount: number } } } } } | null;

/** The live vault, re-read from devnet at most every 30 s. */
export async function getVault(): Promise<VaultView | null> {
  "use cache";
  cacheLife({ stale: 30, revalidate: 30, expire: 3600 });
  try {
    const [vaultAcc, epochAccs, tokens] = await Promise.all([
      rpc<{ value: AccountInfo }>("getAccountInfo", [ADDR.vault, { encoding: "base64" }]),
      rpc<{ pubkey: string; account: { data: [string, string] } }[]>("getProgramAccounts", [
        ADDR.provenVault,
        { encoding: "base64", filters: [{ dataSize: EPOCH_SIZE }, { memcmp: { offset: 8, bytes: ADDR.vault } }] },
      ]),
      rpc<{ value: TokenInfo[] }>("getMultipleAccounts", [[ADDR.usdcVault, ADDR.solVault], { encoding: "jsonParsed" }]),
    ]);
    if (!vaultAcc.value) return null;
    const { dv } = view(vaultAcc.value.data[0]);
    const epochs = epochAccs.map((a) => decodeEpoch(a.pubkey, a.account.data[0])).sort((a, b) => b.index - a.index);
    const amt = (t: TokenInfo) => t?.data.parsed.info.tokenAmount.uiAmount ?? 0;
    return {
      genesisTs: Number(dv.getBigInt64(408, true)),
      epochSecs: dv.getUint32(416, true),
      maxMoveBps: dv.getUint16(440, true),
      maxSlippageBps: dv.getUint16(442, true),
      epochOpen: dv.getUint8(506) === 1,
      nextEpoch: Number(dv.getBigUint64(515, true)),
      lastPriceCents: Number(dv.getBigUint64(523, true)),
      usdc: amt(tokens.value[0]),
      sol: amt(tokens.value[1]),
      epochs,
      fetchedAt: Date.now(),
    };
  } catch (e) {
    console.error("getVault", e);
    return null;
  }
}

export const usd = (n: number, dp = 2) =>
  n.toLocaleString("en-US", { style: "currency", currency: "USD", minimumFractionDigits: dp, maximumFractionDigits: dp });

export function decisionLabel(d: Decision): string {
  switch (d.kind) {
    case "hold":
      return "Hold";
    case "buy":
      return `Buy SOL → ${d.target}%`;
    case "sell":
      return `Sell SOL → ${d.target}%`;
    case "stay":
      return `Stay at ${d.target}%`;
  }
}

export function tradeLabel(e: Epoch): string | null {
  if (e.state !== "executed" || e.spent === 0) return null;
  const sol = (l: number) => (l / 1e9).toFixed(4);
  const usdc = (m: number) => (m / 1e6).toFixed(2);
  return e.decision.kind === "buy"
    ? `${usdc(e.spent)} USDC → ${sol(e.received)} SOL`
    : `${sol(e.spent)} SOL → ${usdc(e.received)} USDC`;
}

