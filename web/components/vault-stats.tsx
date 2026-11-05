import { getVault, usd, decisionLabel } from "@/lib/chain";
import { NextEpoch } from "./time";

/** Light-section summary of the live vault (used on the landing page). */
export async function VaultStats() {
  const v = await getVault();
  if (!v) return <div className="rounded-2xl border border-ink/10 p-8 text-ink-muted">The devnet vault is unreachable right now.</div>;
  const price = v.lastPriceCents / 100;
  const nav = v.usdc + v.sol * price;
  const solPct = nav > 0 ? Math.round(((v.sol * price) / nav) * 100) : 0;
  const executed = v.epochs.filter((e) => e.state === "executed").length;
  const last = v.epochs[0];
  const cells = [
    { k: "Net asset value", v: usd(nav) },
    { k: "In SOL", v: `${solPct}%` },
    { k: "Epochs run", v: String(v.epochs.length) },
    { k: "Executed", v: String(executed) },
  ];
  return (
    <div className="rounded-2xl border border-ink/10 bg-white/50 p-6 sm:p-8">
      <div className="flex items-center justify-between">
        <span className="label text-ink-muted">Vault 2 · Solana devnet</span>
        <span className="label flex items-center gap-2 text-ink">
          <span className="pulse-dot size-1.5 rounded-full bg-seal" /> Live
        </span>
      </div>
      <div className="mt-6 grid grid-cols-2 gap-px overflow-hidden rounded-xl border border-ink/10 bg-ink/10">
        {cells.map((c) => (
          <div key={c.k} className="bg-paper p-5">
            <div className="label !text-[10px] text-ink-muted">{c.k}</div>
            <div className="mt-2 text-3xl font-medium tracking-tight sm:text-4xl">{c.v}</div>
          </div>
        ))}
      </div>
      {/* allocation bar */}
      <div className="mt-6">
        <div className="flex h-2.5 overflow-hidden rounded-full bg-ink/10">
          <div className="bg-seal" style={{ width: `${solPct}%` }} />
        </div>
        <div className="label mt-2 flex justify-between !text-[10px] text-ink-muted">
          <span>SOL {v.sol.toFixed(3)}</span>
          <span>USDC {v.usdc.toFixed(2)}</span>
        </div>
      </div>
      <div className="mt-6 grid gap-3 border-t border-ink/10 pt-5 text-sm sm:grid-cols-2">
        <div>
          <div className="label !text-[10px] text-ink-muted">Last answer</div>
          <div className="mt-1 font-medium">{last ? `Epoch ${last.index}: ${decisionLabel(last.decision)}` : "None yet"}</div>
        </div>
        <div>
          <div className="label !text-[10px] text-ink-muted">Next epoch in</div>
          <div className="mt-1 font-mono font-medium">
            <NextEpoch genesisTs={v.genesisTs} epochSecs={v.epochSecs} />
          </div>
        </div>
      </div>
    </div>
  );
}

export function VaultStatsSkeleton() {
  return <div className="h-[440px] animate-pulse rounded-2xl border border-ink/10 bg-white/40" />;
}
