# Sworn website

swornai.io. Next.js 16 (App Router, Cache Components), Tailwind 4, deployed on Vercel.

- `/` landing page; the hero card and vault stats read the live devnet vault.
- `/vault` every epoch of vault 2 on Solana devnet, straight from the chain.

Chain reads live in `lib/chain.ts` (raw RPC + fixed account offsets from
`programs/proven-vault/src/state.rs`), cached for 30 s with `"use cache"`.
Set `SOLANA_RPC` to use a different RPC endpoint.

```bash
npm install
npm run dev
```
