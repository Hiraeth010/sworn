// Addresses and account decoding for agent vaults and their proof-registry jobs.
import anchor, { type Idl } from "@coral-xyz/anchor";
const { BorshAccountsCoder, BorshEventCoder } = anchor;
import { PublicKey } from "@solana/web3.js";
import { sha256 } from "@noble/hashes/sha256";
import agentIdlJson from "./idl/agent_vault.js";
import registryIdlJson from "./idl/proof_registry.js";
import type { Network } from "./networks.js";

export const agentIdl = agentIdlJson as unknown as Idl;
export const registryIdl = registryIdlJson as unknown as Idl;
const coder = new BorshAccountsCoder(agentIdl);
export const agentEvents = new BorshEventCoder(agentIdl);

/** What a proven reply makes the agent do. `token` is the slot (0-based, in createAgent's order). */
export type Action = { kind: "buy" | "sell" | "hold"; token: number; pct: number };
export const buy = (token: number, pct: number): Action => ({ kind: "buy", token, pct });
export const sell = (token: number, pct: number): Action => ({ kind: "sell", token, pct });
export const hold = (): Action => ({ kind: "hold", token: 0, pct: 0 });

export const KIND = { hold: 0, buy: 1, sell: 2 } as const;
const KIND_NAME = ["hold", "buy", "sell"] as const;
export const toAction = (a: { kind: number; slot: number; pct: number }): Action => ({ kind: KIND_NAME[a.kind] ?? "hold", token: a.slot, pct: a.pct });

export const JOB_STATUS = ["posted", "attested", "challenged", "final", "rejected", "expired", "voided"] as const;
export type JobStatus = (typeof JOB_STATUS)[number];
export const DECISION_STATE = ["requested", "executed", "held", "voided", "skipped"] as const;
export type DecisionState = (typeof DECISION_STATE)[number];
export const NO_ANSWER = 255;

const u64 = (n: bigint | number) => {
  const b = Buffer.alloc(8);
  b.writeBigUInt64LE(BigInt(n));
  return b;
};

export function pdas(net: Network) {
  const at = (seeds: (Buffer | Uint8Array)[], program = net.agentProgram) => PublicKey.findProgramAddressSync(seeds, program)[0];
  return {
    config: () => at([Buffer.from("agent_config")]),
    agent: (operator: PublicKey, id: bigint) => at([Buffer.from("agent"), operator.toBuffer(), u64(id)]),
    hold: (agent: PublicKey, mint: PublicKey) => at([Buffer.from("hold"), agent.toBuffer(), mint.toBuffer()]),
    prompt: (agent: PublicKey) => at([Buffer.from("prompt"), agent.toBuffer()]),
    decision: (agent: PublicKey, index: number | bigint) => at([Buffer.from("decision"), agent.toBuffer(), u64(index)]),
    job: (agent: PublicKey, index: number | bigint) => at([Buffer.from("job"), agent.toBuffer(), u64(index)], net.registryProgram),
    pythFeed: (feedId: string) => at([Buffer.from([0, 0]), Buffer.from(feedId, "hex")], net.pythPushOracle),
  };
}

type BNish = { toString(): string };
const big = (x: BNish) => BigInt(x.toString());

export type Reply = { tokens: number[]; action: Action };

export type AgentInfo = {
  address: PublicKey;
  /** The committed model (proof-registry Model account) every decision is proven against. */
  model: PublicKey;
  operator: PublicKey;
  id: bigint;
  name: string;
  /** The agent's USDC account, and one account per token slot (same order as `mints`). */
  usdcHold: PublicKey;
  mints: PublicKey[];
  holds: PublicKey[];
  /** The fixed allowed replies, as token ids, and what each one does. */
  replies: Reply[];
  maxReply: number;
  /** Index the next requested decision will get. */
  nextDecision: number;
  /** A decision is waiting for its proof or its execution. */
  open: boolean;
  openIndex: number;
  executed: number;
  createdTs: number;
};

export function decodeAgent(address: PublicKey, data: Uint8Array): AgentInfo {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const a: any = coder.decode("Agent", Buffer.from(data));
  const n = a.n_mints as number;
  return {
    address,
    model: a.model,
    operator: a.operator,
    id: big(a.id),
    name: Buffer.from(a.name).toString("utf8").replace(/\0+$/, ""),
    usdcHold: a.usdc_hold,
    mints: (a.mints as PublicKey[]).slice(0, n),
    holds: (a.holds as PublicKey[]).slice(0, n),
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    replies: (a.answers as any[]).slice(0, a.answers_len).map((x) => ({ tokens: (x.tokens as number[]).slice(0, x.len), action: toAction(x) })),
    maxReply: a.max_reply,
    nextDecision: Number(big(a.next_decision)),
    open: a.open,
    openIndex: Number(big(a.open_index)),
    executed: Number(big(a.executed)),
    createdTs: Number(big(a.created_ts)),
  };
}

export type DecisionInfo = {
  address: PublicKey;
  index: number;
  state: DecisionState;
  requestedTs: number;
  executedTs: number;
  promptLen: number;
  /** sha256 of the prompt's token ids (u32 little-endian), as stored on-chain. */
  promptHash: string;
  /** Which allowed reply the model gave (index into `replies`), or null. */
  answer: number | null;
  action: Action;
  spent: bigint;
  received: bigint;
  proofSha256: string;
  proofUri: string;
};

export function decodeDecision(address: PublicKey, data: Uint8Array): DecisionInfo {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const d: any = coder.decode("Decision", Buffer.from(data));
  const sha = Buffer.from(d.proof_sha256).toString("hex");
  return {
    address,
    index: Number(big(d.index)),
    state: DECISION_STATE[d.state] ?? "voided",
    requestedTs: Number(big(d.requested_ts)),
    executedTs: Number(big(d.executed_ts)),
    promptLen: d.prompt_len,
    promptHash: Buffer.from(d.prompt_hash).toString("hex"),
    answer: d.answer === NO_ANSWER ? null : d.answer,
    action: toAction(d),
    spent: big(d.spent),
    received: big(d.received),
    proofSha256: /^0*$/.test(sha) ? "" : sha,
    proofUri: Buffer.from(d.proof_uri).toString("utf8").replace(/\0+$/, ""),
  };
}

export type JobInfo = {
  address: PublicKey;
  requester: PublicKey;
  prover: PublicKey;
  status: JobStatus;
  /** Reply token ids, ending with the end token. Empty until attested. */
  reply: number[];
  proofSha256: string;
  proofUri: string;
  attestDeadline: number;
  challengeEnd: number;
};

/** Registry Job (zero-copy): fixed offsets after the 8-byte discriminator. */
export function decodeJob(address: PublicKey, data: Uint8Array): JobInfo {
  const d = Buffer.from(data).subarray(8);
  const key = (o: number) => new PublicKey(d.subarray(o, o + 32));
  const replyLen = d.readUInt16LE(340);
  const sha = d.subarray(192, 224).toString("hex");
  return {
    address,
    requester: key(0),
    prover: key(64),
    status: JOB_STATUS[d[342]] ?? "voided",
    reply: Array.from({ length: replyLen }, (_, i) => d.readUInt32LE(344 + i * 4)),
    proofSha256: /^0*$/.test(sha) ? "" : sha,
    proofUri: d.subarray(224, 288).toString("utf8").replace(/\0+$/, ""),
    attestDeadline: Number(d.readBigInt64LE(312)),
    challengeEnd: Number(d.readBigInt64LE(328)),
  };
}

/** Which allowed reply a proven reply is (its tokens without the end token), or -1. */
export function matchReply(replies: Reply[], reply: number[]): number {
  const body = reply.slice(0, -1);
  return replies.findIndex((r) => r.tokens.length === body.length && r.tokens.every((t, k) => t === body[k]));
}

/** sha256 of token ids as the program hashes them (u32 little-endian). */
export function promptHash(ids: number[]): string {
  const b = Buffer.alloc(ids.length * 4);
  ids.forEach((t, i) => b.writeUInt32LE(t >>> 0, i * 4));
  return Buffer.from(sha256(b)).toString("hex");
}

/** Pyth PriceUpdateV2 → pico-USD (1e-12 USD) per whole token, and publish time. */
export function readPythPrice(data: Uint8Array): { pico: bigint; publishTime: number } | null {
  const b = Buffer.from(data);
  if (b.length < 101) return null;
  const m = 41;
  const price = b.readBigInt64LE(m + 32);
  const expo = b.readInt32LE(m + 48);
  const publishTime = Number(b.readBigInt64LE(m + 52));
  if (price <= 0n) return null;
  const shift = expo + 12;
  return { pico: shift >= 0 ? price * 10n ** BigInt(shift) : price / 10n ** BigInt(-shift), publishTime };
}

export type ModelInfo = {
  address: PublicKey;
  /** Hex commitment ID: identifies the exact weights and FlashProve settings. */
  commitmentId: string;
  /** A known name for the commitment, if any (e.g. "Llama 4 Maverick"). */
  name: string;
  flashproveVersion: string;
  active: boolean;
  endTokens: number[];
};

const registryCoder = new BorshAccountsCoder(registryIdl);
export const KNOWN_MODELS: Record<string, string> = {
  c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46: "Llama 4 Maverick",
};

export function decodeModel(address: PublicKey, data: Uint8Array): ModelInfo {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const m: any = registryCoder.decode("Model", Buffer.from(data));
  const commitmentId = Buffer.from(m.commitment_id).toString("hex");
  return {
    address,
    commitmentId,
    name: KNOWN_MODELS[commitmentId] ?? `Model ${commitmentId.slice(0, 8)}`,
    flashproveVersion: Buffer.from(m.flashprove_version).toString("utf8").replace(/\0+$/, ""),
    active: m.active,
    endTokens: (m.end_tokens as number[]).filter((t) => t !== 0),
  };
}

export const modelDiscriminator = () => Buffer.from(registryCoder.accountDiscriminator("Model"));
