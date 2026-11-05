import "server-only";
import { SERVER_RPC_URL } from "./rpc";
import { cacheLife } from "next/cache";
import { BorshAccountsCoder, BorshInstructionCoder, utils, type Idl } from "@coral-xyz/anchor";
import { Connection, PublicKey } from "@solana/web3.js";
import { createHash } from "node:crypto";
import regIdlJson from "./idl/proof_registry.json";
import { REGISTRY_PROGRAM } from "./program";

const regIdl = regIdlJson as Idl;
const ixCoder = new BorshInstructionCoder(regIdl);
const accCoder = new BorshAccountsCoder(regIdl);

export const WINDOW = 1024;

/** FlashProve request file: prompt ‖ reply ‖ zero fill (1,024 words), then the checked range r, e. */
export function requestBytes(prompt: number[], reply: number[]): { bytes: Buffer; r: number; e: number } {
  const r = prompt.length - 1;
  const e = prompt.length + reply.length - 1;
  const b = Buffer.alloc((WINDOW + 2) * 4);
  [...prompt, ...reply].forEach((t, i) => b.writeUInt32LE(t >>> 0, i * 4));
  b.writeUInt32LE(r, WINDOW * 4);
  b.writeUInt32LE(e, WINDOW * 4 + 4);
  return { bytes: b, r, e };
}

export type ModelInfo = { address: string; commitmentId: string; configHash: string; ivkKeyHash: string; endTokens: number[]; flashprove: string };

export async function getModel(address: string): Promise<ModelInfo | null> {
  "use cache";
  cacheLife("hours");
  const a = await new Connection(SERVER_RPC_URL, "confirmed").getAccountInfo(new PublicKey(address));
  if (!a) return null;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const m: any = accCoder.decode("Model", a.data);
  const hex = (x: number[]) => Buffer.from(x).toString("hex");
  return {
    address,
    commitmentId: hex(m.commitment_id),
    configHash: hex(m.config_hash),
    ivkKeyHash: hex(m.ivk_key_hash),
    endTokens: (m.end_tokens as number[]).filter((t) => t !== 0),
    flashprove: Buffer.from(m.flashprove_version).toString("utf8").replace(/\0+$/, ""),
  };
}

export type RebuiltJob = {
  job: string;
  requester: string;
  model: string;
  prompt: number[];
  reply: number[];
  range: string;
  endToken: number;
  requestSha256: string;
  proofSha256: string;
  proofUri: string;
  postTx: string;
  attestTx: string;
};

type RawIx = { programId: PublicKey; accounts: PublicKey[]; data: Buffer };

/**
 * Rebuild a job's request file from public transaction history, even after the job account was
 * closed: the prompt is in its post_job call, the reply in its attest call.
 */
export async function rebuildJob(jobAddress: string): Promise<RebuiltJob | null> {
  "use cache";
  cacheLife("days");
  const conn = new Connection(SERVER_RPC_URL, "confirmed");
  const job = new PublicKey(jobAddress);
  const sigs = await conn.getSignaturesForAddress(job, { limit: 50 });
  let post: { prompt: number[]; requester: string; model: string; tx: string } | null = null;
  let attest: { reply: number[]; sha: string; uri: string; tx: string } | null = null;
  for (const s of [...sigs].reverse()) {
    if (s.err) continue;
    const tx = await conn.getTransaction(s.signature, { maxSupportedTransactionVersion: 0, commitment: "confirmed" });
    if (!tx) continue;
    const keys = [...tx.transaction.message.staticAccountKeys, ...(tx.meta?.loadedAddresses?.writable ?? []), ...(tx.meta?.loadedAddresses?.readonly ?? [])];
    const ixs: RawIx[] = [
      ...tx.transaction.message.compiledInstructions.map((c) => ({ programId: keys[c.programIdIndex], accounts: c.accountKeyIndexes.map((i) => keys[i]), data: Buffer.from(c.data) })),
      ...(tx.meta?.innerInstructions ?? []).flatMap((inner) =>
        inner.instructions.map((c) => ({ programId: keys[c.programIdIndex], accounts: c.accounts.map((i) => keys[i]), data: Buffer.from(utils.bytes.bs58.decode(c.data)) })),
      ),
    ];
    for (const ix of ixs) {
      if (!ix.programId?.equals(REGISTRY_PROGRAM)) continue;
      const d = ixCoder.decode(ix.data);
      if (!d) continue;
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const args: any = d.data;
      if (d.name === "post_job" && ix.accounts[3]?.equals(job)) {
        post = { prompt: (args.prompt as number[]).map((x) => x >>> 0), requester: ix.accounts[1].toBase58(), model: ix.accounts[2].toBase58(), tx: s.signature };
      } else if (d.name === "attest" && ix.accounts[4]?.equals(job)) {
        attest = {
          reply: (args.reply as number[]).map((x) => x >>> 0),
          sha: Buffer.from(args.proof_sha256).toString("hex"),
          uri: Buffer.from(args.proof_uri).toString("utf8").replace(/\0+$/, ""),
          tx: s.signature,
        };
      }
    }
    if (post && attest) break;
  }
  if (!post || !attest) return null;
  const { bytes, r, e } = requestBytes(post.prompt, attest.reply);
  return {
    job: jobAddress,
    requester: post.requester,
    model: post.model,
    prompt: post.prompt,
    reply: attest.reply,
    range: `${r}:${e}`,
    endToken: attest.reply[attest.reply.length - 1],
    requestSha256: createHash("sha256").update(bytes).digest("hex"),
    proofSha256: attest.sha,
    proofUri: attest.uri,
    postTx: post.tx,
    attestTx: attest.tx,
  };
}
