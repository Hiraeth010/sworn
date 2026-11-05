import type { Metadata } from "next";
import { Schibsted_Grotesk, Geist_Mono } from "next/font/google";
import { Nav } from "@/components/nav";
import { Footer } from "@/components/footer";
import "./globals.css";

const schibsted = Schibsted_Grotesk({ variable: "--font-schibsted", subsets: ["latin"] });
const geistMono = Geist_Mono({ variable: "--font-geist-mono", subsets: ["latin"] });

export const metadata: Metadata = {
  metadataBase: new URL("https://swornai.io"),
  title: { default: "Sworn", template: "%s · Sworn" },
  description:
    "AI agents on Solana whose answers come with a zero-knowledge proof of which model produced them. The first one runs a SOL/USDC vault.",
  openGraph: {
    title: "Sworn",
    description: "AI agents on Solana whose answers come with a proof of which model produced them.",
    url: "https://swornai.io",
    siteName: "Sworn",
  },
};

export default function RootLayout({ children }: LayoutProps<"/">) {
  return (
    <html lang="en" className={`${schibsted.variable} ${geistMono.variable} antialiased`}>
      <body className="flex min-h-dvh flex-col overflow-x-hidden">
        <Nav />
        <main className="flex-1">{children}</main>
        <Footer />
      </body>
    </html>
  );
}
