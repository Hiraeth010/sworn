import { encode } from "@/lib/tokenizer";
import { HEAD, TAIL } from "@/lib/template";

/**
 * For agents: turn a system message and a user message into the exact token ids of a Llama 4 chat
 * prompt (what the agent posts with write_prompt), and allowed replies into their token ids.
 *   POST { system, user }        -> { ids, count }
 *   POST { answers: ["BUY", ..] } -> { answers: [[ids], ..] }
 */
export async function POST(req: Request) {
  let b: { system?: string; user?: string; answers?: string[] };
  try {
    b = await req.json();
  } catch {
    return Response.json({ error: "bad JSON" }, { status: 400 });
  }
  const special = /<\|[^|]*\|>/;
  if (Array.isArray(b.answers)) {
    if (b.answers.length > 32 || b.answers.some((a) => typeof a !== "string" || a.length > 40 || special.test(a))) {
      return Response.json({ error: "answers: up to 32 short strings" }, { status: 400 });
    }
    return Response.json({ answers: b.answers.map((a) => encode(a.trim())) });
  }
  const system = String(b.system ?? "");
  const user = String(b.user ?? "");
  if (!system.trim() || !user.trim()) return Response.json({ error: "send { system, user }" }, { status: 400 });
  if (special.test(system) || special.test(user)) return Response.json({ error: "text can't contain chat control tokens" }, { status: 400 });
  if (system.length + user.length > 20_000) return Response.json({ error: "text too long" }, { status: 400 });
  const ids = encode(HEAD(system) + user.trim() + TAIL);
  return Response.json({ ids, count: ids.length, fits: ids.length <= 1020 });
}
