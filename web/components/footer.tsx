import Link from "next/link";
import { Wordmark } from "./nav";

export function Footer() {
  return (
    <footer className="border-t border-line">
      <div className="mx-auto flex max-w-6xl flex-col gap-4 px-4 py-8 text-sm text-faint sm:flex-row sm:items-center sm:justify-between sm:px-6">
        <Wordmark className="text-muted" />
        <div className="flex flex-wrap gap-x-6 gap-y-2">
          <Link href="/vaults" className="hover:text-fg">
            Vaults
          </Link>
          <Link href="/create" className="hover:text-fg">
            Create a vault
          </Link>
          <Link href="/agents" className="hover:text-fg">
            Agents
          </Link>
          <Link href="/verify" className="hover:text-fg">
            Check a proof
          </Link>
          <Link href="/provers" className="hover:text-fg">
            Run a prover
          </Link>
          <Link href="/status" className="hover:text-fg">
            Status
          </Link>
          <span>Running on Solana devnet</span>
        </div>
      </div>
    </footer>
  );
}
