import "server-only";
import { encode, decode, digitTable } from "./tokenizer";
import { parseSlotName, renderParts, renderPrompt, slotToken, maxRenderedLen, slotName, WINDOW, HISTORY, type Values, type Slot } from "./render";

// Llama 4 chat format for one system + one user message, with the generation prompt.
export const HEAD = (system: string) => `<|begin_of_text|><|header_start|>system<|header_end|>\n\n${system.trim()}<|eot|><|header_start|>user<|header_end|>\n\n`;
export const TAIL = "<|eot|><|header_start|>assistant<|header_end|>\n\n";
export const MAX_ANSWER_TOKENS = 4;
export const MAX_ANSWERS = 16;

export type TemplateInput = {
  system: string;
  user: string;
  answers: { text: string; pct: number }[];
  priceDecimals: number;
};

export type BuiltTemplate = {
  ok: boolean;
  errors: string[];
  template: number[];
  answers: { tokens: number[]; pct: number }[];
  maxReply: number;
  worstLen: number;
  slots: string[];
  /** The prompt rendered with sample values, as chat turns with slot values marked. */
  sample: { role: string; parts: { text: string; slot?: string }[] }[];
};

const SPECIAL = /<\|[^|]*\|>/;

function randomValues(rng: () => number, priceDecimals: number): Values {
  const r = (n: number) => BigInt(Math.floor(rng() * n));
  const price = () => r(10 ** Math.min(priceDecimals + 6, 15)) + 1n;
  const histLen = Math.floor(rng() * (HISTORY + 1));
  const base = Number(r(101));
  return {
    price: price(),
    priceDecimals,
    history: Array.from({ length: histLen }, price),
    basePct: BigInt(base),
    usdcPct: BigInt(100 - base),
    nav: r(1_000_000_000),
    epoch: r(1_000_000) + 1n,
    lastTarget: r(101),
    hour: r(24),
  };
}

function seeded(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 2 ** 32;
  };
}

/** Turn strategy text into the template the program stores, and check it renders exactly. */
export function buildTemplate(input: TemplateInput): BuiltTemplate {
  const errors: string[] = [];
  const { digits, dot } = digitTable();
  const system = input.system.trim();
  const user = input.user.trim();
  if (!system) errors.push("Write a system message: who the model is and how it must answer.");
  if (!user) errors.push("Write the strategy (the user message).");
  if (SPECIAL.test(system) || SPECIAL.test(user)) errors.push("Text can't contain chat control tokens like <|eot|>.");
  if (/\{[^}]*\}/.test(system)) errors.push("Inputs like {price} only work in the strategy text, not the system message.");

  // Split the user text into literals and {slots}.
  const chatHead = HEAD(system);
  const pieces: ({ lit: string } | { slot: Slot })[] = [];
  let last = 0;
  const re = /\{([^}]*)\}/g;
  let m: RegExpExecArray | null;
  const used = new Set<string>();
  while ((m = re.exec(user))) {
    if (m.index > last) pieces.push({ lit: user.slice(last, m.index) });
    const s = parseSlotName(m[1]);
    if (!s) errors.push(`Unknown input {${m[1]}}. Use one of the inputs listed below.`);
    else {
      pieces.push({ slot: s });
      used.add(slotName(s));
    }
    last = re.lastIndex;
  }
  if (last < user.length) pieces.push({ lit: user.slice(last) });
  if (used.size === 0 && errors.length === 0) errors.push("Use at least one input, like {price}, or every prompt will be identical.");

  const template: number[] = [];
  let lit = chatHead;
  for (const p of pieces) {
    if ("lit" in p) {
      lit += p.lit;
      continue;
    }
    if (lit) template.push(...encode(lit));
    lit = "";
    template.push(slotToken(p.slot));
  }
  lit += TAIL;
  template.push(...encode(lit));

  // Answers.
  const answers: { tokens: number[]; pct: number }[] = [];
  const seen = new Set<string>();
  if (input.answers.length === 0 || input.answers.length > MAX_ANSWERS) errors.push(`Give between 1 and ${MAX_ANSWERS} allowed answers.`);
  for (const a of input.answers) {
    const text = a.text.trim();
    if (!text) {
      errors.push("An answer is empty.");
      continue;
    }
    if (!Number.isInteger(a.pct) || a.pct < 0 || a.pct > 100) errors.push(`Answer "${text}": the target must be a whole percent from 0 to 100.`);
    const tokens = encode(text);
    if (tokens.length > MAX_ANSWER_TOKENS) errors.push(`Answer "${text}" is ${tokens.length} tokens; keep answers to ${MAX_ANSWER_TOKENS} tokens or fewer (a number or a short word).`);
    if (seen.has(text)) errors.push(`Answer "${text}" is listed twice.`);
    seen.add(text);
    answers.push({ tokens, pct: a.pct });
  }
  const maxReply = Math.max(2, ...answers.map((a) => a.tokens.length + 1));

  const worstLen = maxRenderedLen(template);
  if (worstLen + maxReply > WINDOW) errors.push(`The prompt can reach ${worstLen} tokens; the limit is ${WINDOW - maxReply}. Shorten the text.`);

  // Every rendering must equal how the real tokenizer splits the same text, or the on-chain
  // prompt wouldn't be the text the model was shown. Check many random snapshots.
  if (errors.length === 0) {
    const rng = seeded(42);
    for (let i = 0; i < 40; i++) {
      const v = randomValues(rng, input.priceDecimals);
      const parts = renderParts(template, v, digits, dot);
      const ids = parts.flatMap((p) => p.tokens);
      const text = decode(ids);
      const whole = encode(text);
      if (whole.length !== ids.length || whole.some((x, j) => x !== ids[j])) {
        const at = ids.findIndex((x, j) => x !== whole[j]);
        const ctx = decode(ids.slice(Math.max(0, at - 6), at + 4));
        errors.push(`A number next to "${ctx.trim()}" would be split differently by the model's tokenizer. Put a space or punctuation between the input and the text around it.`);
        break;
      }
    }
  }

  // A sample to preview.
  const sv: Values = {
    price: 18_750n * 10n ** BigInt(Math.max(0, input.priceDecimals - 2)),
    priceDecimals: input.priceDecimals,
    history: [18_500n, 18_200n, 19_000n].map((p) => p * 10n ** BigInt(Math.max(0, input.priceDecimals - 2))),
    basePct: 40n,
    usdcPct: 60n,
    nav: 1_250n,
    epoch: 7n,
    lastTarget: 40n,
    hour: 14n,
  };
  let sample: BuiltTemplate["sample"] = [];
  try {
    sample = promptParts(template, sv);
  } catch {
    sample = [];
  }
  return { ok: errors.length === 0, errors, template, answers, maxReply, worstLen, slots: [...used], sample };
}

/** Exact prompt text for given template + values, split into chat turns with slot values marked. */
export function promptParts(template: number[], v: Values): { role: string; parts: { text: string; slot?: string }[] }[] {
  const { digits, dot } = digitTable();
  const parts = renderParts(template, v, digits, dot).map((p) => (p.slot ? { text: p.text!, slot: slotName(p.slot) } : { text: decode(p.tokens) }));
  // Split literal text on the chat markers into turns.
  const turns: { role: string; parts: { text: string; slot?: string }[] }[] = [];
  let cur: { role: string; parts: { text: string; slot?: string }[] } | null = null;
  for (const p of parts) {
    if (p.slot) {
      cur?.parts.push(p);
      continue;
    }
    const chunks = p.text.split(/(<\|header_start\|>\w+<\|header_end\|>)/);
    for (const c of chunks) {
      const h = c.match(/^<\|header_start\|>(\w+)<\|header_end\|>$/);
      if (h) {
        cur = { role: h[1], parts: [] };
        turns.push(cur);
        continue;
      }
      const t = c.replace(/<\|begin_of_text\|>|<\|eot\|>/g, "");
      if (t && cur) cur.parts.push({ text: t });
    }
  }
  for (const t of turns) {
    if (t.parts.length) {
      t.parts[0].text = t.parts[0].text.replace(/^\n+/, "");
      const l = t.parts[t.parts.length - 1];
      if (!l.slot) l.text = l.text.replace(/\s+$/, "");
    }
  }
  for (const t of turns) t.parts = t.parts.filter((p) => p.slot || p.text !== "");
  return turns.filter((t) => t.role !== "assistant" || t.parts.length);
}

/** A full chat prompt (token ids) as turns, for prompts an agent wrote itself (no slots). */
export function chatTurns(ids: number[]): { role: string; parts: { text: string }[] }[] {
  const text = decode(ids);
  const turns: { role: string; parts: { text: string }[] }[] = [];
  const re = /<\|header_start\|>(\w+)<\|header_end\|>/g;
  let m: RegExpExecArray | null;
  const marks: { role: string; start: number; end: number }[] = [];
  while ((m = re.exec(text))) marks.push({ role: m[1], start: m.index, end: re.lastIndex });
  marks.forEach((mk, i) => {
    const body = text.slice(mk.end, i + 1 < marks.length ? marks[i + 1].start : text.length).replace(/<\|begin_of_text\|>|<\|eot\|>/g, "").trim();
    if (body) turns.push({ role: mk.role, parts: [{ text: body }] });
  });
  return turns.length ? turns : [{ role: "prompt", parts: [{ text }] }];
}

export { renderPrompt };
