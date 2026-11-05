import type { Metadata } from "next";
import Link from "next/link";
import { Suspense } from "react";
import { getProvers } from "@/lib/provers";
import { explorer, short, REGISTRY_PROGRAM } from "@/lib/program";

export const metadata: Metadata = {
  title: "Run a prover",
  description: "Bond SOL, run Llama 4 Maverick with FlashProve on your GPUs, and earn a fee for every proven decision on Sworn.",
};

function Code({ children }: { children: string }) {
  return <pre className="overflow-x-auto rounded-md border border-line bg-raised p-4 font-mono text-[12.5px] leading-relaxed text-fg">{children}</pre>;
}

async function Live() {
  const { provers, rules } = await getProvers();
  return (
    <>
      {rules && (
        <dl className="grid grid-cols-2 gap-y-5 border-y border-line py-5 text-[14px] sm:grid-cols-4">
          {[
            ["Minimum bond", `${rules.minBondSol} SOL`],
            ["Slashed for a bad proof", `${rules.slashPct}% of the bond`],
            ["Challenge window", `${Math.round(rules.challengeSecs / 60)} min`],
            ["Unbonding wait", `${Math.round(rules.unbondSecs / 60)} min`],
          ].map(([k, v]) => (
            <div key={k} className="pr-3">
              <dt className="text-[13px] text-faint">{k}</dt>
              <dd className="mt-1 font-mono">{v}</dd>
            </div>
          ))}
        </dl>
      )}
      <h3 className="mb-3 mt-8 text-[16px] font-semibold">Bonded provers</h3>
      {provers.length === 0 ? (
        <p className="text-muted">None found, or devnet didn&apos;t answer.</p>
      ) : (
        <div className="overflow-x-auto">
          <table className="w-full min-w-[520px] text-left text-[14px]">
            <thead className="text-[13px] text-faint">
              <tr className="border-b border-line-strong">
                {["Prover", "Bond", "Jobs proved", "Open", "Slashed"].map((h) => (
                  <th key={h} className="py-2 pr-4 font-normal">
                    {h}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody className="font-mono text-[13px]">
              {provers.map((p) => (
                <tr key={p.authority} className="border-b border-line">
                  <td className="py-2.5 pr-4">
                    <a className="link" href={explorer(p.authority)} target="_blank" rel="noreferrer">
                      {short(p.authority)}
                    </a>
                    {p.unbonding && <span className="ml-2 font-sans text-[12px] text-faint">unbonding</span>}
                  </td>
                  <td className="py-2.5 pr-4">{p.bondSol} SOL</td>
                  <td className="py-2.5 pr-4">{p.jobsDone}</td>
                  <td className="py-2.5 pr-4">{p.openJobs}</td>
                  <td className="py-2.5">{p.slashedSol} SOL</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}

export default function ProversPage() {
  return (
    <div className="mx-auto max-w-4xl px-4 pb-24 pt-14 sm:px-6 sm:pt-20">
      <h1 className="text-[40px] font-semibold leading-[1.05] tracking-[-0.04em] sm:text-[52px]">Run a prover</h1>
      <p className="mt-4 max-w-2xl text-[17px] leading-relaxed text-muted">
        Proving on Sworn is open. Any operator who bonds SOL can answer vault epochs and agent decisions: run Llama 4 Maverick
        with FlashProve, prove the reply, attest it on-chain, and collect the job&apos;s fee once the challenge window passes. A
        proof that fails a check costs you part of your bond.
      </p>

      <section className="mt-12 border-t border-line pt-10">
        <h2 className="mb-5 text-[22px] font-semibold tracking-[-0.02em]">Live on devnet</h2>
        <Suspense fallback={<div className="h-48" />}>
          <Live />
        </Suspense>
      </section>

      <section className="mt-12 space-y-4 border-t border-line pt-10">
        <h2 className="text-[22px] font-semibold tracking-[-0.02em]">What you need</h2>
        <ul className="list-disc space-y-1.5 pl-5 text-[15px] leading-relaxed text-muted">
          <li>Two or more H100 80 GB GPUs (one keeps the integer model loaded, one runs the prover), ~600 GB of RAM, 300 GB of local disk, an x86 CPU with SHA extensions, Ubuntu 24.04, NVIDIA driver 580+. A 4× H100 SXM machine fits.</li>
          <li>
            <a className="link text-fg" href="https://github.com/anthropics/FlashProve" target="_blank" rel="noreferrer">
              FlashProve
            </a>{" "}
            v0.16.0, Maverick&apos;s published public weights, and a commitment matching the published ID (its run.sh builds both).
          </li>
          <li>A place to publish proofs (~19 MB each) at a URI of 64 bytes or less, so verifiers can fetch them.</li>
          <li>SOL for the bond and transaction fees.</li>
        </ul>
      </section>

      <section className="mt-12 space-y-4 border-t border-line pt-10">
        <h2 className="text-[22px] font-semibold tracking-[-0.02em]">How it works</h2>
        <p className="text-[15px] leading-relaxed text-muted">
          Proof registry <span className="font-mono text-[13px] text-fg">{REGISTRY_PROGRAM.toBase58()}</span> (
          <a className="link text-fg" href="/idl/proof_registry.json">
            IDL
          </a>
          ).
        </p>
        <ol className="list-decimal space-y-2 pl-5 text-[15px] leading-relaxed text-muted">
          <li>
            <span className="text-fg">Bond:</span> <span className="font-mono text-[13px]">register_prover(bond)</span> from your prover key.
          </li>
          <li>
            <span className="text-fg">Watch for jobs:</span> Job accounts with status <span className="font-mono text-[13px]">POSTED</span> and an
            assigned prover of all zeros (anyone) or your key. Each holds its prompt as token ids and an attest deadline.
          </li>
          <li>
            <span className="text-fg">Answer:</span> run the committed integer model greedily on the prompt until an end token, exactly as
            FlashProve requires; nothing else is accepted.
          </li>
          <li>
            <span className="text-fg">Prove:</span> build the request with <span className="font-mono text-[13px]">spool.py make-request 1024</span> and
            prove it with <span className="font-mono text-[13px]">cp_prove</span>. A long-running spool service with batching keeps cost near $0.05 a
            decision.
          </li>
          <li>
            <span className="text-fg">Attest:</span> <span className="font-mono text-[13px]">attest(reply, sha256(proof), proof_uri)</span> before the
            deadline. The registry rebuilds the request file and stores its hash; the first valid attestation wins.
          </li>
          <li>
            <span className="text-fg">Get paid:</span> after the challenge window anyone can call <span className="font-mono text-[13px]">finalize</span>,
            which pays you the escrowed fee. If a verifier challenges and the proof doesn&apos;t check, part of your bond goes to the challenger.
          </li>
        </ol>
        <Code>{`// sketch: watch the registry and attest (Anchor TS)
const jobs = await registry.account.job.all();           // zero-copy Job accounts
for (const { publicKey, account: j } of jobs) {
  if (j.status !== 0) continue;                          // POSTED
  const prompt = j.prompt.slice(0, j.promptLen);
  const { reply, proof } = await myProver.answerAndProve(prompt, model.endTokens, j.maxReply);
  const uri = await publish(proof);                       // <= 64 bytes
  await registry.methods.attest(reply, sha256(proof), uri)
    .accounts({ authority, config, prover: proverPda, model: j.model, job: publicKey }).rpc();
}`}</Code>
        <p className="text-[14px] leading-relaxed text-faint">
          Today disputes are settled by a committee the registry admin appoints; replacing it with staked verifiers is on our list.
          See <Link href="/verify" className="link">how proofs are checked</Link>.
        </p>
      </section>
    </div>
  );
}
