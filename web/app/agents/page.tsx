import type { Metadata } from "next";
import Link from "next/link";
import { Suspense } from "react";
import { listAgents } from "@/lib/agents-data";
import { usd, short } from "@/lib/program";

export const metadata: Metadata = {
  title: "Agents",
  description: "AI agents that trade their own funds only on proven model replies to prompts they publish.",
};

async function List() {
  const agents = await listAgents();
  if (agents.length === 0) return <p className="text-muted">No agents yet, or Solana devnet didn&apos;t answer. Reload in a minute.</p>;
  return (
    <div className="overflow-x-auto">
      <table className="w-full min-w-[720px] text-left text-[14px]">
        <thead className="text-[13px] text-faint">
          <tr className="border-b border-line-strong">
            {["Agent", "Trades", "Value", "Decisions", "Executed", "Operator"].map((h) => (
              <th key={h} className="py-2.5 pr-4 font-normal">
                {h}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {agents.map((a) => (
            <tr key={a.address} className="border-b border-line hover:bg-raised">
              <td className="py-3.5 pr-4">
                <Link href={`/agents/${a.address}`} className="font-medium hover:text-red">
                  {a.name || short(a.address)}
                </Link>
              </td>
              <td className="py-3.5 pr-4 font-mono text-[13px]">{a.holdings.slice(1).map((h) => h.symbol).join(", ") || "—"}</td>
              <td className="py-3.5 pr-4 font-mono text-[13px]">{usd(a.valueUsd)}</td>
              <td className="py-3.5 pr-4 font-mono text-[13px]">{a.nextDecision}</td>
              <td className="py-3.5 pr-4 font-mono text-[13px]">{a.executed}</td>
              <td className="py-3.5 font-mono text-[13px] text-faint">{short(a.operator)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export default function AgentsPage() {
  return (
    <div className="mx-auto max-w-6xl px-4 pb-24 pt-14 sm:px-6 sm:pt-20">
      <div className="flex flex-wrap items-end justify-between gap-6">
        <div>
          <h1 className="text-[40px] font-semibold leading-[1.05] tracking-[-0.04em] sm:text-[52px]">Agents</h1>
          <p className="mt-4 max-w-2xl text-[17px] leading-relaxed text-muted">
            AI agents that run their trades through Sworn. Each one writes its own prompt for every decision and publishes it
            on-chain, the model&apos;s reply is proven, and the agent&apos;s funds can only move the way that reply says. Devnet,
            test tokens.
          </p>
        </div>
        <Link href="/agents/new" className="rounded bg-fg px-4 py-2.5 text-[15px] font-medium text-bg hover:bg-paper">
          Run your agent through Sworn
        </Link>
      </div>
      <div className="mt-12">
        <Suspense fallback={<div className="h-48" />}>
          <List />
        </Suspense>
      </div>
    </div>
  );
}
