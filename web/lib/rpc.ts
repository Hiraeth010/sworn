import "server-only";
import { RPC_URL } from "./program";

/**
 * RPC for server-side reads. SOLANA_RPC (a private endpoint with an API key) is never sent to the
 * browser; the wallet in the browser keeps using the public RPC_URL.
 */
export const SERVER_RPC_URL = process.env.SOLANA_RPC || RPC_URL;
