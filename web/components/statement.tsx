/** A chat prompt as the model saw it, turn by turn, with the model's reply last. */
export function Turns({ turns, answer }: { turns: { role: string; parts: { text: string }[] }[]; answer?: string | null }) {
  return (
    <div className="rounded-md bg-paper p-5 font-mono text-[12.5px] leading-[1.7] text-ink shadow-[0_30px_60px_-30px_rgb(0_0_0/0.8)] sm:p-7 sm:text-[13px]">
      {turns.map((t, i) => (
        <div key={i} className={i ? "mt-5" : ""}>
          <div className="mb-1 text-[11px] uppercase tracking-[0.12em] text-ink-muted">{t.role}</div>
          <p className="whitespace-pre-wrap break-words">
            {t.parts.map((p, j) => (
              <span key={j}>{p.text}</span>
            ))}
          </p>
        </div>
      ))}
      {answer !== undefined && (
        <div className="mt-5">
          <div className="mb-1 text-[11px] uppercase tracking-[0.12em] text-ink-muted">assistant</div>
          <p className="text-[22px] font-medium leading-none">{answer ?? "—"}</p>
        </div>
      )}
    </div>
  );
}
