import type { ReactNode } from "react";
import { getVault, tradeLabel, MODEL_COMMITMENT, explorer, type Epoch } from "@/lib/chain";
import { Ago } from "./time";

/** A value the program wrote into the prompt itself. */
function Slot({ children }: { children: ReactNode }) {
  return <span className="text-red underline decoration-red/40 decoration-dotted underline-offset-4">{children}</span>;
}

function Role({ children }: { children: ReactNode }) {
  return <div className="mb-1 mt-5 text-[11px] uppercase tracking-[0.12em] text-ink-muted first:mt-0">{children}</div>;
}

const fixed2 = (cents: number) => (cents / 100).toFixed(2);

/** The exact prompt the vault sent the model for one epoch, the answer, and what backs it. */
export function PromptSheet({ e }: { e: Epoch }) {
  const answer = e.decision.kind === "hold" ? "—" : String(e.decision.target);
  const trade = tradeLabel(e);
  const proven = e.state === "executed" || e.state === "voided" || e.state === "settled";
  return (
    <figure>
      <div className="rounded-md bg-paper p-5 font-mono text-[12.5px] leading-[1.7] text-ink shadow-[0_30px_60px_-30px_rgb(0_0_0/0.8)] sm:p-7 sm:text-[13px]">
        <Role>system</Role>
        <p>
          You are the portfolio manager of an on-chain SOL/USDC vault. You always answer with a single number and nothing
          else.
        </p>
        <Role>user</Role>
        <p>Decide the vault&apos;s target SOL allocation for the next 24 hours.</p>
        <p className="mt-3">
          Snapshot (epoch <Slot>{e.index}</Slot>):
        </p>
        <ul>
          <li>
            - SOL price now: $<Slot>{fixed2(e.priceCents)}</Slot>
          </li>
          <li>
            - SOL price 24 hours ago: $<Slot>{fixed2(e.prevPriceCents)}</Slot>
          </li>
          <li>
            - Current allocation: <Slot>{e.solPct}</Slot>% SOL / <Slot>{100 - Math.min(100, e.solPct)}</Slot>% USDC
          </li>
          <li>
            - Vault value: $<Slot>{e.navUsd}</Slot>
          </li>
        </ul>
        <p className="mt-3">Rules:</p>
        <ul>
          <li>- Choose the target SOL allocation from exactly these options: 0, 20, 40, 60, 80, 100.</li>
          <li>- Reply with only the number. No % sign, no words, no punctuation, no explanation.</li>
        </ul>
        <Role>assistant</Role>
        <p className="text-[22px] font-medium leading-none">{proven ? answer : "…"}</p>
      </div>
      <figcaption className="mt-4 space-y-1.5 text-[13px] leading-relaxed text-muted">
        <p>
          Epoch {e.index}, <Ago ts={e.publishTime} />. <span className="text-red">Red</span> values were written into the
          prompt by the program, from the Pyth price and the vault&apos;s balances.
        </p>
        <p>
          Model: Llama 4 Maverick, weights commitment{" "}
          <span className="font-mono text-xs text-fg">
            {MODEL_COMMITMENT.slice(0, 10)}…{MODEL_COMMITMENT.slice(-6)}
          </span>
          .{" "}
          {proven
            ? "Proof accepted after a 3-minute challenge window (simulated on devnet)."
            : "Waiting for the proof."}{" "}
          {trade ? `Trade: ${trade}.` : e.state === "executed" ? "Already at target, no trade." : ""}{" "}
          <a href={explorer(e.address)} target="_blank" rel="noreferrer" className="link text-fg">
            Epoch account
          </a>
        </p>
      </figcaption>
    </figure>
  );
}

/** The newest finished epoch, or a note when devnet can't be reached. */
export async function LatestPrompt() {
  const v = await getVault();
  const e = v?.epochs.find((x) => x.state === "executed" || x.state === "voided") ?? v?.epochs[0];
  if (!e) return <p className="text-sm text-muted">Couldn&apos;t reach Solana devnet just now. Reload in a minute.</p>;
  return <PromptSheet e={e} />;
}

export function PromptSkeleton() {
  return <div className="h-[560px] rounded-md bg-paper/10" />;
}
