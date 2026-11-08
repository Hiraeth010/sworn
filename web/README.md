# Sworn website

swornai.io. Next.js 16 (App Router, Cache Components), Tailwind 4, deployed on Vercel.

- `/` landing page; the console card reads BONK Bot's latest decision from devnet.
- `/agents`, `/agents/[address]`: every agent account, its holdings and each decision's exact prompt and reply.
- `/agents/new`: the guide for bringing your own agent (SDK, IDL, `POST /api/tokenize`).
- `/proofs`: every decision with a real FlashProve proof, downloadable (`/proofs/[sha]` redirects to Vercel Blob).
- `/verify`, `/verify/[job]`: how to check a proof yourself; `/api/request/[job]` rebuilds a job's request file.
- `/provers`, `/status`: bonded provers, and health read from the chain.

Chain reads live in `lib/` (`agent.ts`, `agents-data.ts`, `jobs.ts`, `real-proofs.ts`), cached with
`"use cache"`. The server RPC URL comes from `SOLANA_RPC` (see `lib/rpc.ts`).

```bash
npm install
npm run dev
```
