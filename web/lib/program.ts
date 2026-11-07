// Program ids, PDAs and account decoding for proven-vault v2. Used by server and client code.
import { BorshAccountsCoder, type Idl } from "@coral-xyz/anchor";
import { PublicKey } from "@solana/web3.js";
import idlJson from "./idl/proven_vault.json";
import devnet from "./devnet.json";

export const idl = idlJson as Idl;
export const coder = new BorshAccountsCoder(idl);

export const CLUSTER = "devnet";
export const RPC_URL = process.env.NEXT_PUBLIC_SOLANA_RPC ?? "https://api.devnet.solana.com";
export const VAULT_PROGRAM = new PublicKey(devnet.proven_vault);
export const REGISTRY_PROGRAM = new PublicKey(devnet.proof_registry);
export const PYTH_PUSH_ORACLE = new PublicKey("pythWSnswVUd12oZpeFP8e9CVaEqJg25g1Vtc2biRsT");
export const USDC_MINT = new PublicKey(devnet.usdc_mint);
export const FLAGSHIP = devnet.vault;
/** The demo agent featured on the homepage (BONK Bot). */
export const DEMO_AGENT = "CAo7gJUkm9eSCF8vm4oyF2reTV7nzoDVM3GTsacvK9j8";
export const MODEL_COMMITMENT = "c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46";
export const HOLD = 255;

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

const pda = (seeds: (Buffer | Uint8Array)[], program = VAULT_PROGRAM) => PublicKey.findProgramAddressSync(seeds, program)[0];
const u64 = (n: bigint | number) => {
  const b = Buffer.alloc(8);
  b.writeBigUInt64LE(BigInt(n));
  return b;
};
const u16 = (n: number) => {
  const b = Buffer.alloc(2);
  b.writeUInt16LE(n);
  return b;
};

export const pdas = {
  protocol: () => pda([Buffer.from("protocol")]),
  vault: (creator: PublicKey, id: bigint) => pda([Buffer.from("vault"), creator.toBuffer(), u64(id)]),
  shares: (v: PublicKey) => pda([Buffer.from("shares"), v.toBuffer()]),
  mintAuth: (v: PublicKey) => pda([Buffer.from("mint_auth"), v.toBuffer()]),
  deadAuth: (v: PublicKey) => pda([Buffer.from("dead_auth"), v.toBuffer()]),
  dead: (v: PublicKey) => pda([Buffer.from("dead"), v.toBuffer()]),
  usdc: (v: PublicKey) => pda([Buffer.from("usdc"), v.toBuffer()]),
  base: (v: PublicKey) => pda([Buffer.from("base"), v.toBuffer()]),
  creatorFees: (v: PublicKey) => pda([Buffer.from("creator_fees"), v.toBuffer()]),
  protocolFees: (v: PublicKey) => pda([Buffer.from("protocol_fees"), v.toBuffer()]),
  template: (v: PublicKey, version: number) => pda([Buffer.from("template"), v.toBuffer(), u16(version)]),
  /** A model's digit table (token ids for numbers), needed before vaults can use that model. */
  digits: (model: PublicKey) => pda([Buffer.from("digits"), model.toBuffer()]),
  epoch: (v: PublicKey, index: bigint | number) => pda([Buffer.from("epoch"), v.toBuffer(), u64(index)]),
  job: (v: PublicKey, index: bigint | number) => pda([Buffer.from("job"), v.toBuffer(), u64(index)], REGISTRY_PROGRAM),
};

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

// ---------- decoded shapes (snake_case, as the IDL names them) ----------

type BNish = { toString(): string };
const big = (x: BNish) => BigInt(x.toString());

export type VaultAccount = {
  address: string;
  /** proof-registry Model the vault decides with. */
  model: string;
  creator: string;
  vaultId: bigint;
  name: string;
  template: string;
  pendingTemplate: string;
  shareMint: string;
  usdcMint: string;
  baseMint: string;
  baseDecimals: number;
  usdcVault: string;
  baseVault: string;
  feedId: string;
  genesisTs: number;
  epochSecs: number;
  snapshotWindowSecs: number;
  maxMoveBps: number;
  maxSlippageBps: number;
  priceDecimals: number;
  priceStep: bigint;
  minFirstDeposit: bigint;
  maxNavMicro: bigint;
  deadShares: string;
  creatorFees: string;
  protocolFees: string;
  creatorMgmtBps: number;
  creatorPerfBps: number;
  protocolMgmtBps: number;
  protocolPerfCutBps: number;
  epochOpen: boolean;
  openEpoch: bigint;
  nextEpoch: bigint;
  lastPrice: bigint;
  lastTarget: number;
  timelockSecs: number;
};

export function decodeVault(address: string, data: Uint8Array): VaultAccount {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const v: any = coder.decode("Vault", Buffer.from(data));
  return {
    address,
    model: v.model.toBase58(),
    creator: v.creator.toBase58(),
    vaultId: big(v.vault_id),
    name: Buffer.from(v.name).toString("utf8").replace(/\0+$/, ""),
    template: v.template.toBase58(),
    pendingTemplate: v.pending_template.toBase58(),
    shareMint: v.share_mint.toBase58(),
    usdcMint: v.usdc_mint.toBase58(),
    baseMint: v.base_mint.toBase58(),
    baseDecimals: v.base_decimals,
    usdcVault: v.usdc_vault.toBase58(),
    baseVault: v.base_vault.toBase58(),
    feedId: Buffer.from(v.pyth_feed_id).toString("hex"),
    genesisTs: Number(big(v.genesis_ts)),
    epochSecs: v.epoch_secs,
    snapshotWindowSecs: v.snapshot_window_secs,
    maxMoveBps: v.max_move_bps,
    maxSlippageBps: v.max_slippage_bps,
    priceDecimals: v.price_decimals,
    priceStep: big(v.price_step),
    minFirstDeposit: big(v.min_first_deposit),
    maxNavMicro: big(v.max_nav_micro),
    deadShares: v.dead_shares.toBase58(),
    creatorFees: v.creator_fees.toBase58(),
    protocolFees: v.protocol_fees.toBase58(),
    creatorMgmtBps: v.creator_mgmt_bps,
    creatorPerfBps: v.creator_perf_bps,
    protocolMgmtBps: v.protocol_mgmt_bps,
    protocolPerfCutBps: v.protocol_perf_cut_bps,
    epochOpen: v.epoch_open,
    openEpoch: big(v.open_epoch),
    nextEpoch: big(v.next_epoch),
    lastPrice: big(v.last_price),
    lastTarget: v.last_target,
    timelockSecs: v.timelock_secs,
  };
}

export type EpochState = "proving" | "settled" | "executed" | "voided";
export type EpochAccount = {
  address: string;
  index: number;
  template: string;
  state: EpochState;
  publishTime: number;
  price: bigint;
  prevPrice: bigint;
  usdc: bigint;
  base: bigint;
  navUsd: bigint;
  basePct: number;
  targetPct: number;
  spent: bigint;
  received: bigint;
  feeShares: bigint;
  /** sha256 of the proof the epoch settled on (hex), "" if none recorded. */
  proofSha: string;
  /** e.g. "sworn:<sha>" (real FlashProve proof) or "local:<sha>" (devnet mock). */
  proofUri: string;
  proofKind: "real" | "mock" | "none";
};

/** Epochs made before the proof fields existed are 96 bytes shorter: pad them with zeros. */
const EPOCH_SIZE = 8 + 32 + 8 + 32 + 32 + 1 + 8 * 7 + 2 + 1 + 8 * 5 + 1 + 32 + 64;

export function decodeEpoch(address: string, data: Uint8Array): EpochAccount {
  const buf = Buffer.alloc(Math.max(EPOCH_SIZE, data.length));
  Buffer.from(data).copy(buf);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const e: any = coder.decode("Epoch", buf);
  const sha = Buffer.from(e.proof_sha256 ?? []).toString("hex");
  const uri = Buffer.from(e.proof_uri ?? []).toString("utf8").replace(/ +$/, "");
  return {
    address,
    index: Number(big(e.index)),
    template: e.template.toBase58(),
    state: (["proving", "settled", "executed", "voided"] as const)[e.state] ?? "voided",
    publishTime: Number(big(e.publish_time)),
    price: big(e.price),
    prevPrice: big(e.prev_price),
    usdc: big(e.usdc),
    base: big(e.base),
    navUsd: big(e.nav_usd),
    basePct: Number(big(e.base_pct)),
    targetPct: e.target_pct,
    spent: big(e.spent),
    received: big(e.received),
    feeShares: big(e.fee_shares),
    proofSha: /^0*$/.test(sha) ? "" : sha,
    proofUri: uri,
    proofKind: uri.startsWith("sworn:") ? "real" : uri ? "mock" : "none",
  };
}

export type TemplateAccount = { tokens: number[]; answers: { tokens: number[]; targetPct: number }[]; frozen: boolean };

export function decodeTemplate(data: Uint8Array): TemplateAccount {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const t: any = coder.decode("Template", Buffer.from(data));
  return {
    tokens: (t.tokens as number[]).slice(0, t.len).map((x) => x >>> 0),
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    answers: (t.answers as any[]).slice(0, t.answers_len).map((a) => ({ tokens: (a.tokens as number[]).slice(0, a.len), targetPct: a.target_pct })),
    frozen: t.frozen === 1,
  };
}

export const discriminator = (name: string) => Buffer.from(coder.accountDiscriminator(name));

// ---------- formatting ----------

export const usd = (n: number, dp = 2) =>
  n.toLocaleString("en-US", { style: "currency", currency: "USD", minimumFractionDigits: dp, maximumFractionDigits: dp });

/** Pico-USD price → number of dollars. */
export const picoToUsd = (p: bigint) => Number(p) / 1e12;
/** Base units → whole tokens. */
export const units = (n: bigint, decimals: number) => Number(n) / 10 ** decimals;

/** Price in the vault's prompt units → dollars. */
export const promptPriceUsd = (p: bigint, decimals: number) => Number(p) / 10 ** decimals;

export function fmtPrice(usdValue: number): string {
  if (usdValue >= 1) return usd(usdValue);
  return `$${usdValue.toPrecision(4)}`;
}

export const short = (s: string) => `${s.slice(0, 4)}…${s.slice(-4)}`;

export const pct = (bps: number) => `${(bps / 100).toLocaleString("en-US", { maximumFractionDigits: 2 })}%`;

export function epochLabel(secs: number): string {
  if (secs % 86_400 === 0) return secs === 86_400 ? "daily" : `every ${secs / 86_400} days`;
  if (secs % 3_600 === 0) return secs === 3_600 ? "hourly" : `every ${secs / 3_600} hours`;
  return `every ${secs / 60} minutes`;
}
