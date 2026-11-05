import Link from "next/link";
import { getVault } from "@/lib/vaults";
import { FLAGSHIP, HOLD, MODEL_COMMITMENT, explorer, units, fmtPrice, promptPriceUsd } from "@/lib/program";
import { PromptSheet } from "./statement";
import { Ago } from "./time";
import styles from "@/app/home.module.css";

export function VaultPreviewSkeleton() {
  return <div className={`${styles.console} ${styles.consoleEmpty}`} role="status"><span className={styles.statusLight} /><h3>Reading the flagship vault…</h3><p>Fetching the latest epoch from Solana devnet.</p></div>;
}
export async function VaultPreview() {
  const data = await getVault(FLAGSHIP);
  const firstEpochPending = data !== null && data.epochs.length === 0;
  if (!data || !data.latest) return <div className={`${styles.console} ${styles.consoleEmpty}`}><span className={styles.micro}>SOLANA DEVNET</span><h3>{firstEpochPending ? "The first decision is on its way." : "The latest decision record is unavailable."}</h3><p>{firstEpochPending ? "The prompt and allocation will appear after an epoch is recorded." : "We couldn’t load the latest decision details. You can still explore the vaults or check the network status."}</p><Link href="/vaults" className={styles.secondaryButton}>Explore vaults <span aria-hidden="true">↗</span></Link><Link href="/status" className={styles.textLink}>Check status →</Link></div>;
  const { vault, latest } = data;
  const epoch = latest.epoch;
  const pending = epoch.state === "proving";
  const hasTarget = !pending && epoch.targetPct !== HOLD && latest.answer !== null;
  const target = hasTarget ? epoch.targetPct : epoch.basePct;
  const proofLabel = pending ? "Awaiting proof" : epoch.proofKind === "real" ? "Real proof recorded" : epoch.proofKind === "mock" ? "Simulated proof" : "No proof recorded";
  const trade = epoch.state === "executed" && epoch.spent > 0n
    ? epoch.targetPct > epoch.basePct
      ? `${units(epoch.spent, 6).toFixed(2)} USDC → ${units(epoch.received, vault.baseDecimals).toPrecision(4)} ${vault.symbol}`
      : `${units(epoch.spent, vault.baseDecimals).toPrecision(4)} ${vault.symbol} → ${units(epoch.received, 6).toFixed(2)} USDC`
    : epoch.state === "executed" ? "No swap needed" : epoch.state === "voided" ? "Epoch voided · no trade" : "Execution pending";
  return (
    <div className={styles.console}>
      <div className={styles.consoleTop}><span><i /><i /><i /></span><p>SWORN / VAULT EXPLORER</p><span className={styles.consoleNetwork}>DEVNET</span></div>
      <div className={styles.consoleHeading}><div><p className={styles.micro}>FLAGSHIP VAULT</p><h3>{vault.symbol} <span>/</span> USDC</h3></div><div className={styles.epochLabel}>EPOCH {epoch.index}<span>Snapshot <Ago ts={epoch.publishTime} /></span></div></div>
      <div className={styles.consoleGrid}>
        <div className={styles.decisionPanel}><p className={styles.micro}>{hasTarget ? "TARGET ALLOCATION" : pending ? "AWAITING DECISION" : "HOLD ALLOCATION"}</p><div className={styles.allocationRing} style={{ background: `conic-gradient(from -90deg, #a7b7f4 ${Math.min(100, Math.max(0, target))}%, #25333e 0)` }}><div><strong>{pending ? "—" : `${target}%`}</strong><span>{vault.symbol}</span></div></div><div className={styles.allocationKey}><span><i /> {vault.symbol} {pending ? "—" : `${target}%`}</span><span><i /> USDC {pending ? "—" : `${100 - target}%`}</span></div></div>
        <div className={styles.recordPanel}><p className={styles.micro}>DECISION RECORD</p><dl><div><dt>Oracle price</dt><dd>{fmtPrice(promptPriceUsd(epoch.price, vault.priceDecimals))}</dd></div><div><dt>Model commitment</dt><dd>Llama 4 Maverick</dd></div><div><dt>Proof status</dt><dd className={epoch.proofKind === "real" ? styles.realProof : styles.simulatedProof}>{proofLabel}</dd></div><div><dt>Epoch state</dt><dd className={styles.stateValue}>{epoch.state}</dd></div></dl><div className={styles.execution}><span className={styles.micro}>EXECUTION</span><p>{trade}</p></div></div>
        <div className={styles.commitmentPanel}><p className={styles.micro}>PINNED MODEL WEIGHTS</p><div className={styles.fingerprint} aria-hidden="true">{Array.from({length:72},(_,i) => <i key={i} style={{ opacity: .12 + parseInt(MODEL_COMMITMENT[i % MODEL_COMMITMENT.length],16)/18 }} />)}</div><code>{MODEL_COMMITMENT.slice(0,16)}<br />…{MODEL_COMMITMENT.slice(-16)}</code><p>A public commitment identifies the model weights.</p><a href={explorer(epoch.address)} target="_blank" rel="noreferrer" className={styles.textLink}>Epoch on Solana <span aria-hidden="true">↗</span></a></div>
      </div>
      <div className={styles.consoleNotice}><span aria-hidden="true">↳</span><p>{epoch.proofKind === "mock" ? "This epoch uses a mock prover, not the model. The proof is simulated; all balances are test tokens." : epoch.proofKind === "real" ? "This epoch records a real proof. All balances are test tokens on Solana devnet. Proofs establish execution, not trading quality." : "All balances are test tokens on Solana devnet. A decision is only model-proven when a real proof is recorded."}</p></div>
      <details className={styles.promptDisclosure}><summary>Inspect the exact prompt and answer <span aria-hidden="true">+</span></summary><div className={styles.promptContent}><PromptSheet view={latest} vault={vault} /></div></details>
    </div>
  );
}
