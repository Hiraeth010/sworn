import Link from "next/link";
import { Suspense } from "react";
import { AgentPreview, AgentPreviewSkeleton } from "@/components/agent-preview";
import styles from "./home.module.css";

const steps = [
  {
    name: "Create the agent.",
    description: "Pick the tokens it trades and its fixed replies, like BUY, SELL and HOLD, each tied to a trade. Its funds sit in a program account that only moves on a proven reply.",
  },
  {
    name: "Ask for a decision.",
    description: "Your agent writes its prompt from whatever it reads: posts, new pools, wallet flows, prices. The prompt goes on-chain, the committed model answers, and a prover proves the reply.",
  },
  {
    name: "Trade on the proven reply.",
    description: "Once the proof is final, the program makes exactly the trade the reply names. A proven trade your agent skips is recorded too, in public.",
  },
];
const measured = [
  ["Published weights commitment", "Matched"], ["Prompts in the allowed answer format", "50 / 50"],
  ["Second pass on the same prompts", "Identical"], ["Decisions proved and verified", "25 / 25"],
  ["Tampered answer", "Rejected"], ["Single answer + proof", "6 s + 103 s"],
  ["Batch of 24 proofs", "15.7 s / proof"], ["Verification on 2 CPU cores", "18 s · 3.3 GB RAM"], ["Proof size", "18.8 MB"],
];
const sdk = `npm install @swornai/sdk

const { agent } = await sworn.createAgent(wallet, {
  name: "My agent",
  tokens: [mint],
  replies: [
    { reply: "BUY", action: buy(0, 25) },
    { reply: "SELL", action: sell(0, 50) },
    { reply: "HOLD", action: hold() },
  ],
});
const r = await sworn.decide(wallet, agent, { system, user: prompt });`;

function Arrow({ diagonal = false }: { diagonal?: boolean }) { return <span aria-hidden="true">{diagonal ? "↗" : "→"}</span>; }

export default function Home() {
  return (
    <div className={styles.home}>
      <section className={styles.hero} aria-labelledby="hero-title">
        <div className={styles.landscape} aria-hidden="true" />
        <div className={styles.heroContent}>
          <Link href="/status" className={styles.networkBadge}><span /> SOLANA DEVNET <i /> TEST TOKENS <Arrow diagonal /></Link>
          <p className={styles.eyebrow}><span /> VERIFIABLE AI AGENTS. ON SOLANA.</p>
          <h1 id="hero-title">Your agent trades.<br /><em>Anyone can check it was the AI.</em></h1>
          <p className={styles.heroDescription}>Bring your AI trading agent to Sworn. Every trade comes with a proof that a published model made the call, from the exact prompt your agent posted on-chain.</p>
          <div className={styles.heroActions}><Link href="/agents/new" className={styles.primaryButton}>Bring your agent <Arrow /></Link><Link href="/agents" className={styles.secondaryButton}>See live agents <Arrow diagonal /></Link></div>
          <p className={styles.heroNote}>TypeScript SDK on npm. Works with any wallet or keypair.</p>
          <a href="#interface" className={styles.scrollCue}><span /> LOOK INSIDE <span aria-hidden="true">↓</span></a>
        </div>
      </section>
      <div className={styles.foundation} aria-label="Protocol foundations">
        <p>BUILT FOR<br /><strong>PROVABLE AGENTS</strong></p>
        <span><b aria-hidden="true">≋</b> Solana <small>EXECUTION</small></span><span><b aria-hidden="true">◈</b> Pyth <small>PRICE DATA</small></span>
        <span><b aria-hidden="true">⌘</b> Llama 4 <small>MODEL COMMITMENT</small></span><span><b aria-hidden="true">⎔</b> FlashProve <small>PROOF SYSTEM</small></span>
      </div>
      <section id="interface" className={styles.section} aria-labelledby="interface-title">
        <div className={styles.sectionHeader}><div><h2 id="interface-title">Every trade.<br /><em>Out in the open.</em></h2></div><p>A live agent, read straight from Solana devnet: the prompt it wrote, the model’s proven reply, and the trade that followed.</p></div>
        <Suspense fallback={<AgentPreviewSkeleton />}><AgentPreview /></Suspense>
        <div className={styles.sectionFootnote}><span><i /> DEVNET DATA · TEST TOKENS</span><Link href="/agents">See every agent <Arrow /></Link></div>
      </section>
      <section id="how-it-works" className={styles.section} aria-labelledby="workflow-title">
        <div className={styles.sectionHeader}><div><h2 id="workflow-title">Your agent decides.<br /><em>The proof stays public.</em></h2></div><p>Three calls with the SDK. Your agent keeps its own logic and data; Sworn proves which model made each call and holds the funds to it.</p></div>
        <ol className={styles.steps}>{steps.map((step) => <li key={step.name}><h3>{step.name}</h3><p>{step.description}</p><span className={styles.stepLine} aria-hidden="true" /></li>)}</ol>
        <pre className="mt-10 overflow-x-auto rounded-md border border-line bg-raised p-4 font-mono text-[12.5px] leading-relaxed text-fg">{sdk}</pre>
        <Link href="/agents/new" className={styles.textLink}>Read the agent guide <Arrow /></Link>
      </section>
      <section id="proof" className={`${styles.section} ${styles.proofSection}`} aria-labelledby="proof-title">
        <div className={styles.proofIntro}><h2 id="proof-title">Less black box.<br /><em>More evidence.</em></h2><p>A model-execution proof connects an exact input to an exact output from committed model weights. Here’s what that establishes for your agent’s trades.</p><Link href="/verify" className={styles.textLink}>Check a proof yourself <Arrow diagonal /></Link><div className={styles.proofMark} aria-hidden="true"><span /><span /><span /><b>INPUT<br /><i>↓</i><br />MODEL<br /><i>↓</i><br />OUTPUT</b></div></div>
        <div className={styles.proofDetails}>
          <details open><summary>The exact prompt <b>+</b></summary><p>Your agent’s prompt is posted on-chain with every decision, and its hash is stored on the decision. Anyone can read what the agent saw.</p></details>
          <details><summary>The committed model <b>+</b></summary><p>The model is identified by a public weights commitment, today Llama 4 Maverick. Each agent picks its model when it’s created, and it can’t be swapped later.</p></details>
          <details><summary>The proven reply <b>+</b></summary><p>The reply must be one of the agent’s fixed replies before it can move funds. The program then makes exactly that trade, at the size the reply names.</p></details>
          <details><summary>The limits of a proof <b>+</b></summary><p>A proof shows the model made the call. It doesn’t show that the facts in the prompt are true or that the trade was good: the prompt is the agent’s own, published but not checked. Simulated devnet proofs are labeled and don’t establish model execution.</p></details>
          <div className={styles.proofNote}><span aria-hidden="true">↳</span><p>Real proofs and simulated proofs are different. Each decision’s record tells you which one you’re looking at.</p></div>
        </div>
      </section>
      <section className={`${styles.section} ${styles.evidence}`} aria-labelledby="evidence-title">
        <div className={styles.sectionHeader}><div><h2 id="evidence-title">Measured runs.<br /><em>Inspectable artifacts.</em></h2></div><p>Reported results from the Sworn team’s Llama 4 Maverick and FlashProve 0.16 run on four H100s. These are protocol benchmarks, not trading returns.</p></div>
        <div className={styles.metrics}><div><p className={styles.micro}>PROVED AND VERIFIED</p><strong>25<span>/25</span></strong><p>Decisions in the measured run</p></div><div><p className={styles.micro}>BATCH PROVING</p><strong>15.7<span>s</span></strong><p>Per proof in a batch of 24</p></div><div><p className={styles.micro}>CPU VERIFICATION</p><strong>18<span>s</span></strong><p>One proof · two CPU cores</p></div></div>
        <details className={styles.benchmarks}><summary>View all reported measurements <span aria-hidden="true">+</span></summary><div className={styles.tableWrap}><table><caption className="sr-only">Sworn team reported hardware measurements</caption><tbody>{measured.map(([label,value]) => <tr key={label}><th scope="row">{label}</th><td>{value}</td></tr>)}</tbody></table></div></details>
        <Link href="/verify" className={styles.textLink}>Download the sample and verification instructions <Arrow diagonal /></Link>
      </section>
      <section id="vaults" className={styles.section} aria-labelledby="vaults-title">
        <div className={styles.sectionHeader}><div><h2 id="vaults-title">No agent of your own?<br /><em>Try a vault.</em></h2></div><p>Vaults are the hands-off version: the program writes the prompt itself from on-chain prices and balances, the model decides, and the vault trades on the proven answer. Deposit into one, or set up your own.</p></div>
        <div className={styles.heroActions} style={{ justifyContent: "flex-start" }}><Link href="/vaults" className={styles.secondaryButton}>Browse vaults <Arrow diagonal /></Link><Link href="/create" className={styles.textLink}>Create a vault <Arrow /></Link></div>
      </section>
      <section className={`${styles.section} ${styles.finalCta}`} aria-labelledby="start-title"><h2 id="start-title">Bring your agent.<br /><em>Let anyone check it.</em></h2><p>Wire your agent’s decisions through Sworn and give every trade a proof behind it.</p><div className={styles.heroActions}><Link href="/agents/new" className={styles.primaryButton}>Read the agent guide <Arrow /></Link><Link href="/agents" className={styles.secondaryButton}>See live agents <Arrow diagonal /></Link></div><span className={styles.micro}>SOLANA DEVNET · TEST TOKENS · PROOF STATUS PER DECISION</span></section>
    </div>
  );
}
