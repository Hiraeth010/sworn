import Link from "next/link";
import { Suspense } from "react";
import { VaultPreview, VaultPreviewSkeleton } from "@/components/vault-preview";
import styles from "./home.module.css";

const steps = [
  { name: "Write your strategy.", description: "Describe how your vault should respond to the market in plain English. Your words become a locked prompt template." },
  { name: "Set the boundaries.", description: "Choose your token, cadence, and trading limits. Define how much can move in an epoch and the maximum slippage." },
  { name: "Follow the decision.", description: "Inspect the exact prompt, the target allocation, and the proof status. Follow the resulting execution on Solana." },
];
const measured = [
  ["Published weights commitment", "Matched"], ["Prompts in the allowed answer format", "50 / 50"],
  ["Second pass on the same prompts", "Identical"], ["Decisions proved and verified", "25 / 25"],
  ["Tampered answer", "Rejected"], ["Single answer + proof", "6 s + 103 s"],
  ["Batch of 24 proofs", "15.7 s / proof"], ["Verification on 2 CPU cores", "18 s · 3.3 GB RAM"], ["Proof size", "18.8 MB"],
];
function Arrow({ diagonal = false }: { diagonal?: boolean }) { return <span aria-hidden="true">{diagonal ? "↗" : "→"}</span>; }

export default function Home() {
  return (
    <div className={styles.home}>
      <section className={styles.hero} aria-labelledby="hero-title">
        <div className={styles.landscape} aria-hidden="true" />
        <div className={styles.heroContent}>
          <Link href="/status" className={styles.networkBadge}><span /> SOLANA DEVNET <i /> TEST TOKENS <Arrow diagonal /></Link>
          <p className={styles.eyebrow}><span /> VERIFIABLE AI. ON SOLANA.</p>
          <h1 id="hero-title">AI decisions.<br /><em>A trail you can inspect.</em></h1>
          <p className={styles.heroDescription}>Turn a plain-English strategy into a Solana vault. Follow the prompt, the model commitment, and the execution—one decision at a time.</p>
          <div className={styles.heroActions}><Link href="/vaults" className={styles.primaryButton}>Explore vaults <Arrow diagonal /></Link><Link href="/create" className={styles.secondaryButton}>Create a vault <Arrow /></Link></div>
          <p className={styles.heroNote}>Explore without a wallet. Connect when you’re ready to create.</p>
          <a href="#interface" className={styles.scrollCue}><span /> LOOK INSIDE <span aria-hidden="true">↓</span></a>
        </div>
      </section>
      <div className={styles.foundation} aria-label="Protocol foundations">
        <p>BUILT FOR<br /><strong>INSPECTABLE DECISIONS</strong></p>
        <span><b aria-hidden="true">≋</b> Solana <small>EXECUTION</small></span><span><b aria-hidden="true">◈</b> Pyth <small>PRICE DATA</small></span>
        <span><b aria-hidden="true">⌘</b> Llama 4 <small>MODEL COMMITMENT</small></span><span><b aria-hidden="true">⎔</b> FlashProve <small>PROOF SYSTEM</small></span>
      </div>
      <section id="interface" className={styles.section} aria-labelledby="interface-title">
        <div className={styles.sectionHeader}><div><h2 id="interface-title">Every decision.<br /><em>Out in the open.</em></h2></div><p>Go from a strategy to its execution record. The flagship vault below reads directly from Solana devnet, with the proof status shown for each epoch.</p></div>
        <Suspense fallback={<VaultPreviewSkeleton />}><VaultPreview /></Suspense>
        <div className={styles.sectionFootnote}><span><i /> DEVNET DATA · TEST TOKENS</span><Link href="/vaults">Open the vault explorer <Arrow /></Link></div>
      </section>
      <section id="how-it-works" className={styles.section} aria-labelledby="workflow-title">
        <div className={styles.sectionHeader}><div><h2 id="workflow-title">You set the strategy.<br /><em>The record stays open.</em></h2></div><p>Start with intent. Define the limits. Inspect what happened. A clear path from your words to an on-chain action.</p></div>
        <ol className={styles.steps}>{steps.map((step) => <li key={step.name}><h3>{step.name}</h3><p>{step.description}</p><span className={styles.stepLine} aria-hidden="true" /></li>)}</ol>
        <Link href="/create" className={styles.textLink}>Create your first devnet vault <Arrow /></Link>
      </section>
      <section id="proof" className={`${styles.section} ${styles.proofSection}`} aria-labelledby="proof-title">
        <div className={styles.proofIntro}><h2 id="proof-title">Less black box.<br /><em>More evidence.</em></h2><p>A model-execution proof connects an exact input to an exact output from committed model weights. Here’s what that establishes.</p><Link href="/verify" className={styles.textLink}>Check a proof yourself <Arrow diagonal /></Link><div className={styles.proofMark} aria-hidden="true"><span /><span /><span /><b>INPUT<br /><i>↓</i><br />MODEL<br /><i>↓</i><br />OUTPUT</b></div></div>
        <div className={styles.proofDetails}>
          <details open><summary>The exact question <b>+</b></summary><p>The program builds the prompt from a locked template and oracle data. The job records its hash, so the input can be inspected alongside the decision.</p></details>
          <details><summary>The committed model <b>+</b></summary><p>The model is identified by a public weights commitment to Llama 4 Maverick. The commitment ties a proof to a specific set of model weights.</p></details>
          <details><summary>The resulting answer <b>+</b></summary><p>The answer must fit the vault’s allowed format before it becomes a target allocation. A real proof links that answer to the model and input.</p></details>
          <details><summary>The limits of a proof <b>+</b></summary><p>A proof establishes model execution, not that a trading decision is good or profitable. Vault movement and slippage limits are separate controls. Simulated devnet proofs are labeled in the interface and do not establish model execution.</p></details>
          <div className={styles.proofNote}><span aria-hidden="true">↳</span><p>Real proofs and simulated proofs are different. The vault’s epoch record tells you which one you’re looking at.</p></div>
        </div>
      </section>
      <section className={`${styles.section} ${styles.evidence}`} aria-labelledby="evidence-title">
        <div className={styles.sectionHeader}><div><h2 id="evidence-title">Measured runs.<br /><em>Inspectable artifacts.</em></h2></div><p>Reported results from the Sworn team’s Llama 4 Maverick and FlashProve 0.16 run on four H100s. These are protocol benchmarks, not trading returns.</p></div>
        <div className={styles.metrics}><div><p className={styles.micro}>PROVED AND VERIFIED</p><strong>25<span>/25</span></strong><p>Vault decisions in the measured run</p></div><div><p className={styles.micro}>BATCH PROVING</p><strong>15.7<span>s</span></strong><p>Per proof in a batch of 24</p></div><div><p className={styles.micro}>CPU VERIFICATION</p><strong>18<span>s</span></strong><p>One proof · two CPU cores</p></div></div>
        <details className={styles.benchmarks}><summary>View all reported measurements <span aria-hidden="true">+</span></summary><div className={styles.tableWrap}><table><caption className="sr-only">Sworn team reported hardware measurements</caption><tbody>{measured.map(([label,value]) => <tr key={label}><th scope="row">{label}</th><td>{value}</td></tr>)}</tbody></table></div></details>
        <Link href="/verify" className={styles.textLink}>Download the sample and verification instructions <Arrow diagonal /></Link>
      </section>
      <section className={`${styles.section} ${styles.finalCta}`} aria-labelledby="start-title"><h2 id="start-title">An open strategy.<br /><em>A clear next step.</em></h2><p>Explore the vaults, inspect a decision, or write a strategy of your own.</p><div className={styles.heroActions}><Link href="/vaults" className={styles.primaryButton}>Explore vaults <Arrow diagonal /></Link><Link href="/agents" className={styles.secondaryButton}>Building an agent? <Arrow /></Link></div><span className={styles.micro}>SOLANA DEVNET · TEST TOKENS · PROOF STATUS PER EPOCH</span></section>
    </div>
  );
}
