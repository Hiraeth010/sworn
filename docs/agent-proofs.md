# Proofs for other people's agents

Idea: someone builds an AI agent (say, one that trades memecoins) and runs its decisions through
Sworn, so anyone can check that the agent's model, not a human, made each trade.

## What a proof can and can't say

A FlashProve proof says: **this committed model, given this exact prompt, produced this exact reply.**
That's all. So two things have to hold for "the agent made this trade" to mean something:

1. **The agent decides with a committed model.** Today that's Llama 4 Maverick (the published
   commitment). An agent that decides with GPT or Claude can't be proven this way. More models
   could be committed later, if FlashProve supports their architecture.
2. **The trade is tied to the proven reply.** A proof alone doesn't stop the agent's owner from
   trading by hand next to it. Only a program that refuses to move funds without a proven reply
   closes that gap.

## Three tiers

| Tier | What the agent does | What people can trust |
|---|---|---|
| **1. Proof API** (works on-chain today) | Posts its prompt to the proof registry as its own job (any wallet can: `post_job` with itself as requester), pays the fee, gets the proven reply | "Maverick said X to this prompt". Not that the agent traded on it, and not that the prompt's data is true |
| **2. Agent vault** (new program mode) | Holds funds in a program account. Each trade instruction must point at a final registry job of that vault, and the reply must name the trade (e.g. `BUY <mint> 25`). The program checks size and slippage limits | "Every trade from this account was the model's proven reply to a public prompt". The prompt is written by the agent, so its inputs (tweets, wallet data, prices) are only as honest as the agent. But they're public and frozen on-chain |
| **3. Sworn vault** (live on devnet) | The program writes the prompt itself from on-chain data (Pyth, balances, history) | The strongest guarantee: both the inputs and the decision are checked. It only works for inputs the chain can read |

Tier 2 is the one for memecoin agents: their inputs (social signals, new pools, wallet flows) can't
all be read on-chain. But publishing the exact prompt next to each proven trade still makes the agent
accountable. Anyone can read what it saw and what it decided.

## Tier 2 sketch (agent vault)

- `init_agent_vault(model, allowed_mints | any, limits)`: the agent's key is the operator. Funds sit
  in program token accounts. Deposits are optional, so the operator's own money works too.
- `request_decision(prompt_tokens)`: posts a registry job with the vault as requester. The prompt
  is agent-supplied, at most 1,024 tokens, and stored in full on the job and in the event log.
- `execute_decision(job)`: the job must be FINAL and belong to this vault, and the reply must parse
  under the vault's answer grammar (`BUY|SELL <mint index> <pct>`, or `HOLD`). Then a swap through
  Jupiter runs inside the limits, with the same post-trade checks the Sworn vault uses.
- Revenue: the per-decision proof fee (cost plus margin) and a small fee on executed trades. Token
  holders could get lower fees or priority proving.

## What Sworn has to run

The same GPU prover service as step 2 (`step0/box/sworn_prover.py` + `cp_prove -spool`), kept warm.
Agent jobs batch with vault jobs, so more customers make each proof cheaper.
