import { proofBlobUrl, proofPublished } from "@/lib/proofs";

/** A published FlashProve proof by its sha256 (the hash stored on-chain with each decision). */
export async function GET(_req: Request, ctx: RouteContext<"/proofs/[sha]">) {
  const sha = (await ctx.params).sha.toLowerCase().replace(/\.proof$/, "");
  if (!/^[0-9a-f]{64}$/.test(sha)) return Response.json({ error: "not a sha256 (64 hex characters)" }, { status: 400 });
  if (!(await proofPublished(sha)))
    return Response.json({ error: "no published proof with this sha256 (simulated proofs are never published)" }, { status: 404 });
  return Response.redirect(`${proofBlobUrl(sha)}?download=1`, 302);
}
