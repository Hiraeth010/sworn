import { buildTemplate } from "@/lib/template";

/** Turn strategy text into the template the vault program stores, and check it. */
export async function POST(req: Request) {
  let body: { system?: string; user?: string; answers?: { text: string; pct: number }[]; priceDecimals?: number };
  try {
    body = await req.json();
  } catch {
    return Response.json({ error: "bad JSON" }, { status: 400 });
  }
  const priceDecimals = Number(body.priceDecimals ?? 2);
  if (!Number.isInteger(priceDecimals) || priceDecimals < 0 || priceDecimals > 12) {
    return Response.json({ error: "priceDecimals must be 0..12" }, { status: 400 });
  }
  if ((body.system?.length ?? 0) + (body.user?.length ?? 0) > 6000) {
    return Response.json({ error: "text too long" }, { status: 400 });
  }
  const out = buildTemplate({
    system: String(body.system ?? ""),
    user: String(body.user ?? ""),
    answers: Array.isArray(body.answers) ? body.answers.slice(0, 32).map((a) => ({ text: String(a.text ?? ""), pct: Number(a.pct) })) : [],
    priceDecimals,
  });
  return Response.json(out);
}
