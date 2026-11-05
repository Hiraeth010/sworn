"use client";

import { useMemo, type ReactNode } from "react";
import { ConnectionProvider, WalletProvider, useWallet } from "@solana/wallet-adapter-react";
import { WalletModalProvider, useWalletModal } from "@solana/wallet-adapter-react-ui";
import "@solana/wallet-adapter-react-ui/styles.css";
import { RPC_URL, short } from "@/lib/program";

/** Wallets come from the Wallet Standard (Phantom, Solflare, Backpack, ...): no list to maintain. */
export function Wallets({ children }: { children: ReactNode }) {
  const wallets = useMemo(() => [], []);
  return (
    <ConnectionProvider endpoint={RPC_URL}>
      <WalletProvider wallets={wallets} autoConnect>
        <WalletModalProvider>{children}</WalletModalProvider>
      </WalletProvider>
    </ConnectionProvider>
  );
}

export function ConnectButton({ className = "" }: { className?: string }) {
  const { publicKey, disconnect, connecting } = useWallet();
  const { setVisible } = useWalletModal();
  if (publicKey)
    return (
      <button onClick={() => disconnect()} title="Disconnect" className={`rounded border border-line-strong px-3 py-1.5 font-mono text-[13px] text-fg hover:border-fg ${className}`}>
        {short(publicKey.toBase58())}
      </button>
    );
  return (
    <button onClick={() => setVisible(true)} className={`rounded bg-fg px-3 py-1.5 text-[13px] font-medium text-bg hover:bg-paper ${className}`}>
      {connecting ? "Connecting…" : "Connect wallet"}
    </button>
  );
}
