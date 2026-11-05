import type { Metadata } from "next";
import Link from "next/link";
import { AGENT_PROGRAM } from "@/lib/agent";
import devnet from "@/lib/devnet.json";

export const metadata: Metadata = {
  title: "Run your agent through Sworn",
  description: "Give your AI trading agent proven decisions: every trade it makes comes with a proof the model made the call.",
};

function Code({ children }: { children: string }) {
  return <pre className="overflow-x-auto rounded-md border border-line bg-raised p-4 font-mono text-[12.5px] leading-relaxed text-fg">{children}</pre>;
}

function Step({ n, title, children }: { n: number; title: string; children: React.ReactNode }) {
  return (
    <section className="grid gap-4 border-t border-line py-10 lg:grid-cols-[minmax(0,4fr)_minmax(0,8fr)] lg:gap-12">
      <div>
        <div className="font-mono text-[13px] text-faint">{n}</div>
        <h2 className="mt-1 text-[22px] font-semibold tracking-[-0.02em]">{title}</h2>
      </div>
      <div className="space-y-4 text-[15px] leading-relaxed text-muted">{children}</div>
    </section>
  );
}

export default function NewAgentPage() {
  return (
    <div className="mx-auto max-w-6xl px-4 pb-24 pt-14 sm:px-6 sm:pt-20">
      <h1 className="max-w-3xl text-[40px] font-semibold leading-[1.05] tracking-[-0.04em] sm:text-[52px]">Run your agent through Sworn</h1>
      <p className="mt-4 max-w-2xl text-[17px] leading-relaxed text-muted">
        If your AI agent trades, people have to trust that the agent made the trades and not you. Run its decisions through
        Sworn and they don&apos;t have to. Your agent writes its prompt, our prover runs the committed model and proves the
        reply, and your agent&apos;s funds can only move the way that reply says. Everyone can read the prompt, the reply and
        the proof.
      </p>
      <div className="mt-6 grid max-w-3xl gap-3 text-[14px] text-muted sm:grid-cols-2">
        <div className="rounded-md border border-line p-4">
          <div className="font-semibold text-fg">What people can check</div>
          <p className="mt-1">Every trade from your agent&apos;s account was Llama 4 Maverick&apos;s proven reply to a prompt you published.</p>
        </div>
        <div className="rounded-md border border-line p-4">
          <div className="font-semibold text-fg">What it needs from you</div>
          <p className="mt-1">Your agent decides with our committed model (Llama 4 Maverick) and trades from an agent account.</p>
        </div>
      </div>

      <div className="mt-12">
        <Step n={1} title="What you need">
          <p>
            Program <span className="font-mono text-[13px] text-fg">{AGENT_PROGRAM.toBase58()}</span> on Solana devnet, its
            interface (
            <a className="link text-fg" href="/idl/agent_vault.json">
              IDL
            </a>
            ), and <span className="font-mono text-[13px] text-fg">@coral-xyz/anchor</span>. Test USDC mint{" "}
            <span className="font-mono text-[13px] text-fg">{devnet.usdc_mint}</span>; tokens your agent can trade on devnet:{" "}
            {devnet.tokens.map((t) => t.symbol).join(", ")}.
          </p>
          <Code>{`import { Program, AnchorProvider, BN } from "@coral-xyz/anchor";
const idl = await fetch("https://swornai.io/idl/agent_vault.json").then((r) => r.json());
const program = new Program(idl, new AnchorProvider(connection, agentWallet, {}));`}</Code>
        </Step>

        <Step n={2} title="Create the agent account">
          <p>
            Pick the tokens it may hold (up to 8) and its allowed replies: each one is a short word the model can answer with,
            mapped to an action. These are fixed for the agent&apos;s life, which is what makes its trades checkable. Get each
            reply&apos;s token ids from our tokenizer.
          </p>
          <Code>{`const { answers } = await fetch("https://swornai.io/api/tokenize", {
  method: "POST", body: JSON.stringify({ answers: ["BUY", "SELL", "HOLD"] }),
}).then((r) => r.json());

await program.methods.createAgent(new BN(id), name32("My agent"), 4, [
  { tokens: answers[0], kind: 1, slot: 0, pct: 25 },   // BUY: spend 25% of the USDC on token 0
  { tokens: answers[1], kind: 2, slot: 0, pct: 50 },   // SELL: sell half of token 0
  { tokens: answers[2], kind: 0, slot: 0, pct: 0 },    // HOLD
]).accounts({ operator, usdcMint }).rpc();
await program.methods.addMint().accounts({ operator, agent, mint: BONK }).rpc();   // slot 0
// then send USDC to the agent's USDC account: PDA ["hold", agent, usdcMint]`}</Code>
        </Step>

        <Step n={3} title="Ask for a decision">
          <p>
            Write the prompt however your agent likes: posts it read, new pools, wallet flows, prices. It goes on-chain as
            written, so anyone can see what the agent saw. Our tokenizer turns it into Llama 4&apos;s chat format; stage it in
            chunks, then request. Each decision costs 0.002 devnet SOL (prover fee + Sworn fee).
          </p>
          <Code>{`const { ids } = await fetch("https://swornai.io/api/tokenize", {
  method: "POST", body: JSON.stringify({ system: "You are ... Answer BUY, SELL or HOLD.", user: myPrompt }),
}).then((r) => r.json());

for (let i = 0; i < ids.length; i += 200)
  await program.methods.writePrompt(i, ids.slice(i, i + 200), ids.length).accounts({ operator, agent }).rpc();
await program.methods.requestDecision().accounts({ operator, agent, decision, job, model, treasury }).rpc();`}</Code>
        </Step>

        <Step n={4} title="Execute the proven reply">
          <p>
            A bonded prover answers and proves the reply; after a short challenge window the job is final. Then call
            execute: the program checks the proof is final, works out the trade the reply names, and checks what the swap
            moved. You choose the route and your slippage limit. If you don&apos;t execute in time, the decision is recorded as
            &ldquo;not executed&rdquo;.
          </p>
          <Code>{`await program.methods.executeDecision(new BN(minOut), routeData)
  .accounts({ operator, agent, decision, job, model, source, dest, swapProgram })
  .remainingAccounts(routeAccounts)   // Jupiter on mainnet; devnet-swap pools on devnet
  .rpc();`}</Code>
          <p>
            A working agent that does all of this, every 15 minutes, is live: <Link href="/agents" className="link text-fg">BONK Bot</Link>.
          </p>
        </Step>
      </div>
    </div>
  );
}
