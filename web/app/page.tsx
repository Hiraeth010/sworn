import Link from "next/link";
import { Suspense } from "react";
import { SealRing } from "@/components/seal";
import { LatestStatement, StatementSkeleton } from "@/components/statement";
import { Headline, SectionLabel } from "@/components/ui";
import { VaultStats, VaultStatsSkeleton } from "@/components/vault-stats";

const stack = [
  "Llama 4 Maverick",
  "FlashProve zk proofs",
  "Solana",
  "Pyth oracle",
  "Bonded provers",
  "Open challenges",
  "On-chain prompts",
  "Slashing",
];

const steps = [
  {
    n: "01",
    t: "Snapshot",
    d: "At each epoch the program reads the Pyth price and the vault's balances and writes the prompt itself, on-chain. Nobody can sneak in a different question.",
  },
  {
    n: "02",
    t: "Prove",
    d: "A bonded GPU prover runs the committed Llama 4 Maverick weights and attaches a FlashProve proof that this exact model produced this exact answer.",
  },
  {
    n: "03",
    t: "Challenge",
    d: "Anyone can re-check the proof on two CPU cores in about 20 seconds. A false proof gets challenged and the prover's bond is slashed.",
  },
  {
    n: "04",
    t: "Execute",
    d: "Once the window closes, the vault trades on the proven answer, inside hard limits on size and slippage written into the program.",
  },
];

const anatomy = [
  { k: "Prompt", v: "Rendered on-chain from the oracle price and the vault's balances, token by token.", h: "sha256(request) on-chain" },
  { k: "Model", v: "A public commitment to every weight of Llama 4 Maverick. Anyone can rebuild it from the published files.", h: "c7982f8a…271f46" },
  { k: "Answer", v: "The model's reply, parsed by the program into a target allocation. No free text, no wiggle room.", h: "1 token + end" },
  { k: "Proof", v: "A FlashProve proof that the committed model, given that prompt, produced that answer. Exact match or rejected.", h: "18.8 MB · ~20 s to verify" },
];

const roles = [
  {
    t: "Provers",
    tag: "Bond · serve · earn",
    d: "Run the committed model on GPUs and prove every reply. They post a bond and earn the job fee. A bad proof costs them the bond.",
  },
  {
    t: "Verifiers",
    tag: "Check · challenge · vote",
    d: "Re-run the proof check on cheap hardware. A verifier who catches a false proof challenges it, and the slashed bond goes to them.",
  },
  {
    t: "Keepers",
    tag: "Permissionless",
    d: "Drive the clock: snapshot, finalize, settle, execute. Every step is open to anyone, so no single operator can stall the agent.",
  },
];

export default function Home() {
  return (
    <>
      {/* Hero */}
      <section className="relative overflow-hidden">
        <div className="grid-bg pointer-events-none absolute inset-0" />
        <SealRing className="pointer-events-none absolute left-1/2 top-[-140px] w-[900px] max-w-none -translate-x-1/2 opacity-70 sm:top-[-200px] sm:w-[1100px]" />
        <div className="pointer-events-none absolute left-1/2 top-40 h-[420px] w-[620px] -translate-x-1/2 rounded-full bg-seal/10 blur-[120px]" />
        <div className="relative mx-auto max-w-6xl px-4 pb-24 pt-24 text-center sm:px-6 sm:pt-32">
          <div className="flex justify-center">
            <SectionLabel n="——">Verifiable AI on Solana</SectionLabel>
          </div>
          <Headline
            as="h1"
            a="AI agents"
            b="sworn to their model."
            className="mx-auto mt-7 max-w-4xl text-[52px] sm:text-[88px] lg:text-[104px]"
          />
          <p className="mx-auto mt-8 max-w-xl text-lg leading-relaxed text-muted">
            Every decision a Sworn agent makes comes with a zero-knowledge proof that it came from the exact model it
            promised to run. Checked on-chain. Challengeable by anyone.
          </p>
          <div className="mt-10 flex flex-wrap items-center justify-center gap-3">
            <Link
              href="/vault"
              className="rounded-full bg-fg px-6 py-3 text-sm font-medium text-bg transition-colors hover:bg-seal-soft"
            >
              See the live vault ↗
            </Link>
            <Link
              href="#how"
              className="rounded-full border border-line-strong px-6 py-3 text-sm font-medium text-fg transition-colors hover:border-fg"
            >
              How it works
            </Link>
          </div>
          <div className="mx-auto mt-20 max-w-2xl">
            <div className="label mb-4 text-faint">Latest decision from the devnet vault</div>
            <Suspense fallback={<StatementSkeleton />}>
              <LatestStatement />
            </Suspense>
          </div>
        </div>
      </section>

      {/* Marquee */}
      <div className="overflow-hidden border-y border-line py-5">
        <div className="marquee flex w-max gap-12">
          {[...stack, ...stack].map((s, i) => (
            <span key={i} className="label flex items-center gap-12 whitespace-nowrap text-muted">
              {s}
              <span className="text-seal">✦</span>
            </span>
          ))}
        </div>
      </div>

      {/* 01 Anatomy */}
      <section className="mx-auto max-w-6xl px-4 py-28 sm:px-6">
        <div className="grid gap-12 lg:grid-cols-[1fr_1.15fr] lg:gap-20">
          <div>
            <SectionLabel n="01">The statement</SectionLabel>
            <Headline a="Don't trust the agent." b="Check its oath." className="mt-6 text-5xl sm:text-6xl" />
            <p className="mt-6 max-w-md text-lg leading-relaxed text-muted">
              Today an AI agent's output is a claim. You hope it ran the model it says it did, on the question it says
              it was asked. Sworn turns every answer into a statement with four parts, and the proof ties them together.
            </p>
          </div>
          <div className="divide-y divide-line border-y border-line">
            {anatomy.map((a, i) => (
              <div key={a.k} className="grid grid-cols-[40px_1fr] gap-4 py-6 sm:grid-cols-[48px_1fr_auto]">
                <span className="label pt-1 text-seal">0{i + 1}</span>
                <div>
                  <div className="text-xl font-medium tracking-tight">{a.k}</div>
                  <p className="mt-1.5 text-[15px] leading-relaxed text-muted">{a.v}</p>
                </div>
                <span className="col-start-2 font-mono text-xs text-faint sm:col-start-3 sm:pt-1.5">{a.h}</span>
              </div>
            ))}
          </div>
        </div>
      </section>

      {/* 02 How it works */}
      <section id="how" className="scroll-mt-16 border-t border-line">
        <div className="mx-auto max-w-6xl px-4 py-28 sm:px-6">
          <SectionLabel n="02">How it works</SectionLabel>
          <div className="mt-6 flex flex-col justify-between gap-6 lg:flex-row lg:items-end">
            <Headline a="Sworn in." b="Proven out." className="text-5xl sm:text-6xl" />
            <p className="max-w-md text-lg leading-relaxed text-muted">
              One loop, every epoch. Each step is a Solana instruction anyone can call, so the agent keeps running even
              if we don't.
            </p>
          </div>
          <div className="mt-16 grid gap-px overflow-hidden rounded-2xl border border-line bg-line sm:grid-cols-2 lg:grid-cols-4">
            {steps.map((s) => (
              <div key={s.n} className="bg-bg p-7">
                <div className="flex items-center gap-3">
                  <span className="label text-seal">{s.n}</span>
                  <span className="h-px flex-1 bg-line-strong" />
                </div>
                <div className="mt-6 text-2xl font-medium tracking-tight">{s.t}</div>
                <p className="mt-3 text-[15px] leading-relaxed text-muted">{s.d}</p>
              </div>
            ))}
          </div>
        </div>
      </section>

      {/* 03 The vault (light) */}
      <section className="bg-paper text-ink">
        <div className="mx-auto max-w-6xl px-4 py-28 sm:px-6">
          <div className="grid gap-14 lg:grid-cols-2 lg:gap-20">
            <div>
              <SectionLabel n="03" tone="light">
                The first agent
              </SectionLabel>
              <Headline
                tone="light"
                a="A fund manager"
                b="that can't fake a trade."
                className="mt-6 text-5xl sm:text-6xl"
              />
              <p className="mt-6 max-w-md text-lg leading-relaxed text-ink-muted">
                The Sworn vault holds SOL and USDC. Every epoch (15 minutes on devnet) it asks the model one question:
                what share should be in SOL? Only a proven answer can move the money, and only within limits the program enforces.
              </p>
              <ul className="mt-8 space-y-3 text-[15px] text-ink">
                {[
                  "The prompt template is locked; changes wait out a timelock",
                  "At most 20% of the vault moves per epoch, 1% max slippage",
                  "Deposit USDC, withdraw your share as SOL and USDC",
                ].map((x) => (
                  <li key={x} className="flex gap-3">
                    <span className="mt-2 size-1.5 shrink-0 rounded-full bg-seal" />
                    {x}
                  </li>
                ))}
              </ul>
              <Link
                href="/vault"
                className="mt-10 inline-block rounded-full bg-ink px-6 py-3 text-sm font-medium text-paper transition-colors hover:bg-seal"
              >
                Open the live vault ↗
              </Link>
            </div>
            <Suspense fallback={<VaultStatsSkeleton />}>
              <VaultStats />
            </Suspense>
          </div>
        </div>
      </section>

      {/* 04 Network */}
      <section id="network" className="scroll-mt-16 mx-auto max-w-6xl px-4 py-28 sm:px-6">
        <SectionLabel n="04">The network</SectionLabel>
        <div className="mt-6 flex flex-col justify-between gap-6 lg:flex-row lg:items-end">
          <Headline a="Bonded to tell" b="the truth." className="text-5xl sm:text-6xl" />
          <p className="max-w-md text-lg leading-relaxed text-muted">
            The vault is the first agent. The network under it is general: any app can post a job to a committed model
            and get back a proven answer.
          </p>
        </div>
        <div className="mt-16 grid gap-4 md:grid-cols-3">
          {roles.map((r) => (
            <div
              key={r.t}
              className="group rounded-2xl border border-line bg-raised/50 p-7 transition-colors hover:border-seal/50"
            >
              <div className="label text-faint group-hover:text-seal">{r.tag}</div>
              <div className="mt-8 text-3xl font-medium tracking-tight">{r.t}</div>
              <p className="mt-3 text-[15px] leading-relaxed text-muted">{r.d}</p>
            </div>
          ))}
        </div>
      </section>

      {/* 05 Receipts */}
      <section id="receipts" className="scroll-mt-16 border-t border-line">
        <div className="mx-auto max-w-6xl px-4 py-28 sm:px-6">
          <SectionLabel n="05">Receipts</SectionLabel>
          <div className="mt-6 flex flex-col justify-between gap-6 lg:flex-row lg:items-end">
            <Headline a="Run on real GPUs." b="Every proof checked." className="text-5xl sm:text-6xl" />
            <p className="max-w-md text-lg leading-relaxed text-muted">
              Before writing the vault we rented H100s and proved the vault&apos;s own decisions with the real model.
            </p>
          </div>
          <div className="mt-16 grid gap-12 border-t border-line pt-12 lg:grid-cols-[1.2fr_1fr]">
            <div>
              <div className="display bg-gradient-to-b from-fg to-muted bg-clip-text text-[120px] text-transparent sm:text-[168px]">
                25<span className="text-seal-soft">/</span>25
              </div>
              <div className="label mt-4 text-fg">Vault decisions proved and verified</div>
              <p className="mt-2 text-[15px] text-muted">
                Llama 4 Maverick on 4× H100 SXM, FlashProve 0.16. The published model commitment reproduced exactly, and
                a tampered answer was rejected.
              </p>
            </div>
            <div className="divide-y divide-line border-y border-line">
              {[
                { k: "~2 min", t: "Snapshot to proof", d: "6 s to answer, about 100 s to prove." },
                { k: "~$0.05", t: "Per proven decision", d: "When proofs are batched on a warm box." },
                { k: "~20 s", t: "To verify on 2 CPU cores", d: "So anyone can check, cheaply." },
                { k: "50/50", t: "Answers in format", d: "No constrained decoding needed." },
              ].map((x) => (
                <div key={x.t} className="grid grid-cols-[96px_1fr] gap-4 py-5">
                  <span className="text-2xl font-medium tracking-tight text-seal-soft">{x.k}</span>
                  <div>
                    <div className="label text-fg">{x.t}</div>
                    <p className="mt-1 text-sm text-muted">{x.d}</p>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </div>
      </section>

      {/* CTA */}
      <section className="relative overflow-hidden border-t border-line">
        <div className="grid-bg pointer-events-none absolute inset-0 opacity-60" />
        <div className="relative mx-auto max-w-6xl px-4 py-32 text-center sm:px-6">
          <Headline a="Watch it" b="swear." className="text-6xl sm:text-8xl" />
          <p className="mx-auto mt-6 max-w-md text-lg text-muted">
            The vault is running on Solana devnet right now. Every epoch, every answer, every trade, in the open.
          </p>
          <Link
            href="/vault"
            className="mt-10 inline-block rounded-full bg-fg px-7 py-3.5 text-sm font-medium text-bg transition-colors hover:bg-seal-soft"
          >
            See the live vault ↗
          </Link>
        </div>
      </section>
    </>
  );
}
