import type { Metadata } from "next";
import { Suspense } from "react";
import { getVault, usd, decisionLabel, tradeLabel, explorer, ADDR, type Epoch } from "@/lib/chain";
import { PromptSheet } from "@/components/statement";
import { Ago, NextEpoch } from "@/components/time";

export const metadata: Metadata = {
  title: "Vault ledger",
  description: "Every epoch of the Sworn vault on Solana devnet: the prompt, the model's answer, and the trade.",
};

const stateText: Record<Epoch["state"], string> = {
  snapshotted: "proving",
  settled: "settled",
  executed: "done",
  voided: "void",
};

async function Ledger() {
  const v = await getVault();
  if (!v)
    return <p className="text-muted">Couldn&apos;t reach Solana devnet just now. This page refreshes every 30 seconds.</p>;
  const price = v.lastPriceCents / 100;
  const nav = v.usdc + v.sol * price;
  const solPct = nav > 0 ? Math.round(((v.sol * price) / nav) * 100) : 0;
  const latest = v.epochs.find((e) => e.state === "executed" || e.state === "voided") ?? v.epochs[0];
  const skipped = v.epochs.length ? v.epochs[0].index - v.epochs.length : 0;

  return (
    <>
      <dl className="grid grid-cols-2 gap-y-6 border-y border-line py-6 sm:grid-cols-4">
        {[
          ["Value", usd(nav)],
          ["Holding", `${v.sol.toFixed(3)} SOL · ${v.usdc.toFixed(2)} USDC (${solPct}% SOL)`],
          ["Last oracle price", usd(price)],
          [v.epochOpen ? "Current epoch" : "Next epoch", v.epochOpen ? "proving" : <NextEpoch key="n" genesisTs={v.genesisTs} epochSecs={v.epochSecs} />],
        ].map(([k, val], i) => (
          <div key={i} className="pr-4">
            <dt className="text-[13px] text-faint">{k}</dt>
            <dd className="mt-1 font-mono text-[15px] text-fg">{val}</dd>
          </div>
        ))}
      </dl>

      <div className="mt-14 grid gap-12 lg:grid-cols-[minmax(0,7fr)_minmax(0,5fr)] lg:gap-16">
        <div>
          <h2 className="mb-5 text-[22px] font-semibold tracking-[-0.02em]">Latest prompt and answer</h2>
          {latest ? <PromptSheet e={latest} /> : <p className="text-muted">No epochs yet.</p>}
        </div>
        <div>
          <h2 className="mb-5 text-[22px] font-semibold tracking-[-0.02em]">Rules in the program</h2>
          <dl className="text-[15px]">
            {[
              ["Epoch length", `${v.epochSecs / 60} minutes`],
              ["Largest move per epoch", `${v.maxMoveBps / 100}% of the vault`],
              ["Maximum slippage", `${v.maxSlippageBps / 100}%`],
              ["Allowed answers", "0, 20, 40, 60, 80, 100 (% in SOL)"],
              ["Proof acceptance", "exact match only"],
              ["Prompt changes", "30-minute timelock"],
            ].map(([k, val]) => (
              <div key={k} className="flex justify-between gap-6 border-b border-line py-3">
                <dt className="text-muted">{k}</dt>
                <dd className="text-right">{val}</dd>
              </div>
            ))}
          </dl>
          <p className="mt-6 text-sm leading-relaxed text-muted">
            On Solana Explorer:{" "}
            <a href={explorer(ADDR.vault)} target="_blank" rel="noreferrer" className="link text-fg">
              vault
            </a>
            ,{" "}
            <a href={explorer(ADDR.provenVault)} target="_blank" rel="noreferrer" className="link text-fg">
              vault program
            </a>
            ,{" "}
            <a href={explorer(ADDR.proofRegistry)} target="_blank" rel="noreferrer" className="link text-fg">
              proof registry
            </a>
            .
          </p>
        </div>
      </div>

      <h2 className="mb-5 mt-20 text-[22px] font-semibold tracking-[-0.02em]">Every epoch</h2>
      <div className="overflow-x-auto">
        <table className="w-full min-w-[720px] text-left text-[14px]">
          <thead className="text-[13px] text-faint">
            <tr className="border-b border-line-strong">
              {["Epoch", "When", "SOL", "Value", "Was", "Answer", "Trade", ""].map((h, i) => (
                <th key={i} className="py-2.5 pr-4 font-normal">
                  {h}
                </th>
              ))}
            </tr>
          </thead>
          <tbody className="font-mono text-[13px]">
            {v.epochs.map((e) => (
              <tr key={e.index} className="border-b border-line">
                <td className="py-3 pr-4">
                  <a href={explorer(e.address)} target="_blank" rel="noreferrer" className="link">
                    {e.index}
                  </a>
                </td>
                <td className="py-3 pr-4 font-sans text-muted">
                  <Ago ts={e.publishTime} />
                </td>
                <td className="py-3 pr-4">{(e.priceCents / 100).toFixed(2)}</td>
                <td className="py-3 pr-4">{usd(e.navUsd, 0)}</td>
                <td className="py-3 pr-4 text-muted">{e.solPct}%</td>
                <td className="py-3 pr-4">{decisionLabel(e.decision)}</td>
                <td className="py-3 pr-4 text-muted">{tradeLabel(e) ?? ""}</td>
                <td className={`py-3 font-sans ${e.state === "executed" ? "text-ok" : "text-faint"}`}>{stateText[e.state]}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="mt-5 max-w-2xl text-sm leading-relaxed text-faint">
        Proofs on devnet come from a mock prover until a GPU prover is attached; the same flow ran with real proofs on
        H100s.
        {skipped > 0 &&
          ` ${skipped} epoch${skipped === 1 ? " was" : "s were"} skipped while our agents were offline; nobody else ran a keeper.`}{" "}
        Refreshes every 30 seconds.
      </p>
    </>
  );
}

export default function VaultPage() {
  return (
    <div className="mx-auto max-w-6xl px-4 pb-24 pt-14 sm:px-6 sm:pt-20">
      <h1 className="text-[40px] font-semibold leading-[1.05] tracking-[-0.04em] sm:text-[52px]">Vault ledger</h1>
      <p className="mt-4 max-w-xl text-[17px] leading-relaxed text-muted">
        Vault 2 on Solana devnet. Every epoch the program writes a prompt, the model answers, and the vault trades on the
        answer. All of it below comes straight from the chain.
      </p>
      <div className="mt-10">
        <Suspense fallback={<div className="h-96" />}>
          <Ledger />
        </Suspense>
      </div>
    </div>
  );
}
