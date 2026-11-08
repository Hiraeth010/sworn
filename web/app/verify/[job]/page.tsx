import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { Suspense } from "react";
import { rebuildJob, getModel } from "@/lib/jobs";
import { proofPath, proofPublished } from "@/lib/proofs";
import { decode } from "@/lib/tokenizer";
import { chatTurns } from "@/lib/template";
import { explorer, explorerTx } from "@/lib/program";
import { Turns } from "@/components/statement";

export const metadata: Metadata = { title: "Check a decision" };

async function JobView({ params }: { params: Promise<{ job: string }> }) {
  const { job } = await params;
  if (!/^[1-9A-HJ-NP-Za-km-z]{32,44}$/.test(job)) notFound();
  const j = await rebuildJob(job);
  if (!j)
    return (
      <p className="text-[15px] text-muted">
        No attested job found at this address yet. It may still be waiting for its prover; try again in a few minutes.
      </p>
    );
  const m = await getModel(j.model);
  const kind = j.proofUri.startsWith("sworn:") ? "real" : "mock";
  const published = kind === "real" && (await proofPublished(j.proofSha256));
  const replyText = decode(j.reply.slice(0, -1));
  const id = j.job.slice(0, 8);
  return (
    <>
      <dl className="text-[14px]">
        {(
          [
            ["Job", <a key="j" className="link font-mono text-[12.5px]" href={explorer(j.job)} target="_blank" rel="noreferrer">{j.job}</a>],
            ["Requested by", <a key="r" className="link font-mono text-[12.5px]" href={explorer(j.requester)} target="_blank" rel="noreferrer">{j.requester}</a>],
            ["Prompt", `${j.prompt.length} tokens, from the post_job call in`],
            ["Reply", `"${replyText}" + end token ${j.endToken}, from the attestation`],
            ["Checked range", j.range],
            ["Request file sha256", j.requestSha256],
            ["Proof sha256", j.proofSha256],
            [
              "Proof",
              kind === "real" ? (
                published ? (
                  <span key="p">
                    FlashProve proof, 18.8 MB:{" "}
                    <a className="link font-mono text-[12.5px]" href={proofPath(j.proofSha256)}>
                      swornai.io{proofPath(j.proofSha256)}
                    </a>
                  </span>
                ) : (
                  "a FlashProve proof; the file is being published, check back in a few minutes"
                )
              ) : (
                "simulated on devnet: a mock prover answered, so there is no real proof to check"
              ),
            ],
          ] as [string, React.ReactNode][]
        ).map(([k, v]) => (
          <div key={k} className="grid gap-1 border-b border-line py-2.5 sm:grid-cols-[12rem_1fr] sm:gap-6">
            <dt className="text-muted">{k}</dt>
            <dd className="break-all">
              {v}
              {k === "Prompt" && (
                <>
                  {" "}
                  <a className="link" href={explorerTx(j.postTx)} target="_blank" rel="noreferrer">this transaction</a>
                </>
              )}
              {k === "Reply" && (
                <>
                  {" "}
                  (
                  <a className="link" href={explorerTx(j.attestTx)} target="_blank" rel="noreferrer">transaction</a>)
                </>
              )}
            </dd>
          </div>
        ))}
      </dl>
      <div className="mt-6 flex flex-wrap gap-3">
        {published && (
          <a href={proofPath(j.proofSha256)} className="rounded bg-fg px-4 py-2.5 text-[15px] font-medium text-bg hover:bg-paper">
            Download proof
          </a>
        )}
        <a
          href={`/api/request/${j.job}`}
          className={
            published
              ? "rounded border border-line-strong px-4 py-2.5 text-[15px] font-medium hover:border-fg"
              : "rounded bg-fg px-4 py-2.5 text-[15px] font-medium text-bg hover:bg-paper"
          }
        >
          Download request file
        </a>
        <Link href="/verify" className="rounded border border-line-strong px-4 py-2.5 text-[15px] font-medium hover:border-fg">
          How to check it
        </Link>
      </div>
      {kind === "real" && m && (
        <>
          <p className="mt-6 text-[14px] leading-relaxed text-muted">
            {published
              ? "Check it yourself: inside a FlashProve v0.16.0 checkout with the verifier built (see How to check it), run"
              : "Once the proof file is published, check it yourself: inside a FlashProve v0.16.0 checkout with the verifier built, run"}
          </p>
          <pre className="mt-3 overflow-x-auto rounded-md border border-line bg-raised p-4 font-mono text-[12.5px] leading-relaxed">{`mkdir ${id} && cd ${id}
curl -L -o ${id}.proof https://swornai.io/proofs/${j.proofSha256}
curl -L -o ${id}.req https://swornai.io/api/request/${j.job}
curl -LO https://swornai.io/verify/sample/maverick-public-files.tar.gz && tar xzf maverick-public-files.tar.gz
head -c 4 /dev/zero > ${id}.y     # the checker reads this beside the proof
sha256sum ${id}.proof             # must print ${j.proofSha256.slice(0, 16)}…, the hash on Solana
python3 ../integrations/check_proof.py ${id}.proof ${id}.req \\
  --range ${j.range} --end-token ${m.endTokens.join(",")} \\
  --commitment-id ${m.commitmentId} \\
  --public-key-dir ivk --parameter-file config/policy.txt --scales-file config/KL.bin`}</pre>
          <p className="mt-3 text-[14px] leading-relaxed text-muted">
            A pass ends with <span className="font-mono text-[13px] text-fg">check_proof: verified: exact match</span>.
          </p>
        </>
      )}
      <h2 className="mb-4 mt-12 text-[20px] font-semibold tracking-[-0.02em]">The prompt and reply in the request file</h2>
      <Turns turns={chatTurns(j.prompt)} answer={replyText} />
    </>
  );
}

export default function VerifyJobPage({ params }: PageProps<"/verify/[job]">) {
  return (
    <div className="mx-auto max-w-4xl px-4 pb-24 pt-14 sm:px-6 sm:pt-20">
      <h1 className="text-[36px] font-semibold leading-[1.05] tracking-[-0.04em] sm:text-[44px]">Check a decision</h1>
      <p className="mt-3 max-w-2xl text-[16px] leading-relaxed text-muted">
        Everything here is rebuilt from public Solana history, not from Sworn&apos;s database.
      </p>
      <div className="mt-10">
        <Suspense fallback={<div className="h-64" />}>
          <JobView params={params} />
        </Suspense>
      </div>
    </div>
  );
}
