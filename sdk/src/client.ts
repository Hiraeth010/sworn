// The Sworn client: create an agent, ask the committed model for a proven decision, and execute it.
import anchor, { type Program as ProgramT, type Wallet } from "@coral-xyz/anchor";
// Anchor ships CommonJS: take its classes from the default export so Node ESM can load it.
const { AnchorProvider, BN, Program } = anchor;
import {
  ComputeBudgetProgram,
  Connection,
  Keypair,
  PublicKey,
  SystemProgram,
  SYSVAR_RENT_PUBKEY,
  Transaction,
  type TransactionInstruction,
} from "@solana/web3.js";
import {
  TOKEN_PROGRAM_ID,
  createAssociatedTokenAccountIdempotentInstruction,
  createTransferInstruction,
  getAssociatedTokenAddressSync,
} from "@solana/spl-token";
import { sha256 } from "@noble/hashes/sha256";
import {
  KIND,
  agentIdl,
  decodeAgent,
  decodeDecision,
  decodeJob,
  decodeModel,
  modelDiscriminator,
  hold as holdAction,
  matchReply,
  pdas,
  readPythPrice,
  type Action,
  type AgentInfo,
  type DecisionInfo,
  type JobInfo,
  type JobStatus,
  type ModelInfo,
} from "./accounts.js";
import { DEVNET, type Network, type TokenInfo } from "./networks.js";

/** Anything that can sign: a Keypair, or a wallet adapter (publicKey + signTransaction). */
export type Signer = Keypair | { publicKey: PublicKey; signTransaction<T extends Transaction>(tx: T): Promise<T> };

/** A chat prompt (system + user text), or token ids you built yourself. */
export type PromptInput = { system: string; user: string } | { ids: number[] };

export type ReplySpec = { reply: string; action: Action };

export type ProofResult = {
  index: number;
  status: JobStatus;
  /** The proven reply's token ids (ending with the end token). */
  reply: number[];
  /** Which allowed reply it was (index into the agent's replies), or -1 if none (treated as HOLD). */
  replyIndex: number;
  /** The allowed reply's text, when this client created the agent or you passed `replyText`. */
  replyText?: string;
  action: Action;
  proofSha256: string;
  proofUri: string;
  /** Where anyone can check this decision. */
  verifyUrl: string;
};

export type SwornOptions = {
  network?: Network;
  /** A Connection, or an RPC URL. Defaults to the network's public RPC (rate-limited; bring your own). */
  connection?: Connection | string;
  /** Called with progress messages (requests, proof status, trades). */
  log?: (msg: string) => void;
};

/** Finished job states: the decision can now be executed (final) or closed (the rest). */
const DONE: JobStatus[] = ["final", "rejected", "expired", "voided"];

export class SwornError extends Error {}

export class Sworn {
  readonly network: Network;
  readonly connection: Connection;
  readonly pda: ReturnType<typeof pdas>;
  private program: ProgramT;
  private log: (msg: string) => void;
  private replyTexts = new Map<string, string[]>();

  constructor(o: SwornOptions = {}) {
    this.network = o.network ?? DEVNET;
    this.connection = o.connection instanceof Connection ? o.connection : new Connection(o.connection ?? this.network.rpc, "confirmed");
    this.pda = pdas(this.network);
    const wallet = { publicKey: Keypair.generate().publicKey } as unknown as Wallet;
    this.program = new Program({ ...agentIdl, address: this.network.agentProgram.toBase58() }, new AnchorProvider(this.connection, wallet, {}));
    this.log = o.log ?? (() => {});
  }

  // ---------------- prompts ----------------

  private async api<T>(path: string, body: unknown): Promise<T> {
    const r = await fetch(`${this.network.api}${path}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
    const j = await r.json().catch(() => ({ error: `HTTP ${r.status}` }));
    if (!r.ok || j.error) throw new SwornError(`${path}: ${j.error ?? r.status}`);
    return j as T;
  }

  /**
   * Token ids of a Llama 4 chat prompt (system + user, then the assistant header), exactly what the
   * model is proven on. Uses the Sworn tokenizer API. `fits` = at most 731 tokens, the longest prompt agent-vault can post.
   */
  tokenize(system: string, user: string): Promise<{ ids: number[]; count: number; fits: boolean }> {
    return this.api("/api/tokenize", { system, user });
  }

  /** Token ids of short reply strings ("BUY", "SELL 50", ...). */
  async tokenizeReplies(replies: string[]): Promise<number[][]> {
    return (await this.api<{ answers: number[][] }>("/api/tokenize", { answers: replies })).answers;
  }

  // ---------------- reading ----------------

  async getAgent(agent: PublicKey | string): Promise<AgentInfo> {
    const k = new PublicKey(agent);
    const acc = await this.connection.getAccountInfo(k);
    if (!acc) throw new SwornError(`agent ${k.toBase58()} not found`);
    return decodeAgent(k, acc.data);
  }

  async getDecision(agent: PublicKey | string, index: number): Promise<DecisionInfo | null> {
    const k = this.pda.decision(new PublicKey(agent), index);
    const acc = await this.connection.getAccountInfo(k);
    return acc ? decodeDecision(k, acc.data) : null;
  }

  /** The registry job behind a decision (closed and gone once the decision is done). */
  async getJob(agent: PublicKey | string, index: number): Promise<JobInfo | null> {
    const k = this.pda.job(new PublicKey(agent), index);
    const acc = await this.connection.getAccountInfo(k);
    return acc ? decodeJob(k, acc.data) : null;
  }

  /** Every model in the proof registry. An agent can pick any active one. */
  async listModels(): Promise<ModelInfo[]> {
    const disc = anchor.utils.bytes.bs58.encode(modelDiscriminator());
    const raw = await this.connection.getProgramAccounts(this.network.registryProgram, { filters: [{ memcmp: { offset: 0, bytes: disc } }] });
    return raw.map((r) => decodeModel(r.pubkey, r.account.data)).sort((a, b) => Number(b.active) - Number(a.active));
  }

  /** The default model new agents get when you don't pick one. */
  async defaultModel(): Promise<PublicKey> {
    return (await this.agentConfig()).model;
  }

  /** Token balances of the agent: USDC and each token slot, in base units. */
  async balances(agent: AgentInfo): Promise<{ usdc: bigint; tokens: bigint[] }> {
    const accs = await this.connection.getMultipleAccountsInfo([agent.usdcHold, ...agent.holds]);
    const amt = (i: number) => (accs[i] ? Buffer.from(accs[i]!.data).readBigUInt64LE(64) : 0n);
    return { usdc: amt(0), tokens: agent.holds.map((_, i) => amt(i + 1)) };
  }

  /** A token's Pyth price in pico-USD (1e-12 USD per whole token). */
  async price(token: TokenInfo): Promise<{ pico: bigint; usd: number; publishTime: number }> {
    const acc = await this.connection.getAccountInfo(this.pda.pythFeed(token.feedId));
    const p = acc && readPythPrice(acc.data);
    if (!p) throw new SwornError(`no Pyth price for ${token.symbol}`);
    return { ...p, usd: Number(p.pico) / 1e12 };
  }

  token(mint: PublicKey | string): TokenInfo | undefined {
    const m = new PublicKey(mint);
    return this.network.tokens.find((t) => t.mint.equals(m));
  }

  /** Public pages for an agent and for checking one decision's proof. */
  links(agent: PublicKey | string, index?: number) {
    const a = new PublicKey(agent);
    return {
      agent: `${this.network.api}/agents/${a.toBase58()}`,
      verify: index === undefined ? undefined : `${this.network.api}/verify/${this.pda.job(a, index).toBase58()}`,
    };
  }

  // ---------------- sending ----------------

  private async send(signer: Signer, txs: Transaction[]): Promise<string[]> {
    const sigs: string[] = [];
    for (const tx of txs) {
      const { blockhash, lastValidBlockHeight } = await this.connection.getLatestBlockhash("confirmed");
      tx.feePayer = signer.publicKey;
      tx.recentBlockhash = blockhash;
      let signed: Transaction;
      if (signer instanceof Keypair) {
        tx.sign(signer);
        signed = tx;
      } else {
        signed = await signer.signTransaction(tx);
      }
      const raw = signed.serialize();
      const sig = await this.connection.sendRawTransaction(raw, { preflightCommitment: "confirmed" });
      await this.confirm(sig, raw, lastValidBlockHeight);
      sigs.push(sig);
    }
    return sigs;
  }

  /** Confirm by polling (no websocket: public RPCs rate-limit those), resending until it lands or expires. */
  private async confirm(sig: string, raw: Uint8Array, lastValidBlockHeight: number): Promise<void> {
    for (let i = 0; ; i++) {
      await new Promise((r) => setTimeout(r, 1_500));
      const st = (await this.connection.getSignatureStatuses([sig])).value[0];
      if (st?.err) throw new SwornError(`transaction ${sig} failed: ${JSON.stringify(st.err)}`);
      if (st && (st.confirmationStatus === "confirmed" || st.confirmationStatus === "finalized")) return;
      if ((await this.connection.getBlockHeight("confirmed")) > lastValidBlockHeight) throw new SwornError(`transaction ${sig} expired before it landed`);
      if (i % 4 === 3) await this.connection.sendRawTransaction(raw, { skipPreflight: true }).catch(() => {});
    }
  }

  private async agentConfig(): Promise<{ model: PublicKey; treasury: PublicKey }> {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const c: any = await (this.program.account as any).agentConfig.fetch(this.pda.config());
    return { model: c.model, treasury: c.treasury };
  }

  // ---------------- agents ----------------

  /**
   * Create an agent account. Its allowed replies and what each one does are fixed forever: funds
   * only ever move as a proven reply says. `tokens` are the mints it may trade against USDC
   * (up to 8); actions refer to them by position.
   */
  async createAgent(
    operator: Signer,
    p: { name: string; tokens: (PublicKey | string)[]; replies: ReplySpec[]; model?: PublicKey | string },
  ): Promise<{ agent: PublicKey; signatures: string[] }> {
    // The model is fixed for the agent's life. Any active model from listModels(); default otherwise.
    const model = p.model ? new PublicKey(p.model) : await this.defaultModel();
    if (p.tokens.length > 8) throw new SwornError("at most 8 tokens");
    if (p.replies.length < 1 || p.replies.length > 32) throw new SwornError("1 to 32 replies");
    for (const r of p.replies) {
      if (r.action.kind !== "hold" && (r.action.token < 0 || r.action.token >= p.tokens.length)) throw new SwornError(`reply ${r.reply}: no token ${r.action.token}`);
      if (r.action.pct < 0 || r.action.pct > 100) throw new SwornError(`reply ${r.reply}: pct must be 0-100`);
    }
    const ids = await this.tokenizeReplies(p.replies.map((r) => r.reply));
    const answers = p.replies.map((r, i) => ({ tokens: ids[i], kind: KIND[r.action.kind], slot: r.action.token, pct: r.action.pct }));
    const maxReply = Math.max(...answers.map((a) => a.tokens.length)) + 1;
    const op = operator.publicKey;
    const id = BigInt(Date.now());
    const agent = this.pda.agent(op, id);
    const name = Buffer.alloc(32);
    Buffer.from(p.name, "utf8").copy(name, 0, 0, 32);
    const create = await this.program.methods
      .createAgent(new BN(id.toString()), [...name], maxReply, answers)
      .accountsStrict({
        operator: op,
        config: this.pda.config(),
        agent,
        usdcMint: this.network.usdcMint,
        usdcHold: this.pda.hold(agent, this.network.usdcMint),
        prompt: this.pda.prompt(agent),
        model,
        tokenProgram: TOKEN_PROGRAM_ID,
        systemProgram: SystemProgram.programId,
        rent: SYSVAR_RENT_PUBKEY,
      })
      .instruction();
    const adds: TransactionInstruction[] = [];
    for (const m of p.tokens) {
      const mint = new PublicKey(m);
      adds.push(
        await this.program.methods
          .addMint()
          .accountsStrict({
            operator: op,
            agent,
            mint,
            hold: this.pda.hold(agent, mint),
            tokenProgram: TOKEN_PROGRAM_ID,
            systemProgram: SystemProgram.programId,
            rent: SYSVAR_RENT_PUBKEY,
          })
          .instruction(),
      );
    }
    const txs = [new Transaction().add(ComputeBudgetProgram.setComputeUnitLimit({ units: 300_000 }), create)];
    for (let i = 0; i < adds.length; i += 3) txs.push(new Transaction().add(...adds.slice(i, i + 3)));
    const signatures = await this.send(operator, txs);
    this.replyTexts.set(agent.toBase58(), p.replies.map((r) => r.reply));
    this.log(`created agent ${agent.toBase58()}`);
    return { agent, signatures };
  }

  /** Move tokens from the signer's own token account into the agent (USDC or one of its tokens). */
  async deposit(from: Signer, agent: AgentInfo, mint: PublicKey | string, amount: bigint): Promise<string> {
    const m = new PublicKey(mint);
    const to = m.equals(this.network.usdcMint) ? agent.usdcHold : agent.holds[agent.mints.findIndex((x) => x.equals(m))];
    if (!to) throw new SwornError(`agent has no account for ${m.toBase58()}`);
    const src = getAssociatedTokenAddressSync(m, from.publicKey);
    return (await this.send(from, [new Transaction().add(createTransferInstruction(src, to, from.publicKey, amount))]))[0];
  }

  /** Operator only, between decisions: withdraw to the operator's own token account. */
  async withdraw(operator: Signer, agent: AgentInfo, mint: PublicKey | string, amount: bigint): Promise<string> {
    const m = new PublicKey(mint);
    const to = getAssociatedTokenAddressSync(m, operator.publicKey);
    const ix = await this.program.methods
      .withdraw(new BN(amount.toString()))
      .accountsStrict({ operator: operator.publicKey, agent: agent.address, hold: this.pda.hold(agent.address, m), to, tokenProgram: TOKEN_PROGRAM_ID })
      .instruction();
    const tx = new Transaction().add(createAssociatedTokenAccountIdempotentInstruction(operator.publicKey, to, operator.publicKey, m), ix);
    return (await this.send(operator, [tx]))[0];
  }

  // ---------------- decisions ----------------

  /**
   * Ask the committed model for a decision on this prompt. The full prompt goes on-chain (in the
   * request's log, its hash on the decision), so anyone can read what the agent saw. Costs the
   * proof fee plus the decision fee (devnet: 0.001 + 0.001 SOL) and the decision account's rent.
   */
  async requestDecision(operator: Signer, agent: AgentInfo | PublicKey | string, prompt: PromptInput): Promise<{ index: number; signatures: string[] }> {
    const a = agent instanceof PublicKey || typeof agent === "string" ? await this.getAgent(agent) : agent;
    if (a.open) throw new SwornError(`decision ${a.openIndex} is still open: execute or close it first`);
    let ids: number[];
    if ("ids" in prompt) {
      ids = prompt.ids;
    } else {
      const t = await this.tokenize(prompt.system, prompt.user);
      if (!t.fits) throw new SwornError(`prompt is ${t.count} tokens; agent-vault posts prompts of up to 731 tokens`);
      ids = t.ids;
    }
    const cfg = await this.agentConfig();
    const op = operator.publicKey;
    const txs: Transaction[] = [];
    for (let i = 0; i < ids.length; i += 200) {
      const ix = await this.program.methods
        .writePrompt(i, ids.slice(i, i + 200), ids.length)
        .accountsStrict({ operator: op, agent: a.address, prompt: this.pda.prompt(a.address) })
        .instruction();
      txs.push(new Transaction().add(ix));
    }
    const index = a.nextDecision;
    const req = await this.program.methods
      .requestDecision()
      .accountsStrict({
        operator: op,
        config: this.pda.config(),
        agent: a.address,
        prompt: this.pda.prompt(a.address),
        decision: this.pda.decision(a.address, index),
        model: a.model,
        job: this.pda.job(a.address, index),
        treasury: cfg.treasury,
        registryProgram: this.network.registryProgram,
        systemProgram: SystemProgram.programId,
      })
      .instruction();
    txs.push(new Transaction().add(ComputeBudgetProgram.setComputeUnitLimit({ units: 400_000 }), req));
    const signatures = await this.send(operator, txs);
    this.log(`decision ${index}: requested (${ids.length}-token prompt)`);
    return { index, signatures };
  }

  /**
   * Wait until the decision's proof is final (or the job ended without one). Polls the registry job.
   * Final means a prover attested the reply and the challenge window passed with no successful
   * challenge.
   */
  async waitForProof(agent: AgentInfo | PublicKey | string, index: number, o: { timeoutMs?: number; pollMs?: number } = {}): Promise<ProofResult> {
    const a = agent instanceof PublicKey || typeof agent === "string" ? await this.getAgent(agent) : agent;
    const until = Date.now() + (o.timeoutMs ?? 30 * 60_000);
    let last = "";
    for (;;) {
      const job = await this.getJob(a.address, index);
      if (job && DONE.includes(job.status)) return this.result(a, index, job.status, job.reply, job.proofSha256, job.proofUri);
      if (!job) {
        // The job is closed once the decision is done: read the result from the decision.
        const d = await this.getDecision(a.address, index);
        if (!d) throw new SwornError(`decision ${index} not found`);
        if (d.state !== "requested") {
          const r = d.answer === null ? [] : [...a.replies[d.answer].tokens, 0];
          return this.result(a, index, d.state === "voided" ? "voided" : "final", r, d.proofSha256, d.proofUri);
        }
      }
      const s = job?.status ?? "posted";
      if (s !== last) this.log(`decision ${index}: ${s}`);
      last = s;
      if (Date.now() > until) throw new SwornError(`decision ${index}: still ${s} after timeout`);
      await new Promise((r) => setTimeout(r, o.pollMs ?? 5_000));
    }
  }

  private result(a: AgentInfo, index: number, status: JobStatus, reply: number[], proofSha256: string, proofUri: string): ProofResult {
    const i = status === "final" ? matchReply(a.replies, reply) : -1;
    return {
      index,
      status,
      reply,
      replyIndex: i,
      replyText: i >= 0 ? this.replyTexts.get(a.address.toBase58())?.[i] : undefined,
      action: i >= 0 ? a.replies[i].action : holdAction(),
      proofSha256,
      proofUri,
      verifyUrl: this.links(a.address, index).verify!,
    };
  }

  /**
   * Do what the proven reply says. The program fixes the side, the token and the amount (pct of
   * the balance); you set the slippage limit on your own money: `slippageBps` under the Pyth price
   * (default 100 = 1%), or an exact `minOut`. A HOLD (or a reply that isn't allowed) just closes
   * the decision. If the job ended without a final proof, the decision is closed as void.
   */
  async execute(operator: Signer, agent: AgentInfo | PublicKey | string, index: number, o: { slippageBps?: number; minOut?: bigint } = {}): Promise<{ signature: string; action: Action; amountIn: bigint }> {
    const a = agent instanceof PublicKey || typeof agent === "string" ? await this.getAgent(agent) : agent;
    const job = await this.getJob(a.address, index);
    if (!job) throw new SwornError(`decision ${index}: no job (already done?)`);
    if (job.status !== "final") {
      if (!DONE.includes(job.status)) throw new SwornError(`decision ${index}: proof is ${job.status}, not final yet`);
      const ix = await this.program.methods
        .closeDecision()
        .accountsStrict({ config: this.pda.config(), agent: a.address, decision: this.pda.decision(a.address, index), job: job.address, model: a.model })
        .instruction();
      const signature = (await this.send(operator, [new Transaction().add(ix)]))[0];
      this.log(`decision ${index}: no final proof (${job.status}); closed`);
      return { signature, action: holdAction(), amountIn: 0n };
    }
    const i = matchReply(a.replies, job.reply);
    const action = i >= 0 ? a.replies[i].action : holdAction();
    const bal = await this.balances(a);
    const isBuy = action.kind === "buy";
    const slotHold = a.holds[action.token] ?? a.usdcHold;
    const source = isBuy ? a.usdcHold : slotHold;
    const dest = isBuy ? slotHold : a.usdcHold;
    const srcBal = isBuy ? bal.usdc : (bal.tokens[action.token] ?? 0n);
    const amountIn = action.kind === "hold" ? 0n : (srcBal * BigInt(action.pct)) / 100n;

    let minOut = 0n;
    let route = Buffer.alloc(0);
    const remaining: { pubkey: PublicKey; isSigner: boolean; isWritable: boolean }[] = [];
    if (amountIn > 0n) {
      const token = this.token(a.mints[action.token]);
      if (!token?.pool) throw new SwornError(`no ${this.network.name} route for ${a.mints[action.token].toBase58()}`);
      const px = await this.price(token);
      const scale = 10n ** BigInt(token.decimals);
      const usdcScale = 10n ** BigInt(this.network.usdcDecimals);
      // Fair output at the oracle price (pico-USD per whole token; USDC = 1 USD).
      const fair = isBuy ? (amountIn * 1_000_000_000_000n * scale) / (px.pico * usdcScale) : (amountIn * px.pico * usdcScale) / (scale * 1_000_000_000_000n);
      minOut = o.minOut ?? (fair * BigInt(10_000 - (o.slippageBps ?? 100))) / 10_000n;
      const sw = this.network.swapProgram;
      const poolUsdc = PublicKey.findProgramAddressSync([Buffer.from("usdc"), token.pool.toBuffer()], sw)[0];
      const poolBase = PublicKey.findProgramAddressSync([Buffer.from("wsol"), token.pool.toBuffer()], sw)[0];
      remaining.push(
        { pubkey: a.address, isSigner: false, isWritable: false },
        { pubkey: source, isSigner: false, isWritable: true },
        { pubkey: dest, isSigner: false, isWritable: true },
        { pubkey: token.pool, isSigner: false, isWritable: false },
        { pubkey: isBuy ? poolUsdc : poolBase, isSigner: false, isWritable: true },
        { pubkey: isBuy ? poolBase : poolUsdc, isSigner: false, isWritable: true },
        { pubkey: this.pda.pythFeed(token.feedId), isSigner: false, isWritable: false },
        { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
      );
      const disc = Buffer.from(sha256(Buffer.from("global:swap"))).subarray(0, 8);
      route = Buffer.concat([disc, Buffer.from(new BN(amountIn.toString()).toArray("le", 8)), Buffer.from(new BN(minOut.toString()).toArray("le", 8))]);
    }
    const ix = await this.program.methods
      .executeDecision(new BN(minOut.toString()), route)
      .accountsStrict({
        operator: operator.publicKey,
        config: this.pda.config(),
        agent: a.address,
        decision: this.pda.decision(a.address, index),
        job: job.address,
        model: a.model,
        source,
        dest,
        swapProgram: this.network.swapProgram,
        tokenProgram: TOKEN_PROGRAM_ID,
      })
      .remainingAccounts(remaining)
      .instruction();
    const signature = (await this.send(operator, [new Transaction().add(ComputeBudgetProgram.setComputeUnitLimit({ units: 400_000 }), ix)]))[0];
    this.log(`decision ${index}: executed ${action.kind}${action.kind === "hold" ? "" : ` ${action.pct}% (in ${amountIn})`}`);
    return { signature, action, amountIn };
  }

  /** request → wait for the proof → execute, in one call. */
  async decide(operator: Signer, agent: AgentInfo | PublicKey | string, prompt: PromptInput, o: { timeoutMs?: number; slippageBps?: number } = {}) {
    const { index } = await this.requestDecision(operator, agent, prompt);
    const proof = await this.waitForProof(agent, index, o);
    const exec = await this.execute(operator, agent, index, o);
    return { ...proof, ...exec };
  }
}
