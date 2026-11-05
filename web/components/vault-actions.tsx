"use client";

import { useCallback, useEffect, useState } from "react";
import { useConnection, useWallet } from "@solana/wallet-adapter-react";
import { PublicKey } from "@solana/web3.js";
import { getAssociatedTokenAddressSync } from "@solana/spl-token";
import { USDC_MINT, explorerTx, usd } from "@/lib/program";
import { buildDeposit, buildWithdraw, prepare, sendAll } from "@/lib/tx";
import { ConnectButton } from "./wallet";

export type VaultKeysProps = {
  address: string;
  usdcVault: string;
  baseVault: string;
  shareMint: string;
  deadShares: string;
  creatorFees: string;
  protocolFees: string;
  baseMint: string;
  feedId: string;
};

type Props = {
  keys: VaultKeysProps;
  symbol: string;
  epochOpen: boolean;
  sharePrice: number;
  supply: number;
  minFirstDeposit: number;
  capUsd: number;
  navUsd: number;
};

const bal = async (conn: ReturnType<typeof useConnection>["connection"], ata: PublicKey) =>
  conn.getTokenAccountBalance(ata).then((b) => Number(b.value.uiAmount ?? 0)).catch(() => 0);

export function VaultActions(p: Props) {
  const { connection } = useConnection();
  const { publicKey, signTransaction } = useWallet();
  const [usdc, setUsdc] = useState<number | null>(null);
  const [shares, setShares] = useState<number | null>(null);
  const [amount, setAmount] = useState("100");
  const [out, setOut] = useState("");
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<{ text: string; sig?: string; err?: boolean } | null>(null);

  const refresh = useCallback(async () => {
    if (!publicKey) return;
    const [u, s] = await Promise.all([
      bal(connection, getAssociatedTokenAddressSync(USDC_MINT, publicKey)),
      bal(connection, getAssociatedTokenAddressSync(new PublicKey(p.keys.shareMint), publicKey)),
    ]);
    setUsdc(u);
    setShares(s);
  }, [connection, publicKey, p.keys.shareMint]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  async function run(label: string, build: () => Promise<import("@solana/web3.js").Transaction>) {
    if (!publicKey || !signTransaction) return;
    setBusy(true);
    setMsg({ text: `${label}: approve in your wallet…` });
    try {
      const tx = await build();
      await prepare(connection, publicKey, [tx]);
      const signed = await signTransaction(tx);
      setMsg({ text: `${label}: sending…` });
      const [sig] = await sendAll(connection, [signed]);
      setMsg({ text: `${label}: done.`, sig });
      await refresh();
    } catch (e) {
      setMsg({ text: `${label} failed: ${(e as Error).message?.slice(0, 160) ?? e}`, err: true });
    } finally {
      setBusy(false);
    }
  }

  async function faucet() {
    if (!publicKey) return;
    setBusy(true);
    setMsg({ text: "Asking the faucet…" });
    try {
      const r = await fetch("/api/faucet", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ wallet: publicKey.toBase58() }) }).then((r) => r.json());
      setMsg(r.error ? { text: r.error, err: true } : { text: r.gave?.length ? `Sent ${r.gave.join(" and ")}.` : r.note, sig: r.signature });
      await refresh();
    } finally {
      setBusy(false);
    }
  }

  const amt = Number(amount);
  const first = p.supply === 0;
  const depositProblem =
    p.epochOpen
      ? "Deposits reopen when the current epoch closes, usually within a few minutes."
      : !(amt > 0)
        ? "Enter an amount."
        : first && amt < p.minFirstDeposit
          ? `The first deposit must be at least ${usd(p.minFirstDeposit, 0)}.`
          : usdc !== null && amt > usdc
            ? "That's more tUSDC than you have."
            : p.capUsd > 0 && p.navUsd + amt > p.capUsd
              ? `This vault is capped at ${usd(p.capUsd, 0)}.`
              : null;
  const outShares = out === "" ? shares ?? 0 : Number(out);

  return (
    <div className="rounded-md border border-line-strong p-5">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-[18px] font-semibold tracking-[-0.02em]">Your position</h2>
        {!publicKey && <ConnectButton />}
      </div>
      {publicKey ? (
        <>
          <dl className="mt-4 grid grid-cols-2 gap-3 text-[14px]">
            <div>
              <dt className="text-[12px] text-faint">Shares</dt>
              <dd className="font-mono">{shares === null ? "…" : shares.toLocaleString("en-US", { maximumFractionDigits: 2 })}</dd>
            </div>
            <div>
              <dt className="text-[12px] text-faint">Worth about</dt>
              <dd className="font-mono">{shares === null ? "…" : usd(shares * p.sharePrice)}</dd>
            </div>
            <div>
              <dt className="text-[12px] text-faint">Your tUSDC</dt>
              <dd className="font-mono">{usdc === null ? "…" : usdc.toLocaleString("en-US", { maximumFractionDigits: 2 })}</dd>
            </div>
            <div className="flex items-end">
              <button onClick={faucet} disabled={busy} className="link text-[13px] text-muted hover:text-fg disabled:opacity-50">
                Get test tUSDC
              </button>
            </div>
          </dl>

          <div className="mt-5 border-t border-line pt-4">
            <label className="text-[13px] text-muted" htmlFor="dep">
              Deposit tUSDC
            </label>
            <div className="mt-1.5 flex gap-2">
              <input id="dep" inputMode="decimal" value={amount} onChange={(e) => setAmount(e.target.value)} className="w-full rounded border border-line-strong bg-transparent px-3 py-2 font-mono text-[14px] outline-none focus:border-fg" />
              <button
                disabled={busy || !!depositProblem}
                onClick={() => run("Deposit", () => buildDeposit(connection, publicKey, p.keys, BigInt(Math.round(amt * 1e6))))}
                className="rounded bg-fg px-4 py-2 text-[14px] font-medium text-bg hover:bg-paper disabled:opacity-40"
              >
                Deposit
              </button>
            </div>
            {depositProblem && amount !== "" && <p className="mt-1.5 text-[12px] text-faint">{depositProblem}</p>}
          </div>

          <div className="mt-4 border-t border-line pt-4">
            <label className="text-[13px] text-muted" htmlFor="wd">
              Withdraw shares <span className="text-faint">(you get {p.symbol} and tUSDC in the vault&apos;s current mix)</span>
            </label>
            <div className="mt-1.5 flex gap-2">
              <input id="wd" inputMode="decimal" placeholder={shares ? `${shares} (all)` : "0"} value={out} onChange={(e) => setOut(e.target.value)} className="w-full rounded border border-line-strong bg-transparent px-3 py-2 font-mono text-[14px] outline-none focus:border-fg" />
              <button
                disabled={busy || !(outShares > 0) || outShares > (shares ?? 0)}
                onClick={() => run("Withdraw", () => buildWithdraw(connection, publicKey, p.keys, BigInt(Math.floor(outShares * 1e6))))}
                className="rounded border border-line-strong px-4 py-2 text-[14px] font-medium hover:border-fg disabled:opacity-40"
              >
                Withdraw
              </button>
            </div>
          </div>
          {msg && (
            <p className={`mt-4 text-[13px] ${msg.err ? "text-red" : "text-muted"}`}>
              {msg.text}{" "}
              {msg.sig && (
                <a className="link text-fg" href={explorerTx(msg.sig)} target="_blank" rel="noreferrer">
                  View transaction
                </a>
              )}
            </p>
          )}
        </>
      ) : (
        <p className="mt-3 text-[14px] leading-relaxed text-muted">Connect a Solana wallet set to devnet to deposit test USDC. There&apos;s a faucet once you&apos;re connected.</p>
      )}
    </div>
  );
}
