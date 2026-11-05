// JS port of fp-core::render (crates/fp-core/src/render.rs). Must match it token for token.

export const SLOT_MARK = 0xffff0000;
export const HISTORY = 24;
export const WINDOW = 1024;
export const MAX_SLOT_TOKENS = 12;
export const MAX_REPLY = 4;

export type Slot =
  | { kind: "price" }
  | { kind: "price_ago"; n: number }
  | { kind: "base_pct" }
  | { kind: "usdc_pct" }
  | { kind: "nav" }
  | { kind: "epoch" }
  | { kind: "high"; n: number }
  | { kind: "low"; n: number }
  | { kind: "last_target" }
  | { kind: "hour" };

const KIND: Record<Slot["kind"], number> = {
  price: 1,
  price_ago: 2,
  base_pct: 3,
  usdc_pct: 4,
  nav: 5,
  epoch: 6,
  high: 7,
  low: 8,
  last_target: 9,
  hour: 10,
};
const BY_CODE = Object.fromEntries(Object.entries(KIND).map(([k, v]) => [v, k])) as Record<number, Slot["kind"]>;
const WITH_N = new Set(["price_ago", "high", "low"]);

export function slotToken(s: Slot): number {
  const n = "n" in s ? s.n : 0;
  return (SLOT_MARK | (KIND[s.kind] << 8) | n) >>> 0;
}

export function slotFromToken(t: number): Slot | null | undefined {
  if (t < SLOT_MARK) return undefined; // literal
  const kind = BY_CODE[(t >>> 8) & 0xff];
  const arg = t & 0xff;
  if (!kind) return null;
  if (WITH_N.has(kind)) return arg >= 1 && arg <= HISTORY ? ({ kind, n: arg } as Slot) : null;
  return arg === 0 ? ({ kind } as Slot) : null;
}

/** `{price_ago:3}` style names used in the strategy editor. */
export function slotName(s: Slot): string {
  return "n" in s ? `${s.kind}:${s.n}` : s.kind;
}

export function parseSlotName(name: string): Slot | null {
  const [k, arg] = name.trim().split(":");
  if (!(k in KIND)) return null;
  if (WITH_N.has(k)) {
    const n = Number(arg);
    return Number.isInteger(n) && n >= 1 && n <= HISTORY ? ({ kind: k, n } as Slot) : null;
  }
  return arg === undefined ? ({ kind: k } as Slot) : null;
}

export const SLOT_HELP: { name: string; what: string }[] = [
  { name: "price", what: "Token price now" },
  { name: "price_ago:N", what: "Price N epochs ago (1–24)" },
  { name: "high:N", what: "Highest price over the last N epochs" },
  { name: "low:N", what: "Lowest price over the last N epochs" },
  { name: "base_pct", what: "% of the vault in the token" },
  { name: "usdc_pct", what: "% of the vault in USDC" },
  { name: "nav", what: "Vault value, whole dollars" },
  { name: "last_target", what: "The last proven target %" },
  { name: "hour", what: "Hour of day, UTC (0–23)" },
  { name: "epoch", what: "Epoch number" },
];

export type Values = {
  price: bigint;
  priceDecimals: number;
  /** Previous snapshot prices, newest first. */
  history: bigint[];
  basePct: bigint;
  usdcPct: bigint;
  nav: bigint;
  epoch: bigint;
  lastTarget: bigint;
  hour: bigint;
};

function digitGroups(s: string): string[] {
  const out: string[] = [];
  for (let i = 0; i < s.length; i += 3) out.push(s.slice(i, i + 3));
  return out;
}

export function digitIndex(group: string): number {
  return [0, 0, 10, 110][group.length] + Number(group);
}

export function renderUint(n: bigint, digits: number[], out: number[]) {
  for (const g of digitGroups(n.toString())) out.push(digits[digitIndex(g)]);
}

export function renderFixed(v: bigint, decimals: number, digits: number[], dot: number, out: number[]) {
  const scale = 10n ** BigInt(decimals);
  renderUint(v / scale, digits, out);
  if (decimals > 0) {
    out.push(dot);
    for (const g of digitGroups((v % scale).toString().padStart(decimals, "0"))) out.push(digits[digitIndex(g)]);
  }
}

/** Fixed-point text, e.g. (18750n, 2) → "187.50". */
export function fixedText(v: bigint, decimals: number): string {
  if (decimals === 0) return v.toString();
  const s = v.toString().padStart(decimals + 1, "0");
  return `${s.slice(0, -decimals)}.${s.slice(-decimals)}`;
}

function priceAgo(v: Values, n: number): bigint {
  if (v.history.length === 0) return v.price;
  return v.history[Math.min(n, v.history.length) - 1];
}
function windowOf(v: Values, n: number): bigint[] {
  return [v.price, ...v.history.slice(0, Math.min(n - 1, v.history.length))];
}

/** The value a slot renders, as (number, decimals). */
export function slotValue(s: Slot, v: Values): [bigint, number] {
  const d = v.priceDecimals;
  switch (s.kind) {
    case "price":
      return [v.price, d];
    case "price_ago":
      return [priceAgo(v, s.n), d];
    case "high":
      return [windowOf(v, s.n).reduce((a, b) => (b > a ? b : a)), d];
    case "low":
      return [windowOf(v, s.n).reduce((a, b) => (b < a ? b : a)), d];
    case "base_pct":
      return [v.basePct, 0];
    case "usdc_pct":
      return [v.usdcPct, 0];
    case "nav":
      return [v.nav, 0];
    case "epoch":
      return [v.epoch, 0];
    case "last_target":
      return [v.lastTarget, 0];
    case "hour":
      return [v.hour, 0];
  }
}

export type Part = { tokens: number[]; slot?: Slot; text?: string };

/** Render a template into parts: literal token runs and rendered slots. */
export function renderParts(template: number[], v: Values, digits: number[], dot: number): Part[] {
  const parts: Part[] = [];
  let lit: number[] = [];
  for (const t of template) {
    const s = slotFromToken(t);
    if (s === undefined) {
      lit.push(t);
      continue;
    }
    if (s === null) throw new Error(`unknown slot token ${t}`);
    if (lit.length) parts.push({ tokens: lit });
    lit = [];
    const [n, dec] = slotValue(s, v);
    const out: number[] = [];
    renderFixed(n, dec, digits, dot, out);
    parts.push({ tokens: out, slot: s, text: fixedText(n, dec) });
  }
  if (lit.length) parts.push({ tokens: lit });
  return parts;
}

export function renderPrompt(template: number[], v: Values, digits: number[], dot: number): number[] {
  return renderParts(template, v, digits, dot).flatMap((p) => p.tokens);
}

export function maxRenderedLen(template: number[]): number {
  return template.reduce((n, t) => n + (t >= SLOT_MARK ? MAX_SLOT_TOKENS : 1), 0);
}
