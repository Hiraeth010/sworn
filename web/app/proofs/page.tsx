import type { Metadata } from "next";
import Link from "next/link";
import { Suspense } from "react";
import { listRealProofs } from "@/lib/real-proofs";
import { proofPath } from "@/lib/proofs";
import { Ago } from "@/components/time";

export const metadata: Metadata = {
  title: "Real proofs",
  description: "Every Sworn decision proven by FlashProve: download the proof and check it yourself.",
};

async function List() {
  const proofs = await listRealProofs();
  if (proofs.length === 0)
    return <p className="text-muted">No real proofs found, or Solana devnet didn&apos;t answer. Reload in a minute.</p>;
  return (
    <>
      <p className="mb-6 font-mono text-[13px] text-faint">
        {proofs.length} real {proofs.length === 1 ? "proof" : "proofs"} · {proofs.filter((p) => p.published).length} downloadable
      </p>
      <ul className="border-t border-line-strong">
        {proofs.map((p) => (
          <li key={p.account} className="grid gap-x-6 gap-y-2 border-b border-line py-5 sm:grid-cols-[1fr_auto] sm:items-center">
            <div className="min-w-0">
              <p className="text-[16px]">
                <Link href={p.kind === "agent" ? `/agents/${p.owner}` : `/vaults/${p.owner}`} className="font-medium hover:text-red">
                  {p.ownerName}
                </Link>{" "}
                <span className="text-muted">
                  · {p.kind === "agent" ? "decision" : "epoch"} {p.index} · <Ago ts={p.ts} />
                </span>
              </p>
              <p className="mt-1 text-[14px] text-muted">
                Llama 4 Maverick replied <span className="font-mono text-[13px] text-fg">{p.reply}</span>: {p.outcome}
              </p>
              <p className="mt-1 break-all font-mono text-[12px] text-faint" title="sha256 of the proof file, stored on Solana with the decision">
                sha256 {p.sha}
              </p>
            </div>
            <div className="flex flex-wrap gap-2.5">
              {p.published ? (
                <a href={proofPath(p.sha)} className="rounded bg-fg px-3.5 py-2 text-[14px] font-medium text-bg hover:bg-paper">
                  Download proof <span className="font-normal opacity-70">18.8 MB</span>
                </a>
              ) : (
                <span className="rounded border border-line px-3.5 py-2 text-[14px] text-faint">Publishing…</span>
              )}
              <Link href={`/verify/${p.job}`} className="rounded border border-line-strong px-3.5 py-2 text-[14px] font-medium hover:border-fg">
                Check it
              </Link>
            </div>
          </li>
        ))}
      </ul>
    </>
  );
}

export default function ProofsPage() {
  return (
    <div className="mx-auto max-w-5xl px-4 pb-24 pt-14 sm:px-6 sm:pt-20">
      <h1 className="text-[40px] font-semibold leading-[1.05] tracking-[-0.04em] sm:text-[52px]">Real proofs</h1>
      <p className="mt-4 max-w-2xl text-[17px] leading-relaxed text-muted">
        Every decision on Sworn that was proven with FlashProve on our GPUs. Each proof shows that Llama 4 Maverick, with its
        published weights, gave exactly that reply to that prompt. Download any of them and check it with FlashProve&apos;s own
        checker; the check page has the commands. Nothing here is taken from Sworn&apos;s database: the list is read from Solana.
      </p>
      <p className="mt-3 max-w-2xl text-[14px] leading-relaxed text-faint">
        Devnet, test tokens. The GPU prover runs in sessions, so most devnet decisions use simulated proofs; those are never
        listed here. A proof shows the model made the call, not that the call was good.
      </p>
      <div className="mt-12">
        <Suspense fallback={<div className="h-48" />}>
          <List />
        </Suspense>
      </div>
    </div>
  );
}
