import "server-only";
import { decode } from "./tokenizer";

// Llama 4 chat format for one system + one user message, with the generation prompt.
export const HEAD = (system: string) => `<|begin_of_text|><|header_start|>system<|header_end|>\n\n${system.trim()}<|eot|><|header_start|>user<|header_end|>\n\n`;
export const TAIL = "<|eot|><|header_start|>assistant<|header_end|>\n\n";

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
