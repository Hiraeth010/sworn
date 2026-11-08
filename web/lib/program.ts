// Devnet addresses, test tokens, Pyth helpers and formatting. Used by server and client code.
import { PublicKey } from "@solana/web3.js";
import devnet from "./devnet.json";

export const CLUSTER = "devnet";
export const RPC_URL = process.env.NEXT_PUBLIC_SOLANA_RPC ?? "https://api.devnet.solana.com";
export const REGISTRY_PROGRAM = new PublicKey(devnet.proof_registry);
export const PYTH_PUSH_ORACLE = new PublicKey("pythWSnswVUd12oZpeFP8e9CVaEqJg25g1Vtc2biRsT");
export const USDC_MINT = new PublicKey(devnet.usdc_mint);
/** The demo agent featured on the homepage (BONK Bot). */
export const DEMO_AGENT = "CAo7gJUkm9eSCF8vm4oyF2reTV7nzoDVM3GTsacvK9j8";
export const MODEL_COMMITMENT = "c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46";

/** Names for registered models, by commitment ID. Unknown ones show their commitment. */
export const MODEL_NAMES: Record<string, string> = {
  [MODEL_COMMITMENT]: "Llama 4 Maverick",
};
export const modelName = (commitmentId: string) => MODEL_NAMES[commitmentId] ?? `Model ${commitmentId.slice(0, 8)}`;

export type Token = {
  symbol: string;
  mint: string;
  decimals: number;
  feed_id: string;
  price: string;
  pool: string;
  price_decimals: number;
  price_step: number;
};
export const TOKENS: Token[] = devnet.tokens;
export const tokenByMint = (mint: string) => TOKENS.find((t) => t.mint === mint);

export const explorer = (addr: string) => `https://explorer.solana.com/address/${addr}?cluster=${CLUSTER}`;
export const explorerTx = (sig: string) => `https://explorer.solana.com/tx/${sig}?cluster=${CLUSTER}`;

export function pythFeedAccount(feedHex: string): PublicKey {
  return PublicKey.findProgramAddressSync([Buffer.from([0, 0]), Buffer.from(feedHex, "hex")], PYTH_PUSH_ORACLE)[0];
}

/** Pyth PriceUpdateV2 → pico-USD per whole token, and publish time. */
export function readPythPrice(data: Uint8Array): { pico: bigint; publishTime: number } | null {
  const b = Buffer.from(data);
  if (b.length < 101) return null;
  const m = 41;
  const price = b.readBigInt64LE(m + 32);
  const expo = b.readInt32LE(m + 48);
  const publishTime = Number(b.readBigInt64LE(m + 52));
  if (price <= 0n) return null;
  const shift = expo + 12;
  const pico = shift >= 0 ? price * 10n ** BigInt(shift) : price / 10n ** BigInt(-shift);
  return { pico, publishTime };
}

// ---------- formatting ----------

export const usd = (n: number, dp = 2) =>
  n.toLocaleString("en-US", { style: "currency", currency: "USD", minimumFractionDigits: dp, maximumFractionDigits: dp });

/** Pico-USD price → number of dollars. */
export const picoToUsd = (p: bigint) => Number(p) / 1e12;
/** Base units → whole tokens. */
export const units = (n: bigint, decimals: number) => Number(n) / 10 ** decimals;

export function fmtPrice(usdValue: number): string {
  if (usdValue >= 1) return usd(usdValue);
  return `$${usdValue.toPrecision(4)}`;
}

export const short = (s: string) => `${s.slice(0, 4)}…${s.slice(-4)}`;

export const pct = (bps: number) => `${(bps / 100).toLocaleString("en-US", { maximumFractionDigits: 2 })}%`;
