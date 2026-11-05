import Link from "next/link";
import { ConnectButton } from "./wallet";

export function Wordmark({ className = "" }: { className?: string }) {
  return (
    <span className={`text-[19px] font-semibold tracking-[-0.03em] ${className}`}>
      sworn<span className="text-red">.</span>
    </span>
  );
}

export function Nav() {
  return (
    <header className="border-b border-line">
      <div className="mx-auto flex h-14 max-w-6xl items-center justify-between gap-4 px-4 sm:px-6">
        <Link href="/" aria-label="Sworn home">
          <Wordmark />
        </Link>
        <nav className="flex items-center gap-4 text-sm text-muted sm:gap-6">
          <Link href="/vaults" className="hover:text-fg">
            Vaults
          </Link>
          <Link href="/create" className="hover:text-fg">
            Create
          </Link>
          <Link href="/agents" className="hover:text-fg">
            Agents
          </Link>
          <Link href="/#proof" className="hidden hover:text-fg md:inline">
            What&apos;s proven
          </Link>
          <ConnectButton />
        </nav>
      </div>
    </header>
  );
}
