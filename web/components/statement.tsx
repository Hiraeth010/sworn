import type { ReactNode } from "react";
import { explorer, MODEL_COMMITMENT, units, fmtPrice, promptPriceUsd } from "@/lib/program";
import type { PromptView, VaultSummary } from "@/lib/vaults";
import { Ago } from "./time";

function Slot({ children, name }: { children: ReactNode; name?: string }) {
  return (
    <span title={name ? `{${name}}` : undefined} className="text-red underline decoration-red/40 decoration-dotted underline-offset-4">
      {children}
    </span>
  );
}

export function Turns({ turns, answer }: { turns: PromptView["turns"]; answer?: string | null }) {
  return (
    <div className="rounded-md bg-paper p-5 font-mono text-[12.5px] leading-[1.7] text-ink shadow-[0_30px_60px_-30px_rgb(0_0_0/0.8)] sm:p-7 sm:text-[13px]">
      {turns.map((t, i) => (
        <div key={i} className={i ? "mt-5" : ""}>
          <div className="mb-1 text-[11px] uppercase tracking-[0.12em] text-ink-muted">{t.role}</div>
          <p className="whitespace-pre-wrap break-words">
            {t.parts.map((p, j) =>
              p.slot ? (
                <Slot key={j} name={p.slot}>
                  {p.text}
                </Slot>
              ) : (
                <span key={j}>{p.text}</span>
              ),
            )}
          </p>
        </div>
      ))}
      {answer !== undefined && (
        <div className="mt-5">
          <div className="mb-1 text-[11px] uppercase tracking-[0.12em] text-ink-muted">assistant</div>
          <p className="text-[22px] font-medium leading-none">{answer ?? "—"}</p>
        </div>
      )}
    </div>
  );
}

/** The exact prompt a vault sent the model for one epoch, the answer, and what backs it. */
export function PromptSheet({ view, vault, model }: { view: PromptView; vault: VaultSummary; model?: { name: string; commitmentId: string } | null }) {
  const m = model ?? { name: "Llama 4 Maverick", commitmentId: MODEL_COMMITMENT };
  const e = view.epoch;
  const proven = e.state !== "proving";
  const trade =
    e.state === "executed" && e.spent > 0n
      ? e.targetPct > e.basePct
        ? `${units(e.spent, 6).toFixed(2)} USDC → ${units(e.received, vault.baseDecimals).toPrecision(4)} ${vault.symbol}`
        : `${units(e.spent, vault.baseDecimals).toPrecision(4)} ${vault.symbol} → ${units(e.received, 6).toFixed(2)} USDC`
      : null;
  return (
    <figure>
      <Turns turns={view.turns} answer={proven ? view.answer : "…"} />
      <figcaption className="mt-4 space-y-1.5 text-[13px] leading-relaxed text-muted">
        <p>
          Epoch {e.index}, <Ago ts={e.publishTime} />. <span className="text-red">Red</span> values were written into the
          prompt by the program, from the Pyth price ({fmtPrice(promptPriceUsd(e.price, vault.priceDecimals))}) and the
          vault&apos;s balances.
        </p>
        <p>
          Model: {m.name}, weights commitment{" "}
          <span className="font-mono text-xs text-fg">
            {m.commitmentId.slice(0, 10)}…{m.commitmentId.slice(-6)}
          </span>
          . {!proven
            ? "Waiting for the proof. "
            : e.proofKind === "real"
              ? `FlashProve proof ${e.proofSha.slice(0, 12)}…, checked by our verifier and accepted after the challenge window. `
              : e.proofKind === "mock"
                ? "Proof simulated on devnet (mock prover, not the model). "
                : view.answer === null
                  ? "No final proof, so the vault held. "
                  : ""}
          {proven && view.answer === null && e.proofKind !== "none" ? "The reply wasn't an allowed answer, so the vault held. " : ""}
          {trade ? `Trade: ${trade}. ` : e.state === "executed" ? "Already at target, no trade. " : ""}
          <a href={explorer(e.address)} target="_blank" rel="noreferrer" className="link text-fg">
            Epoch account
          </a>
        </p>
      </figcaption>
    </figure>
  );
}

export function PromptSkeleton() {
  return <div className="h-[560px] rounded-md bg-paper/10" />;
}
