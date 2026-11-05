import type { ReactNode } from "react";

export function SectionLabel({ n, children, tone = "dark" }: { n: string; children: ReactNode; tone?: "dark" | "light" }) {
  return (
    <div className={`label flex items-center gap-3 ${tone === "dark" ? "text-muted" : "text-ink-muted"}`}>
      <span className="text-seal">{n}</span>
      <span className={`h-px w-8 ${tone === "dark" ? "bg-line-strong" : "bg-ink/20"}`} />
      <span>{children}</span>
    </div>
  );
}

/** Two-tone display headline: first line in the base color, second in the accent. */
export function Headline({
  a,
  b,
  as: Tag = "h2",
  className = "",
  tone = "dark",
}: {
  a: ReactNode;
  b: ReactNode;
  as?: "h1" | "h2";
  className?: string;
  tone?: "dark" | "light";
}) {
  return (
    <Tag className={`display ${className}`}>
      <span className={`block ${tone === "dark" ? "text-fg" : "text-ink"}`}>{a}</span>
      <span className={`block ${tone === "dark" ? "text-seal-soft" : "text-seal"}`}>{b}</span>
    </Tag>
  );
}

export function Pill({ tone, children }: { tone: "ok" | "seal" | "muted"; children: ReactNode }) {
  const c = { ok: "text-ok border-ok/30", seal: "text-seal border-seal/40", muted: "text-muted border-line-strong" }[tone];
  return <span className={`label inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 !text-[10px] ${c}`}>{children}</span>;
}
