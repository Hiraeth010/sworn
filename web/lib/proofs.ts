import "server-only";

// Real proofs are published to the site's Vercel Blob store by web/scripts/upload-proofs.mts,
// content-addressed: proofs/<sha256>.proof. Served to people as https://swornai.io/proofs/<sha256>.
export const PROOF_BLOB_BASE = "https://3pknysywemaasova.public.blob.vercel-storage.com";

export const proofBlobUrl = (sha: string) => `${PROOF_BLOB_BASE}/proofs/${sha}.proof`;
export const proofPath = (sha: string) => `/proofs/${sha}`;

/** Whether a proof file has been published yet (a plain CDN HEAD request, no Blob API call). */
export async function proofPublished(sha: string): Promise<boolean> {
  if (!/^[0-9a-f]{64}$/.test(sha)) return false;
  try {
    const r = await fetch(proofBlobUrl(sha), { method: "HEAD" });
    return r.ok;
  } catch {
    return false;
  }
}
