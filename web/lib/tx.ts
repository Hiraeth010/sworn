// Transactions the site asks the user's wallet to sign. No server, no keys: plain instructions.
import { AnchorProvider, BN, Program, type Wallet } from "@coral-xyz/anchor";
import { ComputeBudgetProgram, Connection, Keypair, PublicKey, SystemProgram, SYSVAR_RENT_PUBKEY, Transaction, type TransactionInstruction } from "@solana/web3.js";
import { createAssociatedTokenAccountIdempotentInstruction, getAssociatedTokenAddressSync, TOKEN_PROGRAM_ID } from "@solana/spl-token";
import { idl, pdas, pythFeedAccount, USDC_MINT, type Token } from "./program";

function program(conn: Connection) {
  // A read-only provider: we only build instructions, the wallet signs elsewhere.
  const wallet = { publicKey: Keypair.generate().publicKey } as unknown as Wallet;
  return new Program(idl, new AnchorProvider(conn, wallet, {}));
}

export type CreateParams = {
  name: string;
  token: Token;
  epochSecs: number;
  maxMoveBps: number;
  maxSlippageBps: number;
  creatorMgmtBps: number;
  creatorPerfBps: number;
  /** 0 = no cap */
  maxNavUsd: number;
  priceDecimals: number;
  priceStep: number;
  /** proof-registry Model address; the protocol default if omitted. */
  model?: string;
};

export type BuiltTemplate = { template: number[]; answers: { tokens: number[]; pct: number }[]; maxReply: number };

const TEMPLATE_VERSION = 1;
const CHUNK = 200;

function name32(s: string): number[] {
  const b = Buffer.alloc(32);
  Buffer.from(s, "utf8").copy(b, 0, 0, 32);
  return [...b];
}

/** Every transaction needed to create and freeze a vault, in order. */
export async function buildCreateVault(conn: Connection, creator: PublicKey, p: CreateParams, t: BuiltTemplate) {
  const prog = program(conn);
  const vaultId = BigInt(Date.now());
  const vault = pdas.vault(creator, vaultId);
  const protocol = pdas.protocol();
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const proto: any = await (prog.account as any).protocol.fetch(protocol);
  const shareMint = pdas.shares(vault);
  const template = pdas.template(vault, TEMPLATE_VERSION);
  // The model the vault decides with (protocol default unless the creator picked another).
  const model: PublicKey = p.model ? new PublicKey(p.model) : proto.model;

  const params = {
    name: name32(p.name),
    pythFeedId: [...Buffer.from(p.token.feed_id, "hex")],
    epochSecs: p.epochSecs,
    snapshotWindowSecs: 450,
    attestSecs: 600,
    executeSecs: 600,
    timelockSecs: Math.max(2 * p.epochSecs, 1_800),
    maxPriceAgeSecs: 600,
    maxMoveBps: p.maxMoveBps,
    maxSlippageBps: p.maxSlippageBps,
    maxConfBps: 200,
    priceDecimals: p.priceDecimals,
    priceStep: new BN(p.priceStep),
    minTradeMicro: new BN(1_000_000),
    minFirstDeposit: new BN(10_000_000),
    maxNavMicro: new BN(Math.round(p.maxNavUsd * 1e6)),
    creatorMgmtBps: p.creatorMgmtBps,
    creatorPerfBps: p.creatorPerfBps,
  };
  const cu = ComputeBudgetProgram.setComputeUnitLimit({ units: 400_000 });
  const init = await prog.methods
    .initVault(new BN(vaultId.toString()), params)
    .accountsStrict({
      creator,
      protocol,
      vault,
      model,
      digits: pdas.digits(model),
      usdcMint: proto.usdcMint,
      baseMint: new PublicKey(p.token.mint),
      mintAuth: pdas.mintAuth(vault),
      shareMint,
      deadAuth: pdas.deadAuth(vault),
      deadShares: pdas.dead(vault),
      usdcVault: pdas.usdc(vault),
      baseVault: pdas.base(vault),
      creatorFees: pdas.creatorFees(vault),
      treasury: proto.treasury,
      protocolFees: pdas.protocolFees(vault),
      tokenProgram: TOKEN_PROGRAM_ID,
      systemProgram: SystemProgram.programId,
      rent: SYSVAR_RENT_PUBKEY,
    })
    .instruction();
  const edit = { creator, vault, template };
  const create = await prog.methods.createTemplate(TEMPLATE_VERSION).accountsStrict({ creator, vault, template, systemProgram: SystemProgram.programId }).instruction();
  const answers = await prog.methods
    .setAnswers(t.answers.map((a) => ({ tokens: a.tokens, targetPct: a.pct })))
    .accountsStrict(edit)
    .instruction();
  const writes: TransactionInstruction[] = [];
  for (let i = 0; i < t.template.length; i += CHUNK) {
    writes.push(await prog.methods.writeTemplate(i, t.template.slice(i, i + CHUNK), t.template.length, t.maxReply).accountsStrict(edit).instruction());
  }
  const freeze = await prog.methods.freezeTemplate().accountsStrict(edit).instruction();

  const txs = [new Transaction().add(cu, init), new Transaction().add(create, answers), ...writes.map((w) => new Transaction().add(w)), new Transaction().add(freeze)];
  return { vault, vaultId, txs };
}

type VaultKeys = {
  address: string;
  usdcVault: string;
  baseVault: string;
  shareMint: string;
  deadShares: string;
  creatorFees: string;
  protocolFees: string;
  baseMint: string;
  feedId: string;
};

export async function buildDeposit(conn: Connection, user: PublicKey, v: VaultKeys, amountMicro: bigint) {
  const prog = program(conn);
  const vault = new PublicKey(v.address);
  const shareMint = new PublicKey(v.shareMint);
  const userUsdc = getAssociatedTokenAddressSync(USDC_MINT, user);
  const userShares = getAssociatedTokenAddressSync(shareMint, user);
  const ix = await prog.methods
    .deposit(new BN(amountMicro.toString()))
    .accountsStrict({
      user,
      vault,
      deadShares: new PublicKey(v.deadShares),
      priceUpdate: pythFeedAccount(v.feedId),
      usdcVault: new PublicKey(v.usdcVault),
      baseVault: new PublicKey(v.baseVault),
      shareMint,
      mintAuth: pdas.mintAuth(vault),
      creatorFees: new PublicKey(v.creatorFees),
      protocolFees: new PublicKey(v.protocolFees),
      userUsdc,
      userShares,
      tokenProgram: TOKEN_PROGRAM_ID,
    })
    .instruction();
  return new Transaction().add(createAssociatedTokenAccountIdempotentInstruction(user, userShares, user, shareMint), ix);
}

export async function buildWithdraw(conn: Connection, user: PublicKey, v: VaultKeys, shares: bigint) {
  const prog = program(conn);
  const vault = new PublicKey(v.address);
  const shareMint = new PublicKey(v.shareMint);
  const baseMint = new PublicKey(v.baseMint);
  const userUsdc = getAssociatedTokenAddressSync(USDC_MINT, user);
  const userBase = getAssociatedTokenAddressSync(baseMint, user);
  const ix = await prog.methods
    .withdraw(new BN(shares.toString()))
    .accountsStrict({
      user,
      vault,
      usdcVault: new PublicKey(v.usdcVault),
      baseVault: new PublicKey(v.baseVault),
      shareMint,
      mintAuth: pdas.mintAuth(vault),
      creatorFees: new PublicKey(v.creatorFees),
      protocolFees: new PublicKey(v.protocolFees),
      userShares: getAssociatedTokenAddressSync(shareMint, user),
      userUsdc,
      userBase,
      tokenProgram: TOKEN_PROGRAM_ID,
    })
    .instruction();
  return new Transaction().add(
    createAssociatedTokenAccountIdempotentInstruction(user, userUsdc, user, USDC_MINT),
    createAssociatedTokenAccountIdempotentInstruction(user, userBase, user, baseMint),
    ix,
  );
}

/** Send already-signed transactions one by one, waiting for each. */
export async function sendAll(conn: Connection, signed: Transaction[], onStep?: (i: number, sig: string) => void) {
  const sigs: string[] = [];
  for (let i = 0; i < signed.length; i++) {
    const sig = await conn.sendRawTransaction(signed[i].serialize());
    const r = await conn.confirmTransaction(sig, "confirmed");
    if (r.value.err) throw new Error(`transaction ${i + 1} failed: ${JSON.stringify(r.value.err)}`);
    sigs.push(sig);
    onStep?.(i, sig);
  }
  return sigs;
}

/** Fill in fee payer + blockhash so a wallet can sign them all at once. */
export async function prepare(conn: Connection, payer: PublicKey, txs: Transaction[]) {
  const { blockhash, lastValidBlockHeight } = await conn.getLatestBlockhash("confirmed");
  for (const t of txs) {
    t.feePayer = payer;
    t.recentBlockhash = blockhash;
    t.lastValidBlockHeight = lastValidBlockHeight;
  }
  return txs;
}
