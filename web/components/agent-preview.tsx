import Link from "next/link";
import { getAgent } from "@/lib/agents-data";
import { modelByAddress } from "@/lib/models";
import { PublicKey } from "@solana/web3.js";
import { KIND, agentPdas } from "@/lib/agent";
import { DEMO_AGENT, MODEL_COMMITMENT, explorer, tokenByMint, units } from "@/lib/program";
import { Turns } from "./statement";
import { Ago } from "./time";
import styles from "@/app/home.module.css";

const STATE: Record<string, string> = { requested: "proving", executed: "traded", held: "held", voided: "no proof", skipped: "not executed" };

function amount(x: number) {
  return x.toLocaleString("en-US", { maximumFractionDigits: x >= 1000 ? 0 : x >= 1 ? 4 : 6 });
}

export function AgentPreviewSkeleton() {
  return (
    <div className={`${styles.console} ${styles.consoleEmpty}`} role="status">
      <span className={styles.statusLight} />
      <h3>Reading a live agent…</h3>
      <p>Fetching its latest decision from Solana devnet.</p>
    </div>
  );
}

/** A live agent's latest finished decision: the prompt it wrote, the proven reply, and the trade. */
export async function AgentPreview() {
  const data = await getAgent(DEMO_AGENT);
  // Feature the latest decision with a real FlashProve proof; fall back to the latest finished one.
  const d =
    data?.decisions.find((x) => x.proofKind === "real" && x.state !== "requested" && x.turns) ??
    data?.decisions.find((x) => x.state !== "requested" && x.turns) ??
    data?.decisions.find((x) => x.turns);
  if (!data || !d) {
    return (
      <div className={`${styles.console} ${styles.consoleEmpty}`}>
        <span className={styles.micro}>SOLANA DEVNET</span>
        <h3>The latest decision is unavailable.</h3>
        <p>We couldn’t load the demo agent right now. You can still browse the agents or check the network status.</p>
        <Link href="/agents" className={styles.secondaryButton}>
          See live agents <span aria-hidden="true">↗</span>
        </Link>
        <Link href="/status" className={styles.textLink}>
          Check status →
        </Link>
      </div>
    );
  }
  const a = data.agent;
  const model = (a.model && (await modelByAddress(a.model))) || { name: "Llama 4 Maverick", commitmentId: MODEL_COMMITMENT };
  const token = tokenByMint(a.mints[0] ?? "");
  const sym = token?.symbol ?? "token";
  const tokenUsd = a.holdings.filter((h) => h.symbol !== "tUSDC").reduce((s, h) => s + h.usd, 0);
  const tokenPct = a.valueUsd > 0 ? Math.round((tokenUsd / a.valueUsd) * 100) : 0;
  const proving = d.state === "requested";
  const proofLabel = proving ? "Awaiting proof" : d.proofKind === "real" ? "Real proof recorded" : d.proofKind === "mock" ? "Simulated proof" : "No proof recorded";
  const tsym = tokenByMint(a.mints[d.slot] ?? "")?.symbol ?? sym;
  const dec = tokenByMint(a.mints[d.slot] ?? "")?.decimals ?? 0;
  const trade =
    d.state === "executed"
      ? d.kind === KIND.BUY
        ? `${units(d.spent, 6).toFixed(2)} USDC → ${amount(units(d.received, dec))} ${tsym}`
        : `${amount(units(d.spent, dec))} ${tsym} → ${units(d.received, 6).toFixed(2)} USDC`
      : d.state === "held"
        ? "Held · no trade"
        : d.state === "skipped"
          ? "Proven trade not executed (shown publicly)"
          : d.state === "voided"
            ? "No final proof · no trade"
            : "Execution pending";
  const ans = d.answer !== 255 ? a.answers[d.answer] : undefined;
  const action = !ans || ans.kind === KIND.HOLD ? "no trade" : ans.kind === KIND.BUY ? `${ans.pct}% of USDC` : `${ans.pct}% of ${tsym}`;

  return (
    <div className={styles.console}>
      <div className={styles.consoleTop}>
        <span>
          <i />
          <i />
          <i />
        </span>
        <p>SWORN / AGENT RECORD</p>
        <span className={styles.consoleNetwork}>DEVNET</span>
      </div>
      <div className={styles.consoleHeading}>
        <div>
          <p className={styles.micro}>LIVE AGENT</p>
          <h3>{a.name}</h3>
        </div>
        <div className={styles.epochLabel}>
          DECISION {d.index}
          <span>
            Requested <Ago ts={d.requestedTs} />
          </span>
        </div>
      </div>
      <div className={styles.consoleGrid}>
        <div className={styles.decisionPanel}>
          <p className={styles.micro}>PROVEN REPLY</p>
          <div className={styles.allocationRing} style={{ background: `conic-gradient(from -90deg, #a7b7f4 ${Math.min(100, Math.max(0, tokenPct))}%, #25333e 0)` }}>
            <div>
              <strong>{proving ? "…" : (d.reply ?? "—")}</strong>
              <span>{action}</span>
            </div>
          </div>
          <div className={styles.allocationKey}>
            <span>
              <i /> {sym} {tokenPct}%
            </span>
            <span>
              <i /> USDC {100 - tokenPct}%
            </span>
          </div>
        </div>
        <div className={styles.recordPanel}>
          <p className={styles.micro}>DECISION RECORD</p>
          <dl>
            <div>
              <dt>Prompt</dt>
              <dd>Written by the agent</dd>
            </div>
            <div>
              <dt>Model</dt>
              <dd>{model.name}</dd>
            </div>
            <div>
              <dt>Proof status</dt>
              <dd className={d.proofKind === "real" ? styles.realProof : styles.simulatedProof}>{proofLabel}</dd>
            </div>
            <div>
              <dt>Decision</dt>
              <dd className={styles.stateValue}>{STATE[d.state] ?? d.state}</dd>
            </div>
          </dl>
          <div className={styles.execution}>
            <span className={styles.micro}>EXECUTION</span>
            <p>{trade}</p>
          </div>
        </div>
        <div className={styles.commitmentPanel}>
          <p className={styles.micro}>PINNED MODEL WEIGHTS</p>
          <div className={styles.fingerprint} aria-hidden="true">
            {Array.from({ length: 72 }, (_, i) => (
              <i key={i} style={{ opacity: 0.12 + parseInt(model.commitmentId[i % model.commitmentId.length], 16) / 18 }} />
            ))}
          </div>
          <code>
            {model.commitmentId.slice(0, 16)}
            <br />…{model.commitmentId.slice(-16)}
          </code>
          <p>The agent’s funds move only on a reply from these weights.</p>
          <a href={explorer(d.address)} target="_blank" rel="noreferrer" className={styles.textLink}>
            Decision on Solana <span aria-hidden="true">↗</span>
          </a>
        </div>
      </div>
      <div className={styles.consoleNotice}>
        <span aria-hidden="true">↳</span>
        <p>
          {d.proofKind === "mock"
            ? "This decision was answered by a mock prover, not the model. The proof is simulated; all balances are test tokens."
            : d.proofKind === "real"
              ? "This decision records a real FlashProve proof, made on our GPUs. All balances are test tokens on Solana devnet. A proof shows the model made the call, not that the call was good. "
              : "All balances are test tokens on Solana devnet. A decision is only model-proven when a real proof is recorded."}
          {d.proofKind === "real" && (
            <>
              <Link href={`/verify/${agentPdas.job(new PublicKey(a.address), d.index).toBase58()}`} className={styles.textLink}>
                Download the proof and check it yourself →
              </Link>{" "}
              <Link href="/proofs" className={styles.textLink}>
                All real proofs →
              </Link>
            </>
          )}
        </p>
      </div>
      <details className={styles.promptDisclosure}>
        <summary>
          Inspect the prompt the agent wrote and the reply <span aria-hidden="true">+</span>
        </summary>
        <div className={styles.promptContent}>
          <Turns turns={d.turns!} answer={proving ? "…" : (d.reply ?? "(not an allowed reply)")} />
        </div>
      </details>
    </div>
  );
}
