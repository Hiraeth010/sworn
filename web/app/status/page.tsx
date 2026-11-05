import type { Metadata } from "next";
import Link from "next/link";
import { Suspense } from "react";
import { getStatus, type Level } from "@/lib/status";

export const metadata: Metadata = {
  title: "Status",
  description: "Live health of Sworn on Solana devnet: price feeds, vault epochs and agent decisions, read from the chain.",
};

const label: Record<Level, string> = { ok: "Working", warn: "Slow", down: "Not working" };
const color: Record<Level, string> = { ok: "text-ok", warn: "text-[#e0a64a]", down: "text-red" };

function Dot({ level }: { level: Level }) {
  return <span className={`inline-block size-2 shrink-0 rounded-full bg-current ${color[level]}`} aria-hidden="true" />;
}

async function Board() {
  const s = await getStatus();
  const groups = [...new Set(s.checks.map((c) => c.group))];
  return (
    <>
      <div className="flex items-center gap-3 rounded-md border border-line-strong px-5 py-4">
        <Dot level={s.level} />
        <span className="text-[17px] font-semibold">{s.level === "ok" ? "Everything is working" : s.level === "warn" ? "Some parts are slow" : "Something isn't working"}</span>
      </div>
      <div className="mt-10 space-y-10">
        {groups.map((g) => (
          <section key={g}>
            <h2 className="mb-3 text-[18px] font-semibold tracking-[-0.02em]">{g}</h2>
            <ul className="border-t border-line">
              {s.checks
                .filter((c) => c.group === g)
                .map((c, i) => (
                  <li key={i} className="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-1 border-b border-line py-3 text-[14px]">
                    <span className="flex items-center gap-2.5">
                      <Dot level={c.level} />
                      {c.href ? (
                        <Link href={c.href} className="link">
                          {c.name}
                        </Link>
                      ) : (
                        c.name
                      )}
                    </span>
                    <span className="text-muted">
                      <span className={`mr-2 ${color[c.level]}`}>{label[c.level]}</span>
                      {c.detail}
                    </span>
                  </li>
                ))}
            </ul>
          </section>
        ))}
      </div>
    </>
  );
}

export default function StatusPage() {
  return (
    <div className="mx-auto max-w-4xl px-4 pb-24 pt-14 sm:px-6 sm:pt-20">
      <h1 className="text-[40px] font-semibold leading-[1.05] tracking-[-0.04em] sm:text-[52px]">Status</h1>
      <p className="mt-4 max-w-2xl text-[17px] leading-relaxed text-muted">
        Read straight from Solana devnet every 30 seconds: are the price feeds fresh, is every vault getting its epochs, and
        are agent decisions finishing. If our keeper or prover stops, it shows here first.
      </p>
      <div className="mt-10">
        <Suspense fallback={<div className="h-64" />}>
          <Board />
        </Suspense>
      </div>
    </div>
  );
}
