import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { Suspense } from "react";
import { getVault } from "@/lib/vaults";
import { modelByAddress } from "@/lib/models";
import Link from "next/link";
import { PublicKey } from "@solana/web3.js";
import { usd, pct, epochLabel, explorer, short, fmtPrice, promptPriceUsd, units, HOLD, FLAGSHIP, pdas } from "@/lib/program";
import { PromptSheet } from "@/components/statement";
import { VaultActions } from "@/components/vault-actions";
import { Ago, NextEpoch } from "@/components/time";

export const metadata: Metadata = { title: "Vault" };

const stateText = { proving: "proving", settled: "settled", executed: "done", voided: "held" } as const;

async function VaultView({ params }: { params: Promise<{ address: string }> }) {
  const { address } = await params;
  if (!/^[1-9A-HJ-NP-Za-km-z]{32,44}$/.test(address)) notFound();
  const d = await getVault(address);
  if (!d) notFound();
  const v = d.vault;
  const model = await modelByAddress(v.model);
  const skipped = d.epochs.length ? d.epochs[0].index - d.epochs.length : 0;

  return (
    <>
      <div className="flex flex-wrap items-baseline gap-x-4 gap-y-2">
        <h1 className="text-[36px] font-semibold leading-[1.05] tracking-[-0.04em] sm:text-[48px]">{v.name || short(v.address)}</h1>
        {v.address === FLAGSHIP && <span className="text-sm text-faint">flagship</span>}
      </div>
      <p className="mt-3 text-[15px] text-muted">
        {v.symbol} / tUSDC · {model?.name ?? "Llama 4 Maverick"} decides {epochLabel(v.epochSecs)} · created by{" "}
        <a href={explorer(v.creator)} target="_blank" rel="noreferrer" className="link font-mono text-[13px] text-fg">
          {short(v.creator)}
        </a>
      </p>

      <dl className="mt-8 grid grid-cols-2 gap-y-6 border-y border-line py-6 sm:grid-cols-4">
        {[
          ["Value", usd(v.navUsd)],
          ["Holding", `${v.base.toLocaleString("en-US", { maximumSignificantDigits: 6 })} ${v.symbol} · ${v.usdc.toFixed(2)} USDC (${v.basePct}% ${v.symbol})`],
          [`${v.symbol} price (Pyth)`, fmtPrice(v.priceUsd)],
          [v.epochOpen ? "Current epoch" : "Next epoch", v.epochOpen ? "proving" : <NextEpoch key="n" genesisTs={v.genesisTs} epochSecs={v.epochSecs} />],
        ].map(([k, val], i) => (
          <div key={i} className="pr-4">
            <dt className="text-[13px] text-faint">{k}</dt>
            <dd className="mt-1 font-mono text-[15px] text-fg">{val}</dd>
          </div>
        ))}
      </dl>

      <div className="mt-12 grid gap-12 lg:grid-cols-[minmax(0,7fr)_minmax(0,5fr)] lg:gap-14">
        <div>
          <h2 className="mb-5 text-[22px] font-semibold tracking-[-0.02em]">Latest prompt and answer</h2>
          {d.latest ? (
            <PromptSheet view={d.latest} vault={v} model={model} />
          ) : (
            <p className="text-[15px] leading-relaxed text-muted">
              No epochs yet. The first one starts {epochLabel(v.epochSecs) === "daily" ? "a day" : "one epoch"} after the vault was created; this page
              will show the exact prompt the model gets.
            </p>
          )}
        </div>
        <div className="space-y-10">
          <VaultActions
            keys={{
              address: v.address,
              usdcVault: v.usdcVault,
              baseVault: v.baseVault,
              shareMint: v.shareMint,
              deadShares: v.deadShares,
              creatorFees: v.creatorFees,
              protocolFees: v.protocolFees,
              baseMint: v.baseMint,
              feedId: v.feedId,
            }}
            symbol={v.symbol}
            epochOpen={v.epochOpen}
            sharePrice={v.sharePrice}
            supply={v.supply}
            minFirstDeposit={Number(v.minFirstDeposit) / 1e6}
            capUsd={Number(v.maxNavMicro) / 1e6}
            navUsd={v.navUsd}
          />
          <div>
            <h2 className="mb-3 text-[18px] font-semibold tracking-[-0.02em]">Rules in the program</h2>
            <dl className="text-[14px]">
              {[
                ["Largest move per epoch", `${pct(v.maxMoveBps)} of the vault`],
                ["Maximum slippage", pct(v.maxSlippageBps)],
                ["Allowed answers", d.template ? d.template.answers.map((a) => `${a.targetPct}%`).join(", ") : "—"],
                ["Proof acceptance", "exact match only"],
                ["Strategy changes", `wait ${Math.round(v.timelockSecs / 60)} min before applying`],
                ["Deposit cap", v.maxNavMicro > 0n ? usd(Number(v.maxNavMicro) / 1e6, 0) : "none"],
              ].map(([k, val]) => (
                <div key={k} className="flex justify-between gap-6 border-b border-line py-2.5">
                  <dt className="text-muted">{k}</dt>
                  <dd className="text-right">{val}</dd>
                </div>
              ))}
            </dl>
          </div>
          <div>
            <h2 className="mb-3 text-[18px] font-semibold tracking-[-0.02em]">Fees</h2>
            <dl className="text-[14px]">
              {[
                ["Management, a year", `${pct(v.creatorMgmtBps)} creator + ${pct(v.protocolMgmtBps)} Sworn`],
                ["Performance, above the high-water mark", `${pct(v.creatorPerfBps)} (Sworn keeps ${pct(v.protocolPerfCutBps)} of it)`],
                ["Fee shares earned so far", `${d.creatorFeeShares.toFixed(4)} creator · ${d.protocolFeeShares.toFixed(4)} Sworn`],
              ].map(([k, val]) => (
                <div key={k} className="flex justify-between gap-6 border-b border-line py-2.5">
                  <dt className="text-muted">{k}</dt>
                  <dd className="text-right">{val}</dd>
                </div>
              ))}
            </dl>
            <p className="mt-3 text-[13px] leading-relaxed text-faint">Fees are paid as new vault shares, so the creator earns only if depositors do.</p>
          </div>
        </div>
      </div>

      <h2 className="mb-5 mt-20 text-[22px] font-semibold tracking-[-0.02em]">Every epoch</h2>
      {d.epochs.length === 0 ? (
        <p className="text-muted">None yet.</p>
      ) : (
        <div className="overflow-x-auto">
          <table className="w-full min-w-[680px] text-left text-[14px]">
            <thead className="text-[13px] text-faint">
              <tr className="border-b border-line-strong">
                {["Epoch", "When", `${v.symbol} price`, "Value", "Was", "Proven answer", "Trade", "Proof", ""].map((h, i) => (
                  <th key={i} className="py-2.5 pr-4 font-normal">
                    {h}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody className="font-mono text-[13px]">
              {d.epochs.map((e) => {
                const buy = e.targetPct !== HOLD && e.targetPct > e.basePct;
                const trade =
                  e.state === "executed" && e.spent > 0n
                    ? buy
                      ? `${units(e.spent, 6).toFixed(2)} → ${units(e.received, v.baseDecimals).toPrecision(4)}`
                      : `${units(e.spent, v.baseDecimals).toPrecision(4)} → ${units(e.received, 6).toFixed(2)}`
                    : "";
                return (
                  <tr key={e.index} className="border-b border-line">
                    <td className="py-3 pr-4">
                      <a href={explorer(e.address)} target="_blank" rel="noreferrer" className="link">
                        {e.index}
                      </a>
                    </td>
                    <td className="py-3 pr-4 font-sans text-muted">
                      <Ago ts={e.publishTime} />
                    </td>
                    <td className="py-3 pr-4">{fmtPrice(promptPriceUsd(e.price, v.priceDecimals))}</td>
                    <td className="py-3 pr-4">{usd(Number(e.navUsd), 0)}</td>
                    <td className="py-3 pr-4 text-muted">{e.basePct}%</td>
                    <td className="py-3 pr-4">{e.targetPct === HOLD ? (e.state === "proving" ? "…" : "hold") : `${e.targetPct}%`}</td>
                    <td className="py-3 pr-4 text-muted">{trade}</td>
                    <td className="py-3 pr-4" title={e.proofSha ? `sha256 ${e.proofSha}` : undefined}>
                      {e.proofKind === "real" ? (
                        <span className="text-ok">FlashProve {e.proofSha.slice(0, 6)}</span>
                      ) : e.proofKind === "mock" ? (
                        <span className="text-faint">simulated</span>
                      ) : (
                        <span className="text-faint">—</span>
                      )}
                      {e.proofKind !== "none" && (
                        <Link href={`/verify/${pdas.job(new PublicKey(v.address), e.index).toBase58()}`} className="link ml-2 font-sans text-[12px] text-muted">
                          check
                        </Link>
                      )}
                    </td>
                    <td className={`py-3 font-sans ${e.state === "executed" ? "text-ok" : "text-faint"}`}>{stateText[e.state]}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
      <p className="mt-5 max-w-2xl text-sm leading-relaxed text-faint">
        Devnet: epochs marked &ldquo;simulated&rdquo; were answered by a mock prover that picks one of this vault&apos;s allowed
        answers instead of running the model. Epochs marked &ldquo;FlashProve&rdquo; were answered by Llama 4 Maverick on our GPU
        prover, with a real proof that our verifier checked.
        {skipped > 0 && ` ${skipped} epoch${skipped === 1 ? " was" : "s were"} skipped (no keeper ran in time).`} Refreshes every 30 seconds.
      </p>
    </>
  );
}

export default function VaultPage({ params }: PageProps<"/vaults/[address]">) {
  return (
    <div className="mx-auto max-w-6xl px-4 pb-24 pt-14 sm:px-6 sm:pt-20">
      <Suspense fallback={<div className="h-96" />}>
        <VaultView params={params} />
      </Suspense>
    </div>
  );
}
