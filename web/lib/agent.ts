// Agent vaults (programs/agent-vault): decoding, PDAs, prompt recovery from the log, transactions.
// Used by the site (server + client) and by scripts/agent-bot.ts.
import { AnchorProvider, BN, BorshAccountsCoder, BorshEventCoder, Program, type Idl, type Wallet } from "@coral-xyz/anchor";
import { ComputeBudgetProgram, Connection, Keypair, PublicKey, SystemProgram, SYSVAR_RENT_PUBKEY, Transaction } from "@solana/web3.js";
import { TOKEN_PROGRAM_ID, createAssociatedTokenAccountIdempotentInstruction, getAssociatedTokenAddressSync } from "@solana/spl-token";
import { sha256 } from "@noble/hashes/sha256";
import agentIdlJson from "./idl/agent_vault.json";
import devnet from "./devnet.json";
import { REGISTRY_PROGRAM, USDC_MINT, tokenByMint, pythFeedAccount, type Token } from "./program";

export const agentIdl = agentIdlJson as Idl;
export const AGENT_PROGRAM = new PublicKey(agentIdlJson.address);
export const DEVNET_SWAP = new PublicKey(devnet.devnet_swap);
const coder = new BorshAccountsCoder(agentIdl);
const events = new BorshEventCoder(agentIdl);

export const KIND = { HOLD: 0, BUY: 1, SELL: 2 } as const;
export const DECISION_STATE = ["requested", "executed", "held", "voided", "skipped"] as const;
export type DecisionState = (typeof DECISION_STATE)[number];
export const NO_ANSWER = 255;
export const MAX_MINTS = 8;

const u64 = (n: bigint | number) => {
  const b = Buffer.alloc(8);
  b.writeBigUInt64LE(BigInt(n));
  return b;
};
const pda = (seeds: (Buffer | Uint8Array)[], program = AGENT_PROGRAM) => PublicKey.findProgramAddressSync(seeds, program)[0];

export const agentPdas = {
  config: () => pda([Buffer.from("agent_config")]),
  agent: (operator: PublicKey, id: bigint) => pda([Buffer.from("agent"), operator.toBuffer(), u64(id)]),
  hold: (agent: PublicKey, mint: PublicKey) => pda([Buffer.from("hold"), agent.toBuffer(), mint.toBuffer()]),
  prompt: (agent: PublicKey) => pda([Buffer.from("prompt"), agent.toBuffer()]),
  decision: (agent: PublicKey, index: bigint | number) => pda([Buffer.from("decision"), agent.toBuffer(), u64(index)]),
  job: (agent: PublicKey, index: bigint | number) => pda([Buffer.from("job"), agent.toBuffer(), u64(index)], REGISTRY_PROGRAM),
};

type BNish = { toString(): string };
const big = (x: BNish) => BigInt(x.toString());

export type AgentAnswer = { tokens: number[]; kind: number; slot: number; pct: number };
export type AgentAccount = {
  address: string;
  /** proof-registry Model the agent decides with. */
  model: string;
  operator: string;
  id: bigint;
  name: string;
  usdcHold: string;
  mints: string[];
  holds: string[];
  answers: AgentAnswer[];
  maxReply: number;
  nextDecision: number;
  open: boolean;
  openIndex: number;
  executed: number;
  createdTs: number;
};

export function decodeAgent(address: string, data: Uint8Array): AgentAccount {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const a: any = coder.decode("Agent", Buffer.from(data));
  const n = a.n_mints as number;
  return {
    address,
    model: a.model ? a.model.toBase58() : "",
    operator: a.operator.toBase58(),
    id: big(a.id),
    name: Buffer.from(a.name).toString("utf8").replace(/\0+$/, ""),
    usdcHold: a.usdc_hold.toBase58(),
    mints: (a.mints as PublicKey[]).slice(0, n).map((k) => k.toBase58()),
    holds: (a.holds as PublicKey[]).slice(0, n).map((k) => k.toBase58()),
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    answers: (a.answers as any[]).slice(0, a.answers_len).map((x) => ({ tokens: (x.tokens as number[]).slice(0, x.len), kind: x.kind, slot: x.slot, pct: x.pct })),
    maxReply: a.max_reply,
    nextDecision: Number(big(a.next_decision)),
    open: a.open,
    openIndex: Number(big(a.open_index)),
    executed: Number(big(a.executed)),
    createdTs: Number(big(a.created_ts)),
  };
}

export type DecisionAccount = {
  address: string;
  index: number;
  state: DecisionState;
  requestedTs: number;
  executedTs: number;
  promptLen: number;
  promptHash: string;
  answer: number;
  kind: number;
  slot: number;
  pct: number;
  spent: bigint;
  received: bigint;
  proofSha: string;
  proofUri: string;
  proofKind: "real" | "mock" | "none";
};

export function decodeDecision(address: string, data: Uint8Array): DecisionAccount {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const d: any = coder.decode("Decision", Buffer.from(data));
  const sha = Buffer.from(d.proof_sha256).toString("hex");
  const uri = Buffer.from(d.proof_uri).toString("utf8").replace(/\0+$/, "");
  return {
    address,
    index: Number(big(d.index)),
    state: DECISION_STATE[d.state] ?? "voided",
    requestedTs: Number(big(d.requested_ts)),
    executedTs: Number(big(d.executed_ts)),
    promptLen: d.prompt_len,
    promptHash: Buffer.from(d.prompt_hash).toString("hex"),
    answer: d.answer,
    kind: d.kind,
    slot: d.slot,
    pct: d.pct,
    spent: big(d.spent),
    received: big(d.received),
    proofSha: /^0*$/.test(sha) ? "" : sha,
    proofUri: uri,
    proofKind: uri.startsWith("sworn:") ? "real" : uri ? "mock" : "none",
  };
}

export const agentDiscriminator = (name: string) => Buffer.from(coder.accountDiscriminator(name));

/** "BUY 25% of USDC into tBONK" style label for an action. */
export function actionLabel(a: { kind: number; slot: number; pct: number }, mints: string[]): string {
  const sym = tokenByMint(mints[a.slot] ?? "")?.symbol ?? `token ${a.slot + 1}`;
  if (a.kind === KIND.BUY) return `Buy ${sym} with ${a.pct}% of the USDC`;
  if (a.kind === KIND.SELL) return `Sell ${a.pct}% of the ${sym}`;
  return "Hold";
}

/**
 * The prompt of a decision, from the DecisionRequested event in the request transaction's log,
 * checked against the sha256 stored on the Decision account. Null if it can't be found or doesn't match.
 */
export async function fetchDecisionPrompt(conn: Connection, d: DecisionAccount): Promise<number[] | null> {
  const sigs = await conn.getSignaturesForAddress(new PublicKey(d.address), { limit: 20 });
  const first = sigs[sigs.length - 1];
  if (!first) return null;
  const tx = await conn.getTransaction(first.signature, { maxSupportedTransactionVersion: 0, commitment: "confirmed" });
  for (const line of tx?.meta?.logMessages ?? []) {
    if (!line.startsWith("Program data: ")) continue;
    const ev = events.decode(line.slice("Program data: ".length));
    if (ev?.name !== "DecisionRequested") continue;
    const prompt = (ev.data.prompt as number[]).map((x) => x >>> 0);
    const bytes = Buffer.alloc(prompt.length * 4);
    prompt.forEach((t, i) => bytes.writeUInt32LE(t, i * 4));
    if (Buffer.from(sha256(bytes)).toString("hex") !== d.promptHash) return null;
    return prompt;
  }
  return null;
}

// ---------------- transactions ----------------

function program(conn: Connection) {
  const wallet = { publicKey: Keypair.generate().publicKey } as unknown as Wallet;
  return new Program(agentIdl, new AnchorProvider(conn, wallet, {}));
}

function name32(s: string): number[] {
  const b = Buffer.alloc(32);
  Buffer.from(s, "utf8").copy(b, 0, 0, 32);
  return [...b];
}

/** Create an agent with its allowed replies, then add its tokens (slots in this order). */
export async function buildCreateAgent(
  conn: Connection,
  operator: PublicKey,
  p: { name: string; mints: string[]; maxReply: number; answers: { tokens: number[]; kind: number; slot: number; pct: number }[]; model?: string },
) {
  const prog = program(conn);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const model: PublicKey = p.model ? new PublicKey(p.model) : ((await (prog.account as any).agentConfig.fetch(agentPdas.config())).model as PublicKey);
  const id = BigInt(Date.now());
  const agent = agentPdas.agent(operator, id);
  const create = await prog.methods
    .createAgent(new BN(id.toString()), name32(p.name), p.maxReply, p.answers)
    .accountsStrict({
      operator,
      config: agentPdas.config(),
      agent,
      usdcMint: USDC_MINT,
      usdcHold: agentPdas.hold(agent, USDC_MINT),
      prompt: agentPdas.prompt(agent),
      model,
      tokenProgram: TOKEN_PROGRAM_ID,
      systemProgram: SystemProgram.programId,
      rent: SYSVAR_RENT_PUBKEY,
    })
    .instruction();
  const adds = await Promise.all(
    p.mints.map((m) =>
      prog.methods
        .addMint()
        .accountsStrict({
          operator,
          agent,
          mint: new PublicKey(m),
          hold: agentPdas.hold(agent, new PublicKey(m)),
          tokenProgram: TOKEN_PROGRAM_ID,
          systemProgram: SystemProgram.programId,
          rent: SYSVAR_RENT_PUBKEY,
        })
        .instruction(),
    ),
  );
  const txs = [new Transaction().add(ComputeBudgetProgram.setComputeUnitLimit({ units: 300_000 }), create)];
  for (let i = 0; i < adds.length; i += 3) txs.push(new Transaction().add(...adds.slice(i, i + 3)));
  return { agent, id, txs };
}

/** Stage a prompt (chunks of 200 tokens) and request a decision on it. */
export async function buildRequestDecision(conn: Connection, operator: PublicKey, agent: AgentAccount, prompt: number[]) {
  const prog = program(conn);
  const a = new PublicKey(agent.address);
  const cfgKey = agentPdas.config();
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const cfg: any = await (prog.account as any).agentConfig.fetch(cfgKey);
  const txs: Transaction[] = [];
  for (let i = 0; i < prompt.length; i += 200) {
    const ix = await prog.methods
      .writePrompt(i, prompt.slice(i, i + 200), prompt.length)
      .accountsStrict({ operator, agent: a, prompt: agentPdas.prompt(a) })
      .instruction();
    txs.push(new Transaction().add(ix));
  }
  const idx = agent.nextDecision;
  const req = await prog.methods
    .requestDecision()
    .accountsStrict({
      operator,
      config: cfgKey,
      agent: a,
      prompt: agentPdas.prompt(a),
      decision: agentPdas.decision(a, idx),
      model: new PublicKey(agent.model),
      job: agentPdas.job(a, idx),
      treasury: cfg.treasury,
      registryProgram: REGISTRY_PROGRAM,
      systemProgram: SystemProgram.programId,
    })
    .instruction();
  txs.push(new Transaction().add(ComputeBudgetProgram.setComputeUnitLimit({ units: 400_000 }), req));
  return { index: idx, txs };
}

/**
 * Execute a decision whose job is final, through the devnet-swap pool for its token. `amountIn`
 * must be what the program computes (pct of the source balance); `minOut` is the operator's limit.
 */
export async function buildExecuteDecision(
  conn: Connection,
  operator: PublicKey,
  agent: AgentAccount,
  index: number,
  action: { kind: number; slot: number },
  amountIn: bigint,
  minOut: bigint,
  token: Token | undefined,
) {
  const prog = program(conn);
  const a = new PublicKey(agent.address);
  const slotHold = new PublicKey(agent.holds[action.slot] ?? agent.usdcHold);
  const buy = action.kind === KIND.BUY;
  const source = buy ? new PublicKey(agent.usdcHold) : slotHold;
  const dest = buy ? slotHold : new PublicKey(agent.usdcHold);
  const remaining: { pubkey: PublicKey; isSigner: boolean; isWritable: boolean }[] = [];
  let data = Buffer.alloc(0);
  if (token && action.kind !== KIND.HOLD) {
    const pool = new PublicKey(token.pool);
    const poolUsdc = PublicKey.findProgramAddressSync([Buffer.from("usdc"), pool.toBuffer()], DEVNET_SWAP)[0];
    const poolBase = PublicKey.findProgramAddressSync([Buffer.from("wsol"), pool.toBuffer()], DEVNET_SWAP)[0];
    remaining.push(
      { pubkey: a, isSigner: false, isWritable: false },
      { pubkey: source, isSigner: false, isWritable: true },
      { pubkey: dest, isSigner: false, isWritable: true },
      { pubkey: pool, isSigner: false, isWritable: false },
      { pubkey: buy ? poolUsdc : poolBase, isSigner: false, isWritable: true },
      { pubkey: buy ? poolBase : poolUsdc, isSigner: false, isWritable: true },
      { pubkey: pythFeedAccount(token.feed_id), isSigner: false, isWritable: false },
      { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
    );
    const disc = Buffer.from(sha256(Buffer.from("global:swap"))).subarray(0, 8);
    data = Buffer.concat([disc, Buffer.from(new BN(amountIn.toString()).toArray("le", 8)), Buffer.from(new BN(minOut.toString()).toArray("le", 8))]);
  }
  const ix = await prog.methods
    .executeDecision(new BN(minOut.toString()), data)
    .accountsStrict({
      operator,
      config: agentPdas.config(),
      agent: a,
      decision: agentPdas.decision(a, index),
      job: agentPdas.job(a, index),
      model: new PublicKey(agent.model),
      source,
      dest,
      swapProgram: DEVNET_SWAP,
      tokenProgram: TOKEN_PROGRAM_ID,
    })
    .remainingAccounts(remaining)
    .instruction();
  return new Transaction().add(ComputeBudgetProgram.setComputeUnitLimit({ units: 400_000 }), ix);
}

/** Withdraw from one of the agent's holds to the operator's own token account. */
export async function buildWithdraw(conn: Connection, operator: PublicKey, agent: AgentAccount, mint: PublicKey, amount: bigint) {
  const prog = program(conn);
  const a = new PublicKey(agent.address);
  const to = getAssociatedTokenAddressSync(mint, operator);
  const ix = await prog.methods
    .withdraw(new BN(amount.toString()))
    .accountsStrict({ operator, agent: a, hold: agentPdas.hold(a, mint), to, tokenProgram: TOKEN_PROGRAM_ID })
    .instruction();
  return new Transaction().add(createAssociatedTokenAccountIdempotentInstruction(operator, to, operator, mint), ix);
}
