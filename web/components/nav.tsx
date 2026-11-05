import Link from "next/link";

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
      <div className="mx-auto flex h-14 max-w-6xl items-center justify-between px-4 sm:px-6">
        <Link href="/" aria-label="Sworn home">
          <Wordmark />
        </Link>
        <nav className="flex items-center gap-5 text-sm text-muted sm:gap-7">
          <Link href="/#proof" className="hidden hover:text-fg sm:inline">
            What&apos;s proven
          </Link>
          <Link href="/#epoch" className="hidden hover:text-fg sm:inline">
            An epoch
          </Link>
          <Link href="/vault" className="text-fg hover:text-red">
            Vault ledger
          </Link>
        </nav>
      </div>
    </header>
  );
}
