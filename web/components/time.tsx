"use client";

import { useEffect, useState } from "react";

function useNow(intervalMs: number) {
  const [now, setNow] = useState<number | null>(null);
  useEffect(() => {
    setNow(Date.now());
    const t = setInterval(() => setNow(Date.now()), intervalMs);
    return () => clearInterval(t);
  }, [intervalMs]);
  return now;
}

/** "4 min ago", rendered on the client so the server output stays cacheable. */
export function Ago({ ts }: { ts: number }) {
  const now = useNow(15_000);
  if (now === null) return <span suppressHydrationWarning>{new Date(ts * 1000).toISOString().slice(11, 16)} UTC</span>;
  const s = Math.max(0, Math.round(now / 1000 - ts));
  const text = s < 60 ? `${s}s ago` : s < 3600 ? `${Math.round(s / 60)} min ago` : s < 86400 ? `${Math.round(s / 3600)} h ago` : `${Math.round(s / 86400)} d ago`;
  return <span>{text}</span>;
}

/** Countdown to the next epoch boundary. */
export function NextEpoch({ genesisTs, epochSecs }: { genesisTs: number; epochSecs: number }) {
  const now = useNow(1000);
  if (now === null || epochSecs === 0) return <span>--:--</span>;
  const t = now / 1000;
  const next = genesisTs + Math.ceil((t - genesisTs) / epochSecs) * epochSecs;
  const left = Math.max(0, Math.round(next - t));
  return (
    <span className="tabular-nums">
      {String(Math.floor(left / 60)).padStart(2, "0")}:{String(left % 60).padStart(2, "0")}
    </span>
  );
}
