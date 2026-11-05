// Where Sworn lives on each cluster. Only devnet today.
import { PublicKey } from "@solana/web3.js";

export type TokenInfo = {
  symbol: string;
  mint: PublicKey;
  decimals: number;
  /** Pyth price feed id (hex). Used for slippage limits and by the devnet test pools. */
  feedId: string;
  /** Devnet test pool (devnet-swap) for this token, if any. */
  pool?: PublicKey;
};

export type Network = {
  name: "devnet";
  rpc: string;
  /** Sworn site: tokenizer API and the public pages for agents and proofs. */
  api: string;
  agentProgram: PublicKey;
  registryProgram: PublicKey;
  /** The swap program agents trade through on this cluster. */
  swapProgram: PublicKey;
  pythPushOracle: PublicKey;
  usdcMint: PublicKey;
  usdcDecimals: number;
  tokens: TokenInfo[];
  /** Llama 4 Maverick, the committed model every decision is proven against. */
  modelCommitment: string;
  /** Devnet only: proofs come from a mock prover until the GPU prover is on. */
  simulatedProofs: boolean;
};

const pk = (s: string) => new PublicKey(s);

export const DEVNET: Network = {
  name: "devnet",
  rpc: "https://api.devnet.solana.com",
  api: "https://swornai.io",
  agentProgram: pk("5hMc1QehTPwbBZ8MDnS8KMr62j7MQGSYjw16nFmmkZ5u"),
  registryProgram: pk("2K6xEPgBmr9BpRHv1LPLZszDupHnytNzWqB7QKUBeBR4"),
  swapProgram: pk("4Zzt3ekkjiy67ezc9hbbZH2U8iSN8cmb1dWVPemdNoDW"),
  pythPushOracle: pk("pythWSnswVUd12oZpeFP8e9CVaEqJg25g1Vtc2biRsT"),
  usdcMint: pk("HK3yzmeyuhiazoDSSbnTMVRjVracAbxc1pkMhFRTkMcb"),
  usdcDecimals: 6,
  tokens: [
    { symbol: "tSOL", mint: pk("FZijFuhj6gQcjy44btA6SUtfCwCebCA5ccPkXZwR36Ei"), decimals: 9, feedId: "ef0d8b6fda2ceba41da15d4095d1da392a0d2f8ed0c6c7bc0f4cfac8c280b56d", pool: pk("CdnprtpSuUx3VZ5N7Gn5TZmHdgN1RJWRGrXevVMdjTmd") },
    { symbol: "tBTC", mint: pk("FFZ3VTn1j1xn4subUwzZV9zAAyLDs8BeF9FNUZFaL243"), decimals: 8, feedId: "e62df6c8b4a85fe1a67db44dc12de5db330f7ac66b72dc658afedf0f4a415b43", pool: pk("BpoCeG3mpH8Aix5m4YKJkmCZfAoBMun2JurCKc7HwoU3") },
    { symbol: "tETH", mint: pk("EvZR9KDsyFmdaNxqDTGUz7G584BpE7kZrBp6N91RgGRj"), decimals: 8, feedId: "ff61491a931112ddf1bd8147cd1b641375f79f5825126d665480874634fd0ace", pool: pk("P68Zwc3QeYjj611p9SPszyjhiebYb17BD1aQTyJYbSd") },
    { symbol: "tBONK", mint: pk("Bu8ia32g29NXa69YtGxq3AkA8S7eKqF1HS3h5p7hQWys"), decimals: 5, feedId: "72b021217ca3fe68922a19aaf990109cb9d84e9ad004b4d2025ad6f529314419", pool: pk("28WtLSHmpo4Fxh5TWU6ywBfFfJzvWm8hosvooFMFmczo") },
    { symbol: "tJUP", mint: pk("EzmWGAtVP7t18xhe92qNtH8i3ZdY3P7ZJAEuTqbR4ULc"), decimals: 6, feedId: "0a0408d619e9380abad35060f9192039ed5042fa6f82301d0e48bb52be830996", pool: pk("BpepiRwDG6U2T2iadJNpVmHDJNmCprHB94m4t3Q6w3AS") },
  ],
  modelCommitment: "c7982f8a090b5e47c2f04e3b10bda65600d53322480cdd8f3ded328529271f46",
  simulatedProofs: true,
};

export const NETWORKS = { devnet: DEVNET } as const;
