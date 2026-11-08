"use client";

import Link from "next/link";
import { useEffect, useRef, useState } from "react";
import { ConnectButton } from "./wallet";
import styles from "./navigation.module.css";

const navigation = [
  { href: "/agents", label: "Agents" },
  { href: "/vaults", label: "Vaults" },
  { href: "/proofs", label: "Proofs" },
  { href: "/#how-it-works", label: "How it works" },
];

export function Wordmark({ className = "" }: { className?: string }) {
  return (
    <span className={`${styles.wordmark} ${className}`}>
      <svg className={styles.mark} width="32" height="32" viewBox="0 0 56 56" fill="currentColor" aria-hidden="true">
        <circle cx="22" cy="6" r="5" />
        <circle cx="34" cy="6" r="5" />
        <circle cx="46" cy="6" r="5" />
        <circle cx="10" cy="17" r="5" />
        <circle cx="22" cy="17" r="5" />
        <circle cx="16" cy="28" r="5" />
        <circle cx="28" cy="28" r="5" />
        <circle cx="40" cy="28" r="5" />
        <circle cx="34" cy="39" r="5" />
        <circle cx="46" cy="39" r="5" />
        <circle cx="10" cy="50" r="5" />
        <circle cx="22" cy="50" r="5" />
        <circle cx="34" cy="50" r="5" />
      </svg>
      <span>SWORN</span>
    </span>
  );
}

export function Nav() {
  const [menuOpen, setMenuOpen] = useState(false);
  const toggleRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!menuOpen) return;
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setMenuOpen(false);
        toggleRef.current?.focus();
      }
    };
    document.addEventListener("keydown", closeOnEscape);
    return () => document.removeEventListener("keydown", closeOnEscape);
  }, [menuOpen]);

  return (
    <header className={styles.header}>
      <div className={styles.headerInner}>
        <Link href="/" aria-label="Sworn home" className={styles.homeLink} onClick={() => setMenuOpen(false)}>
          <Wordmark />
        </Link>
        <nav className={styles.desktopNav} aria-label="Main navigation">
          {navigation.map((item) => (
            <Link key={item.href} href={item.href} className={styles.navLink}>
              {item.label}
            </Link>
          ))}
        </nav>
        <div className={styles.headerActions}>
          <ConnectButton className={styles.connectButton} />
          <button
            ref={toggleRef}
            type="button"
            className={styles.menuToggle}
            aria-label={menuOpen ? "Close navigation" : "Open navigation"}
            aria-expanded={menuOpen}
            aria-controls="mobile-navigation"
            onClick={() => setMenuOpen((open) => !open)}
          >
            <svg width="20" height="20" viewBox="0 0 20 20" fill="none" aria-hidden="true">
              {menuOpen ? (
                <path d="m5 5 10 10M15 5 5 15" stroke="currentColor" strokeWidth="1.5" />
              ) : (
                <path d="M3 6h14M3 14h14" stroke="currentColor" strokeWidth="1.5" />
              )}
            </svg>
          </button>
        </div>
      </div>
      <nav id="mobile-navigation" className={styles.mobileNav} aria-label="Mobile navigation" hidden={!menuOpen}>
        {navigation.map((item) => (
          <Link key={item.href} href={item.href} onClick={() => setMenuOpen(false)}>
            <span>{item.label}</span>
            <span aria-hidden="true">↗</span>
          </Link>
        ))}
        <Link href="/agents/new" onClick={() => setMenuOpen(false)}>
          <span>Bring your agent</span>
          <span aria-hidden="true">↗</span>
        </Link>
      </nav>
    </header>
  );
}
