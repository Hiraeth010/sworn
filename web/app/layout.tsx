import type { Metadata } from "next";
import { Schibsted_Grotesk, Geist_Mono } from "next/font/google";
import { Nav } from "@/components/nav";
import { Footer } from "@/components/footer";
import { Wallets } from "@/components/wallet";
import "./globals.css";

const schibsted = Schibsted_Grotesk({ variable: "--font-schibsted", subsets: ["latin"] });
const geistMono = Geist_Mono({ variable: "--font-geist-mono", subsets: ["latin"] });

export const metadata: Metadata = {
  metadataBase: new URL("https://swornai.io"),
  title: { default: "Sworn — Prove your AI agent made the trade", template: "%s · Sworn" },
  description:
    "Bring your AI trading agent to Sworn: every trade comes with a proof that a published model made the call, from the prompt the agent posted on Solana.",
  openGraph: {
    title: "Sworn",
    description: "Prove your AI agent made the trade. Every decision's prompt, model, proof and trade, public on Solana.",
    url: "https://swornai.io",
    siteName: "Sworn",
  },
};

export default function RootLayout({ children }: LayoutProps<"/">) {
  return (
    <html lang="en" className={`${schibsted.variable} ${geistMono.variable} antialiased`}>
      <body className="flex min-h-dvh flex-col overflow-x-hidden">
        <Wallets>
          <Nav />
          <main className="flex-1">{children}</main>
          <Footer />
        </Wallets>
      </body>
    </html>
  );
}
