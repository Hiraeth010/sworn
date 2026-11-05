/** Sworn mark: a wax seal ring with an S cut through by the oath line. */
export function SealMark({ className = "size-6" }: { className?: string }) {
  return (
    <svg viewBox="0 0 32 32" className={className} aria-hidden="true">
      <circle cx="16" cy="16" r="14.5" fill="none" stroke="currentColor" strokeWidth="1.5" />
      <circle cx="16" cy="16" r="10.5" fill="var(--seal)" />
      <path
        d="M19.6 12.4c-.7-1.2-2-1.9-3.6-1.9-2 0-3.4 1.1-3.4 2.6 0 3.5 7 1.9 7 5.6 0 1.6-1.5 2.8-3.7 2.8-1.7 0-3.1-.8-3.8-2.1"
        fill="none"
        stroke="var(--bg)"
        strokeWidth="1.9"
        strokeLinecap="round"
      />
    </svg>
  );
}

/** Big rotating seal ring for the hero background. */
export function SealRing({ className = "" }: { className?: string }) {
  const text = "SWORN · PROVEN · ON-CHAIN · CHALLENGEABLE · ";
  return (
    <svg viewBox="0 0 600 600" className={className} aria-hidden="true">
      <defs>
        <path id="ring" d="M300,300 m-250,0 a250,250 0 1,1 500,0 a250,250 0 1,1 -500,0" />
      </defs>
      <circle cx="300" cy="300" r="290" fill="none" stroke="var(--line-strong)" />
      <circle cx="300" cy="300" r="214" fill="none" stroke="var(--line)" />
      <g className="spin-slow" style={{ transformOrigin: "300px 300px" }}>
        <text fill="var(--faint)" fontSize="22" letterSpacing="9" fontFamily="var(--font-geist-mono)">
          <textPath href="#ring">{text + text}</textPath>
        </text>
      </g>
    </svg>
  );
}
