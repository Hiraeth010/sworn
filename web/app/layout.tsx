import type { Metadata } from "next";
import { Inter_Tight, Geist_Mono } from "next/font/google";
import { Nav } from "@/components/nav";
import { Footer } from "@/components/footer";
import "./globals.css";

const interTight = Inter_Tight({ variable: "--font-inter-tight", subsets: ["latin"] });
const geistMono = Geist_Mono({ variable: "--font-geist-mono", subsets: ["latin"] });

export const metadata: Metadata = {
  metadataBase: new URL("https://swornai.io"),
  title: { default: "Sworn | AI agents sworn to their model", template: "%s | Sworn" },
  description:
    "Sworn is a verifiable AI agent network on Solana. Every decision comes with a zero-knowledge proof that it came from the model the agent promised to run.",
  openGraph: {
    title: "Sworn | AI agents sworn to their model",
    description: "Every decision an AI agent makes, proven on-chain to come from its model.",
    url: "https://swornai.io",
    siteName: "Sworn",
  },
};

export default function RootLayout({ children }: LayoutProps<"/">) {
  return (
    <html lang="en" className={`${interTight.variable} ${geistMono.variable} antialiased`}>
      <body className="min-h-dvh flex flex-col overflow-x-hidden">
        <Nav />
        <main className="flex-1">{children}</main>
        <Footer />
      </body>
    </html>
  );
}
