import { rebuildJob, requestBytes } from "@/lib/jobs";

/** The 4,104-byte FlashProve request file for a registry job, rebuilt from public chain history. */
export async function GET(_req: Request, ctx: RouteContext<"/api/request/[job]">) {
  const { job } = await ctx.params;
  if (!/^[1-9A-HJ-NP-Za-km-z]{32,44}$/.test(job)) return Response.json({ error: "not a Solana address" }, { status: 400 });
  const j = await rebuildJob(job);
  if (!j) return Response.json({ error: "no attested job at this address (yet)" }, { status: 404 });
  const { bytes } = requestBytes(j.prompt, j.reply);
  return new Response(new Uint8Array(bytes), {
    headers: {
      "content-type": "application/octet-stream",
      "content-disposition": `attachment; filename="${job.slice(0, 8)}.req"`,
      "x-request-sha256": j.requestSha256,
      "x-checked-range": j.range,
    },
  });
}
