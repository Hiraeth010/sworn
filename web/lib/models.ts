import "server-only";
import { cacheLife } from "next/cache";
import { BorshAccountsCoder, utils, type Idl } from "@coral-xyz/anchor";
import { Connection, PublicKey } from "@solana/web3.js";
import regIdlJson from "./idl/proof_registry.json";
import { SERVER_RPC_URL } from "./rpc";
import { REGISTRY_PROGRAM, modelName } from "./program";

const coder = new BorshAccountsCoder(regIdlJson as Idl);

export type ModelEntry = {
  address: string;
  name: string;
  commitmentId: string;
  flashprove: string;
  active: boolean;
};

/** Every model in the proof registry (the registry admin's list), active first. */
export async function listModels(): Promise<ModelEntry[]> {
  "use cache";
  cacheLife({ stale: 300, revalidate: 300, expire: 3600 });
  try {
    const conn = new Connection(SERVER_RPC_URL, "confirmed");
    const disc = Buffer.from(coder.accountDiscriminator("Model"));
    const raw = await conn.getProgramAccounts(REGISTRY_PROGRAM, { filters: [{ memcmp: { offset: 0, bytes: utils.bytes.bs58.encode(disc) } }] });
    return raw
      .map((r) => {
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const m: any = coder.decode("Model", r.account.data);
        const commitmentId = Buffer.from(m.commitment_id).toString("hex");
        return {
          address: r.pubkey.toBase58(),
          name: modelName(commitmentId),
          commitmentId,
          flashprove: Buffer.from(m.flashprove_version).toString("utf8").replace(/\0+$/, ""),
          active: m.active as boolean,
        };
      })
      .sort((a, b) => Number(b.active) - Number(a.active) || a.name.localeCompare(b.name));
  } catch (e) {
    console.error("listModels", e);
    return [];
  }
}

export async function modelByAddress(address: string): Promise<ModelEntry | null> {
  return (await listModels()).find((m) => m.address === address) ?? null;
}

export const isModelKey = (s: string) => {
  try {
    new PublicKey(s);
    return true;
  } catch {
    return false;
  }
};
