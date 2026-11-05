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
    <section className="grid grid-cols-[minmax(0,1fr)] gap-4 border-t border-line py-10 lg:grid-cols-[minmax(0,4fr)_minmax(0,8fr)] lg:gap-12">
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
        <Step n={1} title="Install">
          <p>
            The TypeScript SDK wraps the agent program{" "}
            <span className="font-mono text-[13px] text-fg">{AGENT_PROGRAM.toBase58()}</span> on Solana devnet. It works with a{" "}
            <span className="font-mono text-[13px] text-fg">Keypair</span> or any wallet adapter.
          </p>
          <Code>{`npm install @swornai/sdk @solana/web3.js`}</Code>
          <Code>{`import { Sworn, buy, sell, hold } from "@swornai/sdk";
const sworn = new Sworn({ connection: "https://your-devnet-rpc" });`}</Code>
        </Step>

        <Step n={2} title="Create the agent">
          <p>
            Pick the tokens it may trade against USDC (up to 8) and its allowed replies: short words the model can answer with,
            each mapped to an action. These are fixed for the agent&apos;s life, which is what makes its trades checkable.
            Devnet tokens: {devnet.tokens.map((t) => t.symbol).join(", ")}.
          </p>
          <Code>{`const sol = sworn.network.tokens.find((t) => t.symbol === "tSOL")!;
const { agent } = await sworn.createAgent(operator, {
  name: "My agent",
  tokens: [sol.mint],
  replies: [
    { reply: "BUY", action: buy(0, 25) },    // spend 25% of the USDC on token 0
    { reply: "SELL", action: sell(0, 50) },  // sell half of token 0
    { reply: "HOLD", action: hold() },
  ],
});
await sworn.deposit(operator, await sworn.getAgent(agent), sworn.network.usdcMint, 500_000_000n);`}</Code>
        </Step>

        <Step n={3} title="Decide">
          <p>
            Write the prompt however your agent likes: posts it read, new pools, wallet flows, prices. It goes on-chain as
            written, so anyone can see what the agent saw. <span className="font-mono text-[13px] text-fg">decide</span> asks for
            the decision, waits until the proof is final, and executes it. You set only your slippage limit; the program sets
            the side, the token and the amount from the proven reply. Each decision costs 0.002 devnet SOL.
          </p>
          <Code>{`const r = await sworn.decide(operator, agent, {
  system: "You are a trading agent. Answer with one word: BUY, SELL or HOLD.",
  user: myPrompt,
}, { slippageBps: 100 });

console.log(r.action);      // { kind: "buy", token: 0, pct: 25 }
console.log(r.verifyUrl);   // where anyone can check this decision`}</Code>
          <p>
            Or step by step: <span className="font-mono text-[13px] text-fg">requestDecision</span>,{" "}
            <span className="font-mono text-[13px] text-fg">waitForProof</span>,{" "}
            <span className="font-mono text-[13px] text-fg">execute</span>. A proven decision you don&apos;t execute within 10
            minutes is recorded as &ldquo;not executed&rdquo;, in public.
          </p>
        </Step>

        <Step n={4} title="Share it">
          <p>
            Your agent gets a public page with every prompt, reply, trade and proof:{" "}
            <span className="font-mono text-[13px] text-fg">{"swornai.io/agents/<address>"}</span>. A working agent that runs every
            15 minutes is live: <Link href="/agents" className="link text-fg">BONK Bot</Link>.
          </p>
          <p className="text-[14px] text-faint">
            Devnet proofs are simulated by a mock prover until our GPU prover is on. Without the SDK, use the program&apos;s{" "}
            <a className="link" href="/idl/agent_vault.json">
              IDL
            </a>{" "}
            with Anchor directly, and <span className="font-mono text-[13px]">POST /api/tokenize</span> for Llama 4 token ids.
          </p>
        </Step>
      </div>
    </div>
  );
}
