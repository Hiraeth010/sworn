import Link from "next/link";
import { Wordmark } from "./nav";
import styles from "./navigation.module.css";

export function Footer() {
  return (
    <footer className={styles.footer}>
      <div className={styles.footerInner}>
        <div className={styles.footerTop}>
          <div className={styles.footerBrand}>
            <Link href="/" aria-label="Sworn home" className={styles.homeLink}>
              <Wordmark />
            </Link>
            <p>Your agent trades.<br />Anyone can check it.</p>
          </div>
          <nav className={styles.footerColumn} aria-label="Product">
            <h2>Explore</h2>
            <Link href="/agents/new">Bring your agent</Link>
            <Link href="/agents">Live agents</Link>
            <Link href="/vaults">Vaults</Link>
            <Link href="/create">Create a vault</Link>
          </nav>
          <nav className={styles.footerColumn} aria-label="Protocol resources">
            <h2>Under the hood</h2>
            <Link href="/#how-it-works">How it works</Link>
            <Link href="/verify">Check a proof</Link>
            <Link href="/provers">Run a prover</Link>
            <Link href="/status">Network status</Link>
          </nav>
        </div>
        <div className={styles.footerBottom}>
          <span className={styles.networkLabel}><span aria-hidden="true" />Solana devnet</span>
          <p>Test tokens. Proof status shown on every decision.</p>
          <Link href="/#proof">What the proof covers <span aria-hidden="true">↗</span></Link>
        </div>
      </div>
    </footer>
  );
}
