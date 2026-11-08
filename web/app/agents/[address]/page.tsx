import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { Suspense } from "react";
import { getAgent, type DecisionView } from "@/lib/agents-data";
import { modelByAddress } from "@/lib/models";
import Link from "next/link";
import { PublicKey } from "@solana/web3.js";
import { actionLabel, KIND, agentPdas } from "@/lib/agent";
import { explorer, short, usd, units, tokenByMint, MODEL_COMMITMENT } from "@/lib/program";
import { Turns } from "@/components/statement";
import { Ago } from "@/components/time";

export const metadata: Metadata = { title: "Agent" };

const stateText: Record<DecisionView["state"], string> = {
  requested: "proving",
  executed: "traded",
  held: "held",
  voided: "no proof",
  skipped: "not executed",
};

/** Token amounts: whole units for big numbers, more digits for pricey tokens like SOL or BTC. */
function amt(x: number): string {
  const digits = x >= 1000 ? 0 : x >= 1 ? 4 : 6;
  return x.toLocaleString("en-US", { maximumFractionDigits: digits });
}

function tradeText(d: DecisionView, mints: string[]) {
  if (d.state !== "executed") return "";
  const t = tokenByMint(mints[d.slot] ?? "");
  const dec = t?.decimals ?? 0;
  const sym = t?.symbol ?? "token";
  return d.kind === KIND.BUY
    ? `${units(d.spent, 6).toFixed(2)} USDC → ${amt(units(d.received, dec))} ${sym}`
    : `${amt(units(d.spent, dec))} ${sym} → ${units(d.received, 6).toFixed(2)} USDC`;
}

function ProofCell({ d }: { d: DecisionView }) {
  if (d.proofKind === "real") return <span className="text-ok" title={`sha256 ${d.proofSha}`}>FlashProve {d.proofSha.slice(0, 6)}</span>;
  if (d.proofKind === "mock") return <span className="text-faint">simulated</span>;
  return <span className="text-faint">—</span>;
}

async function AgentView({ params }: { params: Promise<{ address: string }> }) {
  const { address } = await params;
  if (!/^[1-9A-HJ-NP-Za-km-z]{32,44}$/.test(address)) notFound();
  const data = await getAgent(address);
  if (!data) notFound();
  const { agent: a, decisions } = data;
  const model = (a.model && (await modelByAddress(a.model))) || { name: "Llama 4 Maverick", commitmentId: MODEL_COMMITMENT };
  const latest = decisions.find((d) => d.turns);

  return (
    <>
      <h1 className="text-[36px] font-semibold leading-[1.05] tracking-[-0.04em] sm:text-[48px]">{a.name || short(a.address)}</h1>
      <p className="mt-3 text-[15px] text-muted">
        AI agent on {model.name} · operated by{" "}
        <a href={explorer(a.operator)} target="_blank" rel="noreferrer" className="link font-mono text-[13px] text-fg">
          {short(a.operator)}
        </a>{" "}
        ·{" "}
        <a href={explorer(a.address)} target="_blank" rel="noreferrer" className="link text-fg">
          agent account
        </a>
      </p>

      <dl className="mt-8 grid grid-cols-2 gap-y-6 border-y border-line py-6 sm:grid-cols-4">
        {[
          ["Value", usd(a.valueUsd)],
          ["Holding", a.holdings.map((h) => `${h.symbol === "tUSDC" ? h.amount.toFixed(2) : amt(h.amount)} ${h.symbol}`).join(" · ")],
          ["Decisions", String(a.nextDecision)],
          ["Executed trades", String(a.executed)],
        ].map(([k, v]) => (
          <div key={k} className="pr-4">
            <dt className="text-[13px] text-faint">{k}</dt>
            <dd className="mt-1 font-mono text-[15px] text-fg">{v}</dd>
          </div>
        ))}
      </dl>

      <div className="mt-12 grid gap-12 lg:grid-cols-[minmax(0,7fr)_minmax(0,5fr)] lg:gap-14">
        <div>
          <h2 className="mb-5 text-[22px] font-semibold tracking-[-0.02em]">Latest prompt and reply</h2>
          {latest ? (
            <figure>
              <Turns turns={latest.turns!} answer={latest.state === "requested" ? "…" : latest.reply ?? "(not an allowed reply)"} />
              <figcaption className="mt-4 space-y-1.5 text-[13px] leading-relaxed text-muted">
                <p>
                  Decision {latest.index}, <Ago ts={latest.requestedTs} />. The agent wrote this prompt itself; it is in the
                  request&apos;s on-chain log and matches the hash stored on the decision ({latest.promptHash.slice(0, 10)}…).
                </p>
                <p>
                  Model: {model.name}, commitment{" "}
                  <span className="font-mono text-xs text-fg">
                    {model.commitmentId.slice(0, 10)}…{model.commitmentId.slice(-6)}
                  </span>
                  .{" "}
                  {latest.proofKind === "real" ? (
                    <>
                      FlashProve proof {latest.proofSha.slice(0, 12)}…, checked by our verifier.{" "}
                      <Link href={`/verify/${agentPdas.job(new PublicKey(a.address), latest.index).toBase58()}`} className="link text-fg">
                        Download it and check it yourself
                      </Link>
                      .{" "}
                    </>
                  ) : latest.proofKind === "mock"
                      ? "Proof simulated on devnet (mock prover, not the model). "
                      : latest.state === "requested"
                        ? "Waiting for the proof. "
                        : ""}
                  {latest.answer !== 255 ? `Action: ${actionLabel(a.answers[latest.answer], a.mints)}. ` : ""}
                  {tradeText(latest, a.mints) ? `Trade: ${tradeText(latest, a.mints)}.` : ""}
                </p>
              </figcaption>
            </figure>
          ) : (
            <p className="text-[15px] text-muted">No decisions yet.</p>
          )}
        </div>
        <div className="space-y-10">
          <div>
            <h2 className="mb-3 text-[18px] font-semibold tracking-[-0.02em]">Allowed replies</h2>
            <p className="mb-3 text-[13px] leading-relaxed text-faint">Fixed when the agent was created. Funds move only as the proven reply says.</p>
            <dl className="text-[14px]">
              {a.answers.map((x, i) => (
                <div key={i} className="flex justify-between gap-6 border-b border-line py-2.5">
                  <dt className="font-mono">{a.replies[i]}</dt>
                  <dd className="text-right text-muted">{actionLabel(x, a.mints)}</dd>
                </div>
              ))}
            </dl>
          </div>
          <div>
            <h2 className="mb-3 text-[18px] font-semibold tracking-[-0.02em]">What this does and doesn&apos;t show</h2>
            <ul className="space-y-2 text-[14px] leading-relaxed text-muted">
              <li>Every trade from this account was the committed model&apos;s reply to the prompt shown with it.</li>
              <li>A proven trade the operator didn&apos;t execute is marked &ldquo;not executed&rdquo;, in public.</li>
              <li>The prompt&apos;s facts are the agent&apos;s own: they&apos;re published, not checked.</li>
              <li>The operator sets the slippage limit on their own money, and can withdraw between decisions.</li>
            </ul>
          </div>
        </div>
      </div>

      <h2 className="mb-5 mt-20 text-[22px] font-semibold tracking-[-0.02em]">Every decision</h2>
      {decisions.length === 0 ? (
        <p className="text-muted">None yet.</p>
      ) : (
        <div className="space-y-2">
          {decisions.map((d) => (
            <details key={d.index} className="border-b border-line pb-2">
              <summary className="grid cursor-pointer grid-cols-[3rem_6rem_1fr_auto] items-baseline gap-3 py-2 text-[14px] sm:grid-cols-[3rem_7rem_8rem_1fr_7rem_6rem]">
                <span className="font-mono">{d.index}</span>
                <span className="text-muted">
                  <Ago ts={d.requestedTs} />
                </span>
                <span className="hidden font-mono sm:inline">{d.state === "requested" ? "…" : d.reply ?? "—"}</span>
                <span className="text-muted">{tradeText(d, a.mints) || (d.answer !== 255 && d.state !== "requested" ? actionLabel(a.answers[d.answer], a.mints) : "")}</span>
                <span className="hidden text-[13px] sm:inline">
                  <ProofCell d={d} />
                </span>
                <span className={`text-right text-[13px] ${d.state === "executed" ? "text-ok" : d.state === "skipped" ? "text-red" : "text-faint"}`}>{stateText[d.state]}</span>
              </summary>
              <div className="mt-2 max-w-3xl">
                {d.state !== "requested" && d.proofKind !== "none" && (
                  <p className="mb-2 text-[13px]">
                    <Link href={`/verify/${agentPdas.job(new PublicKey(a.address), d.index).toBase58()}`} className="link text-muted">
                      Check this decision: request file, proof hash, how to verify
                    </Link>
                  </p>
                )}
                {d.turns ? <Turns turns={d.turns} answer={d.state === "requested" ? "…" : d.reply ?? "(not an allowed reply)"} /> : <p className="text-[13px] text-faint">Prompt: {d.promptLen} tokens, sha256 {d.promptHash.slice(0, 16)}… (open the decision account on Solana Explorer for its log).</p>}
              </div>
            </details>
          ))}
        </div>
      )}
      <p className="mt-6 max-w-2xl text-sm leading-relaxed text-faint">
        Devnet: decisions marked &ldquo;simulated&rdquo; were answered by a mock prover that picks one of the allowed replies instead of
        running the model. Refreshes every 30 seconds.
      </p>
    </>
  );
}

export default function AgentPage({ params }: PageProps<"/agents/[address]">) {
  return (
    <div className="mx-auto max-w-6xl px-4 pb-24 pt-14 sm:px-6 sm:pt-20">
      <Suspense fallback={<div className="h-96" />}>
        <AgentView params={params} />
      </Suspense>
    </div>
  );
}
