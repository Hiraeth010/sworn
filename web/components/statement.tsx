import Link from "next/link";
import { getVault, decisionLabel, tradeLabel, usd, MODEL_COMMITMENT, explorer, type Epoch } from "@/lib/chain";
import { Ago } from "./time";
import { Pill } from "./ui";

function Row({ k, v, note }: { k: string; v: React.ReactNode; note?: string }) {
  return (
    <div className="grid grid-cols-[72px_1fr] gap-4 border-t border-line py-3 sm:grid-cols-[96px_1fr_auto]">
      <dt className="label pt-0.5 text-faint">{k}</dt>
      <dd className="min-w-0 text-[15px] text-fg">{v}</dd>
      {note && <dd className="label col-start-2 !text-[10px] text-faint sm:col-start-3 sm:pt-1">{note}</dd>}
    </div>
  );
}

function Stamp() {
  return (
    <div className="pointer-events-none absolute -right-5 -top-6 rotate-[14deg] select-none sm:-right-8">
      <div className="flex size-24 items-center justify-center rounded-full border-2 border-seal/70 text-seal shadow-[0_0_40px_-10px_var(--seal)] sm:size-28">
        <div className="flex size-[84%] flex-col items-center justify-center rounded-full border border-seal/50">
          <span className="label !text-[9px] !tracking-[0.3em]">Proven</span>
          <span className="text-lg font-semibold tracking-tight">SWORN</span>
          <span className="label !text-[8px] !tracking-[0.3em]">exact match</span>
        </div>
      </div>
    </div>
  );
}

export function StatementCard({ e }: { e: Epoch }) {
  const trade = tradeLabel(e);
  const status = e.state === "executed" ? "Executed" : e.state === "voided" ? "Voided" : e.state === "settled" ? "Settled" : "Proving";
  return (
    <div className="relative rounded-2xl border border-line-strong bg-raised/80 p-5 text-left shadow-2xl shadow-black/40 backdrop-blur sm:p-7">
      <Stamp />
      <div className="mb-4 flex flex-wrap items-center gap-3 pr-16">
        <span className="label text-muted">Sworn statement · epoch {e.index}</span>
        <Pill tone={e.state === "executed" ? "ok" : "muted"}>
          <span className="size-1.5 rounded-full bg-current" />
          {status}
        </Pill>
      </div>
      <dl>
        <Row
          k="Prompt"
          v={
            <>
              SOL {usd(e.priceCents / 100)} · vault {e.solPct}% SOL · NAV {usd(e.navUsd, 0)}
            </>
          }
          note="built on-chain"
        />
        <Row
          k="Model"
          v={
            <span className="flex flex-wrap items-baseline gap-x-2">
              Llama 4 Maverick
              <span className="font-mono text-xs text-muted">
                {MODEL_COMMITMENT.slice(0, 8)}…{MODEL_COMMITMENT.slice(-6)}
              </span>
            </span>
          }
          note="committed weights"
        />
        <Row k="Answer" v={<span className="text-seal-soft">{decisionLabel(e.decision)}</span>} />
        <Row
          k="Proof"
          v={e.state === "snapshotted" ? "Proving…" : "FlashProve · exact match · challenge window passed"}
          note="simulated on devnet"
        />
        <Row k="Trade" v={trade ?? <span className="text-muted">No trade needed</span>} />
      </dl>
      <div className="mt-4 flex items-center justify-between border-t border-line pt-4">
        <span className="label text-faint">
          <Ago ts={e.publishTime} />
        </span>
        <a href={explorer(e.address)} target="_blank" rel="noreferrer" className="label text-muted hover:text-seal">
          View on Solana ↗
        </a>
      </div>
    </div>
  );
}

/** The newest finished epoch, or a placeholder when devnet can't be reached. */
export async function LatestStatement() {
  const v = await getVault();
  const e = v?.epochs.find((x) => x.state === "executed" || x.state === "voided") ?? v?.epochs[0];
  if (!e)
    return (
      <div className="rounded-2xl border border-line-strong bg-raised/80 p-7 text-sm text-muted">
        The live vault is unreachable right now. <Link href="/vault" className="text-seal">Try the vault page</Link>.
      </div>
    );
  return <StatementCard e={e} />;
}

export function StatementSkeleton() {
  return <div className="h-[380px] animate-pulse rounded-2xl border border-line-strong bg-raised/60" />;
}
