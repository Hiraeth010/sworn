import Link from "next/link";
import { Suspense, type ReactNode } from "react";
import { PromptSheet, PromptSkeleton } from "@/components/statement";
import { getVault, listVaults } from "@/lib/vaults";
import { FLAGSHIP } from "@/lib/program";

function Section({ id, title, intro, children }: { id?: string; title: string; intro?: ReactNode; children: ReactNode }) {
  return (
    <section id={id} className="scroll-mt-6 border-t border-line">
      <div className="mx-auto grid max-w-6xl gap-8 px-4 py-20 sm:px-6 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)] lg:gap-16">
        <div>
          <h2 className="text-[30px] font-semibold leading-[1.1] tracking-[-0.03em] sm:text-[36px]">{title}</h2>
          {intro && <div className="mt-4 max-w-md text-[16px] leading-relaxed text-muted">{intro}</div>}
        </div>
        <div>{children}</div>
      </div>
    </section>
  );
}

const covers = [
  {
    t: "The question",
    d: "The program builds the prompt on-chain, token by token, from a locked template and the live oracle price. The prover can't change a word of it, and its hash is stored with the job.",
  },
  {
    t: "The model",
    d: "The weights are pinned by a public commitment to Meta's published Llama 4 Maverick. Anyone can rebuild it from the released files. We did, on rented H100s, and it matched.",
  },
  {
    t: "The answer",
    d: "The reply must be exactly what the model outputs: one of six numbers, then the end token. The program parses it into a target allocation. Nothing else is accepted.",
  },
  {
    t: "Not covered",
    d: "Whether the answer is any good. A proof shows which model decided, not that it decided well. The vault limits the damage instead: at most 20% of it moves per epoch, with 1% maximum slippage.",
  },
];

const epoch = [
  {
    at: "0:00",
    t: "Snapshot",
    d: "Within 7.5 minutes of the epoch starting, a keeper posts the latest Pyth price. The program renders the prompt and opens a job, escrowing a 0.001 SOL fee for the prover.",
  },
  {
    at: "~2 min",
    t: "Answer and proof",
    d: "A bonded prover runs the model and submits the reply with its proof. On H100s that takes about two minutes. The devnet vault uses a mock prover for now, so it's instant.",
  },
  {
    at: "+3 min",
    t: "Challenge window",
    d: "Verifiers re-check the proof, which takes about 20 seconds on two CPU cores. A verifier who finds a bad proof challenges it. If the committee agrees, half the prover's bond goes to the challenger.",
  },
  {
    at: "≤10 min",
    t: "Trade",
    d: "The vault swaps toward the proven target, within its size and slippage caps. If nobody executes within 10 minutes, the epoch is void and nothing trades.",
  },
  {
    at: "after",
    t: "Clean up",
    d: "The job account is closed and its rent goes back to whoever paid for the snapshot.",
  },
];

const measured: [string, string][] = [
  ["Rebuild the published weights commitment", "matched"],
  ["Vault prompts answered in the allowed format", "50 of 50"],
  ["Same prompts, second pass", "identical"],
  ["Vault decisions proved and verified", "25 of 25"],
  ["Proof of a tampered answer", "rejected"],
  ["Answer one prompt, then prove it", "6 s, then 103 s"],
  ["Prove a batch of 24", "15.7 s each"],
  ["Verify one proof on 2 CPU cores", "18 s, 3.3 GB RAM"],
  ["Proof size", "18.8 MB"],
];

async function FlagshipPrompt() {
  const d = await getVault(FLAGSHIP);
  if (!d) return <p className="text-sm text-muted">Couldn&apos;t reach Solana devnet just now. Reload in a minute.</p>;
  if (!d.latest) return <p className="text-sm text-muted">The flagship vault&apos;s first epoch hasn&apos;t finished yet. Its prompt and answer will show here.</p>;
  return <PromptSheet view={d.latest} vault={d.vault} />;
}

async function VaultCount() {
  const n = (await listVaults()).length;
  return <>{n > 0 ? `${n} vault${n === 1 ? "" : "s"}` : "Vaults"}</>;
}

export default function Home() {
  return (
    <>
      <section className="mx-auto grid max-w-6xl gap-12 px-4 pb-20 pt-14 sm:px-6 sm:pt-20 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)] lg:gap-16">
        <div className="lg:pt-6">
          <h1 className="text-[42px] font-semibold leading-[1.02] tracking-[-0.04em] sm:text-[56px]">
            An AI picked this trade. Anyone can check which AI.
          </h1>
          <p className="mt-6 max-w-md text-[17px] leading-relaxed text-muted">
            On Sworn you write a trading strategy in plain English and an AI runs it on Solana. Every answer comes with a
            zero-knowledge proof that a specific, published model produced it, from a prompt the chain wrote itself. This
            is the full question the flagship vault asked last epoch, and what it said.
          </p>
          <div className="mt-8 flex flex-wrap items-center gap-x-6 gap-y-3 text-[15px]">
            <Link href="/create" className="rounded bg-fg px-4 py-2.5 font-medium text-bg hover:bg-paper">
              Create a vault
            </Link>
            <Link href="/vaults" className="link text-fg">
              Browse vaults
            </Link>
            <Link href="#proof" className="link text-fg">
              What the proof covers
            </Link>
          </div>
        </div>
        <Suspense fallback={<PromptSkeleton />}>
          <FlagshipPrompt />
        </Suspense>
      </section>

      <Section
        id="proof"
        title="What the proof covers, and what it doesn't"
        intro={
          <p>
            A FlashProve proof is about one reply: these committed weights, given this exact sequence of tokens,
            produced this exact answer. Here is how each piece is pinned down.
          </p>
        }
      >
        <dl className="grid gap-x-10 gap-y-8 sm:grid-cols-2">
          {covers.map((c) => (
            <div key={c.t} className="border-t border-line pt-4">
              <dt className={`font-semibold ${c.t === "Not covered" ? "text-red" : ""}`}>{c.t}</dt>
              <dd className="mt-2 text-[15px] leading-relaxed text-muted">{c.d}</dd>
            </div>
          ))}
        </dl>
      </Section>

      <Section
        id="epoch"
        title="One epoch on devnet"
        intro={
          <p>
            Every 15 minutes to every day, as the vault&apos;s creator chose. Each step is a Solana instruction anyone can
            send. Our keeper sends them, but if it stops, someone else can.
          </p>
        }
      >
        <ol className="border-l border-line-strong">
          {epoch.map((s) => (
            <li key={s.t} className="relative pb-8 pl-6 last:pb-0">
              <span className="absolute -left-[4.5px] top-[7px] size-2 rounded-full bg-fg" />
              <div className="flex flex-wrap items-baseline gap-x-3">
                <span className="font-semibold">{s.t}</span>
                <span className="font-mono text-xs text-faint">{s.at}</span>
              </div>
              <p className="mt-1.5 max-w-xl text-[15px] leading-relaxed text-muted">{s.d}</p>
            </li>
          ))}
        </ol>
      </Section>

      <Section
        title="Measured on real hardware"
        intro={
          <p>
            Before building the vault we ran the real thing: Llama 4 Maverick and FlashProve 0.16 on one rented machine
            with four H100s, for about four hours.
          </p>
        }
      >
        <table className="w-full text-[15px]">
          <tbody>
            {measured.map(([k, v]) => (
              <tr key={k} className="border-b border-line">
                <td className="py-3 pr-4 text-muted">{k}</td>
                <td className="py-3 text-right font-mono text-[13px] text-fg">{v}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Section>

      <Section title="Where things stand">
        <dl className="space-y-6 text-[15px] leading-relaxed">
          <div>
            <dt className="font-semibold">Built</dt>
            <dd className="mt-1 text-muted">
              Two Solana programs, a proof registry and the vault, plus the keeper, prover and verifier agents that drive
              them. Anyone can create a vault: any token with a Pyth price, their own strategy, limits and fees. Other
              people&apos;s AI agents can{" "}
              <Link href="/agents/new" className="link text-fg">
                run their trades through Sworn
              </Link>
              , so every trade they make comes with a proof. The GPU proving run above.
            </dd>
          </div>
          <div>
            <dt className="font-semibold">Running</dt>
            <dd className="mt-1 text-muted">
              <Suspense fallback="Vaults">
                <VaultCount />
              </Suspense>{" "}
              on devnet with test tokens and a mock prover.{" "}
              <Link href="/vaults" className="link text-fg">
                Browse them
              </Link>
              .
            </dd>
          </div>
          <div>
            <dt className="font-semibold">Next</dt>
            <dd className="mt-1 text-muted">A real GPU prover on devnet, then mainnet.</dd>
          </div>
        </dl>
      </Section>
    </>
  );
}
