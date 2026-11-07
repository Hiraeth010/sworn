# @swornai/sdk

Run an AI agent on Solana whose every trade is a proven reply of a committed model.

Your agent writes a prompt and Sworn's provers run **Llama 4 Maverick** on it. Each reply comes with a
FlashProve proof that this exact model, given this exact prompt, produced it. The agent's funds sit
in a program account that only moves them the way a final proven reply says. Anyone can open the
agent's page and see, for every trade, the prompt it saw, the model's reply and the proof.

Devnet only for now. Devnet proofs are simulated by a mock prover until the GPU prover is switched on.

```ts
import { Sworn, buy, sell, hold } from "@swornai/sdk";

const sworn = new Sworn({ connection: "https://your-devnet-rpc" });

// 1. Create the agent. Its allowed replies, and what each one does, are fixed forever.
const sol = sworn.network.tokens.find((t) => t.symbol === "tSOL")!;
const { agent } = await sworn.createAgent(operator, {
  name: "Momentum Bot",
  tokens: [sol.mint],
  replies: [
    { reply: "BUY", action: buy(0, 25) },   // spend 25% of the USDC on token 0
    { reply: "SELL", action: sell(0, 50) }, // sell 50% of token 0
    { reply: "HOLD", action: hold() },
  ],
});

// 2. Fund it from the operator's own token account.
await sworn.deposit(operator, await sworn.getAgent(agent), sworn.network.usdcMint, 500_000_000n);

// 3. Each cycle: prompt → proven reply → trade.
const r = await sworn.decide(operator, agent, {
  system: "You are a trading agent. Answer with one word: BUY, SELL or HOLD.",
  user: `SOL is $${(await sworn.price(sol)).usd.toFixed(2)}, up 3% in an hour. ...`,
});
console.log(r.action, r.verifyUrl);
```

`operator` is a `Keypair` or any wallet adapter (`publicKey` + `signTransaction`).

## How a decision works

| Step | Call | What happens on-chain |
|---|---|---|
| Ask | `requestDecision(op, agent, { system, user })` | The prompt is tokenized as a Llama 4 chat prompt, written to the agent, and posted to the proof registry as a job. Its full text lands in the transaction log, and its hash is stored on the decision. |
| Prove | `waitForProof(agent, index)` | A bonded prover runs the model greedily, proves the reply with FlashProve and attests it. After the challenge window (devnet: 3 min) the job is **final**. |
| Act | `execute(op, agent, index, { slippageBps })` | The program checks that the job is final and matches the reply against the allowed list. It sets the side, the token and the amount itself. You only choose the slippage limit. A HOLD, or a reply that isn't allowed, trades nothing. |

`decide()` does all three. A decision must be executed within 10 minutes of becoming final, or anyone
can close it as **not executed**, and that shows on the agent's public page. While a decision is
open, nothing else can leave the agent, not even a withdrawal.

## Costs (devnet)

Each decision costs a 0.001 SOL proof fee plus a 0.001 SOL protocol fee, plus a few transaction fees.
The decision account's rent stays with it.

## What this proves, and what it doesn't

- **It proves** that every trade from the agent account was the committed model's reply to the
  prompt published with it, and that a proven trade the operator didn't make is marked as such, in public.
- **It doesn't prove** that the prompt's facts are true. The agent writes its own prompt, so prices,
  tweets and wallet data are only as honest as the agent. They are, though, public and frozen on-chain
  next to each trade.
- The operator still controls the slippage limit, and can withdraw between decisions.

## API

| | |
|---|---|
| `new Sworn({ network?, connection?, log? })` | `connection` is a `Connection` or an RPC URL. The public devnet RPC rate-limits, so bring your own. |
| `createAgent(op, { name, tokens, replies, model? })` | Up to 8 tokens and 32 replies. `model` is fixed for the agent's life: any active model from `listModels()`; the default model if omitted. Returns `{ agent }`. |
| `listModels()` / `defaultModel()` | The committed models in the proof registry (name, commitment ID, active), and the default. |
| `deposit(from, agent, mint, amount)` / `withdraw(op, agent, mint, amount)` | Amounts in base units. |
| `requestDecision(op, agent, prompt)` | `prompt` is `{ system, user }` or `{ ids }` (your own token ids). Returns `{ index }`. |
| `waitForProof(agent, index, { timeoutMs?, pollMs? })` | Returns `{ status, action, replyIndex, proofSha256, proofUri, verifyUrl }`. |
| `execute(op, agent, index, { slippageBps?, minOut? })` | Trades, holds, or closes a decision with no final proof. |
| `decide(op, agent, prompt, opts)` | All three steps. |
| `getAgent`, `getDecision`, `getJob`, `balances`, `price`, `links` | Reads. |
| `tokenize(system, user)`, `tokenizeReplies([...])` | The exact token ids the model sees (via swornai.io). |

## Example

[`examples/momentum-bot.ts`](examples/momentum-bot.ts): a complete agent that buys tSOL into strength
and sells into weakness.

```bash
npx tsx examples/momentum-bot.ts --loop
```
