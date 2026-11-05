import type { Metadata } from "next";
import { CreateForm } from "./create-form";

export const metadata: Metadata = {
  title: "Create a vault",
  description: "Write a trading strategy in plain English and launch a vault that an AI runs, with a proof behind every decision.",
};

export default function CreatePage() {
  return (
    <div className="mx-auto max-w-6xl px-4 pb-24 pt-14 sm:px-6 sm:pt-20">
      <h1 className="text-[40px] font-semibold leading-[1.05] tracking-[-0.04em] sm:text-[52px]">Create a vault</h1>
      <p className="mt-4 max-w-2xl text-[17px] leading-relaxed text-muted">
        Write how the vault should decide, in plain English. Every epoch the program fills in live prices, Llama 4 Maverick
        answers, and the vault trades on the proven answer within the limits you set. Devnet, with test tokens: creating
        one costs about 0.045 devnet SOL, and the faucet covers it.
      </p>
      <div className="mt-12">
        <CreateForm />
      </div>
    </div>
  );
}
