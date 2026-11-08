import type { Metadata } from "next";
import Link from "next/link";
import { Suspense } from "react";
import devnet from "@/lib/devnet.json";
import { getModel } from "@/lib/jobs";
import { explorer } from "@/lib/program";

export const metadata: Metadata = {
  title: "Check a proof yourself",
  description: "Download a decision's request file and proof and check them with FlashProve's own verifier: no trust in Sworn needed.",
};

function Code({ children }: { children: string }) {
  return <pre className="overflow-x-auto rounded-md border border-line bg-raised p-4 font-mono text-[12.5px] leading-relaxed text-fg">{children}</pre>;
}

async function ModelFacts() {
  const m = await getModel(devnet.model);
  if (!m) return <p className="text-muted">Couldn&apos;t read the model account just now.</p>;
  const rows: [string, string][] = [
    ["Commitment ID", m.commitmentId],
    ["Config files hash (policy.txt ‖ KL.bin ‖ layout.txt)", m.configHash],
    ["Public key hash (ivk/key.bin)", m.ivkKeyHash],
    ["End tokens", m.endTokens.join(", ")],
    ["FlashProve version", m.flashprove],
  ];
  return (
    <dl className="text-[14px]">
      {rows.map(([k, v]) => (
        <div key={k} className="grid gap-1 border-b border-line py-2.5 sm:grid-cols-[minmax(0,5fr)_minmax(0,7fr)] sm:gap-6">
          <dt className="text-muted">{k}</dt>
          <dd className="break-all font-mono text-[12.5px]">{v}</dd>
        </div>
      ))}
      <p className="mt-3 text-[13px] text-faint">
        Read from the{" "}
        <a className="link" href={explorer(m.address)} target="_blank" rel="noreferrer">
          model account
        </a>{" "}
        in the proof registry. The commitment ID is FlashProve&apos;s published one for Llama 4 Maverick&apos;s public weights.
      </p>
    </dl>
  );
}

export default function VerifyPage() {
  return (
    <div className="mx-auto max-w-4xl px-4 pb-24 pt-14 sm:px-6 sm:pt-20">
      <h1 className="text-[40px] font-semibold leading-[1.05] tracking-[-0.04em] sm:text-[52px]">Check a proof yourself</h1>
      <p className="mt-4 max-w-2xl text-[17px] leading-relaxed text-muted">
        You don&apos;t have to trust Sworn&apos;s verifier. With FlashProve&apos;s open-source checker, a decision&apos;s request file and
        its proof, you can confirm on your own machine that the committed model produced that exact reply to that exact
        prompt. It takes about 20 seconds on two CPU cores.
      </p>

      <section className="mt-12 space-y-4 border-t border-line pt-10">
        <h2 className="text-[22px] font-semibold tracking-[-0.02em]">1. Build the checker</h2>
        <p className="text-[15px] leading-relaxed text-muted">
          On Linux (g++ 13, Python 3.10+), from{" "}
          <a className="link text-fg" href="https://github.com/anthropics/FlashProve" target="_blank" rel="noreferrer">
            FlashProve
          </a>{" "}
          v0.16.0:
        </p>
        <Code>{`git clone https://github.com/anthropics/FlashProve && cd FlashProve
git checkout v0.16.0
verifier/build.sh`}</Code>
      </section>

      <section className="mt-12 space-y-4 border-t border-line pt-10">
        <h2 className="text-[22px] font-semibold tracking-[-0.02em]">2. Try it on a real proof</h2>
        <p className="text-[15px] leading-relaxed text-muted">
          A vault decision we proved on rented H100s: Llama 4 Maverick answered one of the vault&apos;s prompts, and the proof covers
          its answer and end token (positions 158 and 159).
        </p>
        <ul className="space-y-1.5 text-[14px]">
          <li>
            <a className="link text-fg" href="/verify/sample/request.req">request.req</a> <span className="text-faint">4,104 bytes: prompt, reply, checked range</span>
          </li>
          <li>
            <a className="link text-fg" href="/verify/sample/proof">proof</a> <span className="text-faint">18.8 MB</span>
          </li>
          <li>
            <a className="link text-fg" href="/verify/sample/y">y</a> <span className="text-faint">the next-token file the checker reads beside the proof</span>
          </li>
          <li>
            <a className="link text-fg" href="/verify/sample/maverick-public-files.tar.gz">maverick-public-files.tar.gz</a>{" "}
            <span className="text-faint">6.3 MB: the public key directory and the three config files</span>
          </li>
        </ul>
        <Code>{`mkdir sample && cd sample   # put the four downloads here
tar xzf maverick-public-files.tar.gz
cp proof sample.proof && cp y sample.y
python3 ../integrations/check_proof.py sample.proof request.req \\
  --range 157:159 --end-token 200001,200007,200008 \\
  --commitment-id c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46 \\
  --public-key-dir ivk --parameter-file config/policy.txt --scales-file config/KL.bin`}</Code>
        <p className="text-[15px] leading-relaxed text-muted">
          A pass ends with a line starting <span className="font-mono text-[13px] text-fg">check_proof: verified: exact match</span>. Change one
          answer token in request.req and the same command refuses it.
        </p>
      </section>

      <section className="mt-12 space-y-4 border-t border-line pt-10">
        <h2 className="text-[22px] font-semibold tracking-[-0.02em]">3. Check any decision</h2>
        <p className="text-[15px] leading-relaxed text-muted">
          Every vault epoch and agent decision links to its own check page, with its request file rebuilt from public chain
          history (the prompt from the job&apos;s post, the reply from its attestation) and the proof&apos;s hash. Open a{" "}
          <Link href="/vaults" className="link text-fg">
            vault
          </Link>{" "}
          or an{" "}
          <Link href="/agents" className="link text-fg">
            agent
          </Link>{" "}
          and use the &ldquo;check&rdquo; link on any decision.
        </p>
        <p className="text-[14px] leading-relaxed text-faint">
          On devnet most decisions come from a mock prover, so there is no proof to check: their check pages say so. Decisions
          proven on our GPUs have a Download proof button and the exact commands to check them. Each proof is also at
          swornai.io/proofs/&lt;sha256&gt;, using the proof hash stored on Solana with the decision.
        </p>
      </section>

      <section className="mt-12 space-y-4 border-t border-line pt-10">
        <h2 className="text-[22px] font-semibold tracking-[-0.02em]">What to bring from somewhere other than Sworn</h2>
        <p className="text-[15px] leading-relaxed text-muted">
          The checker is only as good as what you give it. Take the commitment ID and end tokens from the on-chain model account
          (below) or FlashProve&apos;s own publication, never from a file we send. The public key files can come from anyone: the
          checker tests them against the commitment ID itself.
        </p>
        <Suspense fallback={<div className="h-40" />}>
          <ModelFacts />
        </Suspense>
      </section>
    </div>
  );
}
