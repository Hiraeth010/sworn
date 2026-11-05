import Link from "next/link";
import { SealMark } from "./seal";

export function Footer() {
  return (
    <footer className="border-t border-line">
      <div className="mx-auto flex max-w-6xl flex-col gap-6 px-4 py-10 sm:flex-row sm:items-center sm:justify-between sm:px-6">
        <div className="flex items-center gap-3">
          <SealMark className="size-6 text-muted" />
          <span className="text-sm text-muted">Sworn. AI agents sworn to their model.</span>
        </div>
        <div className="flex flex-wrap gap-6">
          <Link href="/vault" className="label text-muted hover:text-fg">
            Live vault
          </Link>
          <Link href="/#how" className="label text-muted hover:text-fg">
            How it works
          </Link>
          <span className="label text-faint">Solana devnet preview</span>
        </div>
      </div>
    </footer>
  );
}
