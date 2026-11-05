import type { Metadata } from "next";
import Link from "next/link";
import { Suspense } from "react";
import { listVaults } from "@/lib/vaults";
import { usd, pct, epochLabel, FLAGSHIP, short } from "@/lib/program";

export const metadata: Metadata = {
  title: "Vaults",
  description: "Every Sworn vault on Solana devnet: its token, strategy schedule, fees and value.",
};

async function List() {
  const vaults = await listVaults();
  if (vaults.length === 0) return <p className="text-muted">Couldn&apos;t reach Solana devnet just now. Reload in a minute.</p>;
  return (
    <div className="overflow-x-auto">
      <table className="w-full min-w-[760px] text-left text-[14px]">
        <thead className="text-[13px] text-faint">
          <tr className="border-b border-line-strong">
            {["Vault", "Token", "Value", "In token", "Decides", "Fees (mgmt / perf)", "Epochs", "Creator"].map((h) => (
              <th key={h} className="py-2.5 pr-4 font-normal">
                {h}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {vaults.map((v) => (
            <tr key={v.address} className="border-b border-line hover:bg-raised">
              <td className="py-3.5 pr-4">
                <Link href={`/vaults/${v.address}`} className="font-medium hover:text-red">
                  {v.name || short(v.address)}
                </Link>
                {v.address === FLAGSHIP && <span className="ml-2 text-[12px] text-faint">flagship</span>}
              </td>
              <td className="py-3.5 pr-4 font-mono text-[13px]">{v.symbol}</td>
              <td className="py-3.5 pr-4 font-mono text-[13px]">{usd(v.navUsd)}</td>
              <td className="py-3.5 pr-4 font-mono text-[13px] text-muted">{v.basePct}%</td>
              <td className="py-3.5 pr-4 text-muted">{epochLabel(v.epochSecs)}</td>
              <td className="py-3.5 pr-4 font-mono text-[13px] text-muted">
                {pct(v.creatorMgmtBps + v.protocolMgmtBps)} / {pct(v.creatorPerfBps)}
              </td>
              <td className="py-3.5 pr-4 font-mono text-[13px]">{v.epochs}</td>
              <td className="py-3.5 font-mono text-[13px] text-faint">{short(v.creator)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export default function VaultsPage() {
  return (
    <div className="mx-auto max-w-6xl px-4 pb-24 pt-14 sm:px-6 sm:pt-20">
      <div className="flex flex-wrap items-end justify-between gap-6">
        <div>
          <h1 className="text-[40px] font-semibold leading-[1.05] tracking-[-0.04em] sm:text-[52px]">Vaults</h1>
          <p className="mt-4 max-w-xl text-[17px] leading-relaxed text-muted">
            Each vault is a strategy someone wrote in plain English. The model reads it with live prices every epoch,
            and the vault trades on the proven answer. Devnet, test tokens.
          </p>
        </div>
        <Link href="/create" className="rounded bg-fg px-4 py-2.5 text-[15px] font-medium text-bg hover:bg-paper">
          Create a vault
        </Link>
      </div>
      <div className="mt-12">
        <Suspense fallback={<div className="h-64" />}>
          <List />
        </Suspense>
      </div>
      <p className="mt-6 text-sm text-faint">Management fees include the protocol&apos;s 1% a year. Refreshes every 30 seconds.</p>
    </div>
  );
}
