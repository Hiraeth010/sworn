import "server-only";
import { SERVER_RPC_URL } from "./rpc";
import { cacheLife } from "next/cache";
import { BorshAccountsCoder, type Idl } from "@coral-xyz/anchor";
import { Connection, PublicKey } from "@solana/web3.js";
import regIdlJson from "./idl/proof_registry.json";
import { REGISTRY_PROGRAM } from "./program";

const coder = new BorshAccountsCoder(regIdlJson as Idl);

export type ProverRow = { authority: string; bondSol: number; jobsDone: number; openJobs: number; slashedSol: number; unbonding: boolean };
export type RegistryRules = { minBondSol: number; challengeBondSol: number; slashPct: number; challengeSecs: number; disputeSecs: number; unbondSecs: number; committee: number; threshold: number };

const B58 = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
function b58(bytes: Uint8Array): string {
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
  for (let i = d.length - 1; i >= 0; i--) o += B58[d[i]];
  return o;
}

/** Bonded provers and the registry's rules, read from the chain (every minute). */
export async function getProvers(): Promise<{ provers: ProverRow[]; rules: RegistryRules | null }> {
  "use cache";
  cacheLife({ stale: 60, revalidate: 60, expire: 3600 });
  try {
    const conn = new Connection(SERVER_RPC_URL, "confirmed");
    const raw = await conn.getProgramAccounts(REGISTRY_PROGRAM, { filters: [{ memcmp: { offset: 0, bytes: b58(coder.accountDiscriminator("Prover")) } }] });
    const provers = raw
      .map((r) => {
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const p: any = coder.decode("Prover", r.account.data);
        return {
          authority: p.authority.toBase58(),
          bondSol: Number(p.bond.toString()) / 1e9,
          jobsDone: Number(p.jobs_done.toString()),
          openJobs: p.open_jobs,
          slashedSol: Number(p.slashed_total.toString()) / 1e9,
          unbonding: Number(p.unbond_at.toString()) !== 0,
        };
      })
      .sort((a, b) => b.jobsDone - a.jobsDone);
    const cfgKey = PublicKey.findProgramAddressSync([Buffer.from("config")], REGISTRY_PROGRAM)[0];
    const cfgAcc = await conn.getAccountInfo(cfgKey);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const c: any = cfgAcc ? coder.decode("Config", cfgAcc.data) : null;
    const rules = c
      ? {
          minBondSol: Number(c.min_bond.toString()) / 1e9,
          challengeBondSol: Number(c.challenge_bond.toString()) / 1e9,
          slashPct: c.slash_bps / 100,
          challengeSecs: c.challenge_secs,
          disputeSecs: c.dispute_secs,
          unbondSecs: c.unbond_secs,
          committee: c.committee_len,
          threshold: c.threshold,
        }
      : null;
    return { provers, rules };
  } catch (e) {
    console.error("getProvers", e);
    return { provers: [], rules: null };
  }
}
