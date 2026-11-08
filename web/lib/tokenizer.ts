import "server-only";
import fs from "node:fs";
import path from "node:path";
import { Tokenizer } from "@huggingface/tokenizers";

// Llama 4's tokenizer, loaded once per server instance (~28 MB JSON, ~0.4 s).
let tok: Tokenizer | null = null;

export function tokenizer(): Tokenizer {
  if (!tok) {
    const j = JSON.parse(fs.readFileSync(path.join(process.cwd(), "data", "llama4-tokenizer.json"), "utf8"));
    tok = new Tokenizer(j, {});
  }
  return tok;
}

export function encode(text: string): number[] {
  return tokenizer().encode(text, { add_special_tokens: false }).ids;
}

export function decode(ids: number[]): string {
  return tokenizer().decode(ids, { skip_special_tokens: false });
}
