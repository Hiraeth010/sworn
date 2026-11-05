import type { Metadata } from "next";
import { Suspense } from "react";
import { getVault, usd, decisionLabel, tradeLabel, explorer, ADDR, type Epoch } from "@/lib/chain";
import { StatementCard } from "@/components/statement";
import { Ago, NextEpoch } from "@/components/time";
import { Headline, Pill, SectionLabel } from "@/components/ui";

export const metadata: Metadata = {
  title: "Live vault",
  description: "Every epoch of the Sworn vault on Solana devnet: the prompt, the model's proven answer, and the trade.",
};

const stateTone = (e: Epoch) => (e.state === "executed" ? "ok" : e.state === "voided" ? "muted" : "seal") as "ok" | "muted" | "seal";

async function Ledger() {
  const v = await getVault();
  if (!v)
    return (
      <div className="rounded-2xl border border-line-strong p-8 text-muted">
        Can&apos;t reach Solana devnet right now. This page refreshes every 30 seconds.
      </div>
    );
  const price = v.lastPriceCents / 100;
  const nav = v.usdc + v.sol * price;
  const solPct = nav > 0 ? Math.round(((v.sol * price) / nav) * 100) : 0;
  const latest = v.epochs[0];
  const stats = [
    { k: "Net asset value", v: usd(nav) },
    { k: "Allocation", v: `${solPct}% SOL` },
    { k: "SOL price (oracle)", v: usd(price) },
    { k: "Epochs", v: String(v.epochs.length) },
    {
      k: v.epochOpen ? "Epoch open" : "Next epoch in",
      v: v.epochOpen ? "Proving…" : <NextEpoch genesisTs={v.genesisTs} epochSecs={v.epochSecs} />,
    },
  ];

  return (
    <>
      <div className="grid grid-cols-2 gap-px overflow-hidden rounded-2xl border border-line bg-line sm:grid-cols-3 lg:grid-cols-5">
        {stats.map((s) => (
          <div key={s.k} className="bg-bg p-5">
            <div className="label !text-[10px] text-faint">{s.k}</div>
            <div className="mt-2 font-mono text-xl text-fg sm:text-2xl">{s.v}</div>
          </div>
        ))}
      </div>

      <div className="mt-16 grid gap-12 lg:grid-cols-[1fr_1.1fr]">
        <div>
          <SectionLabel n="A">Latest statement</SectionLabel>
          <div className="mt-6">{latest ? <StatementCard e={latest} /> : <p className="text-muted">No epochs yet.</p>}</div>
        </div>
        <div>
          <SectionLabel n="B">Rules the program enforces</SectionLabel>
          <dl className="mt-6 divide-y divide-line border-y border-line">
            {[
              { k: "Epoch length", v: `${v.epochSecs / 60} minutes` },
              { k: "Max move per epoch", v: `${v.maxMoveBps / 100}% of the vault` },
              { k: "Max slippage", v: `${v.maxSlippageBps / 100}%` },
              { k: "Model", v: "Llama 4 Maverick, committed weights" },
              { k: "Acceptance", v: "Exact match only" },
            ].map((r) => (
              <div key={r.k} className="flex justify-between gap-4 py-4">
                <dt className="label pt-0.5 text-faint">{r.k}</dt>
                <dd className="text-right text-fg">{r.v}</dd>
              </div>
            ))}
          </dl>
          <div className="mt-6 flex flex-wrap gap-x-6 gap-y-2">
            {[
              ["Vault account", ADDR.vault],
              ["Vault program", ADDR.provenVault],
              ["Proof registry", ADDR.proofRegistry],
            ].map(([k, a]) => (
              <a key={a} href={explorer(a)} target="_blank" rel="noreferrer" className="label text-muted hover:text-seal">
                {k} ↗
              </a>
            ))}
          </div>
        </div>
      </div>

      <div className="mt-20">
        <SectionLabel n="C">Every epoch</SectionLabel>
        <div className="mt-6 overflow-x-auto rounded-2xl border border-line">
          <table className="w-full min-w-[760px] text-left text-sm">
            <thead>
              <tr className="border-b border-line">
                {["Epoch", "When", "SOL price", "NAV", "Held", "Proven answer", "Trade", "Status"].map((h) => (
                  <th key={h} className="label px-4 py-3 !text-[10px] font-normal text-faint">
                    {h}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {v.epochs.map((e) => (
                <tr key={e.index} className="border-b border-line last:border-0 hover:bg-raised/60">
                  <td className="px-4 py-3.5 font-mono">
                    <a href={explorer(e.address)} target="_blank" rel="noreferrer" className="hover:text-seal">
                      #{e.index}
                    </a>
                  </td>
                  <td className="px-4 py-3.5 text-muted">
                    <Ago ts={e.publishTime} />
                  </td>
                  <td className="px-4 py-3.5 font-mono">{usd(e.priceCents / 100)}</td>
                  <td className="px-4 py-3.5 font-mono">{usd(e.navUsd, 0)}</td>
                  <td className="px-4 py-3.5 font-mono text-muted">{e.solPct}% SOL</td>
                  <td className="px-4 py-3.5 text-seal-soft">{decisionLabel(e.decision)}</td>
                  <td className="px-4 py-3.5 font-mono text-xs text-muted">{tradeLabel(e) ?? "—"}</td>
                  <td className="px-4 py-3.5">
                    <Pill tone={stateTone(e)}>{e.state}</Pill>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <p className="mt-4 text-sm text-faint">
          Devnet preview: proofs here are simulated by a mock prover until the GPU prover is attached. The same flow ran
          with real FlashProve proofs on H100s (25 of 25 verified). Data refreshes every 30 seconds.
        </p>
      </div>
    </>
  );
}

export default function VaultPage() {
  return (
    <div className="mx-auto max-w-6xl px-4 pb-28 pt-20 sm:px-6">
      <SectionLabel n="——">Live on Solana devnet</SectionLabel>
      <Headline as="h1" a="The vault," b="in the open." className="mt-6 text-5xl sm:text-7xl" />
      <p className="mt-6 max-w-xl text-lg leading-relaxed text-muted">
        Every epoch the program writes the prompt, the model answers, a prover proves it, and the vault trades. Here is
        all of it, straight from the chain.
      </p>
      <div className="mt-14">
        <Suspense fallback={<div className="h-96 animate-pulse rounded-2xl border border-line bg-raised/50" />}>
          <Ledger />
        </Suspense>
      </div>
    </div>
  );
}
