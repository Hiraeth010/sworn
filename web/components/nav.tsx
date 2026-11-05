import Link from "next/link";
import { SealMark } from "./seal";

const links = [
  { href: "/#how", label: "How it works" },
  { href: "/#network", label: "Network" },
  { href: "/#receipts", label: "Receipts" },
];

export function Nav() {
  return (
    <header className="sticky top-0 z-50 border-b border-line bg-bg/75 backdrop-blur-md">
      <div className="mx-auto flex h-16 max-w-6xl items-center justify-between px-4 sm:px-6">
        <Link href="/" className="flex items-center gap-2.5 text-fg">
          <SealMark className="size-7" />
          <span className="label !text-[13px] !tracking-[0.22em] text-fg">Sworn</span>
        </Link>
        <nav className="hidden items-center gap-8 md:flex">
          {links.map((l) => (
            <Link key={l.href} href={l.href} className="label text-muted transition-colors hover:text-fg">
              {l.label}
            </Link>
          ))}
        </nav>
        <Link
          href="/vault"
          className="label flex items-center gap-2 rounded-full border border-line-strong px-4 py-2 text-fg transition-colors hover:border-seal hover:text-seal"
        >
          <span className="pulse-dot size-1.5 rounded-full bg-seal" />
          Live vault
        </Link>
      </div>
    </header>
  );
}
