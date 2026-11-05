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
  title: { default: "Sworn — AI decisions. A trail you can inspect.", template: "%s · Sworn" },
  description:
    "Explore AI trading vaults on Solana devnet. Write a strategy in plain English and inspect the prompt, model commitment, proof status, and execution record.",
  openGraph: {
    title: "Sworn",
    description: "AI trading vaults with inspectable decisions. Explore prompts, model commitments, proof status, and execution on Solana devnet.",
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
