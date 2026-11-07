"use client";

import { useMemo, useRef, useState } from "react";
import Link from "next/link";
import { useConnection, useWallet } from "@solana/wallet-adapter-react";
import { LAMPORTS_PER_SOL } from "@solana/web3.js";
import { TOKENS, explorerTx } from "@/lib/program";
import { SLOT_HELP } from "@/lib/render";
import { buildCreateVault, prepare, sendAll } from "@/lib/tx";
import { Turns } from "@/components/statement";
import { ConnectButton } from "@/components/wallet";

type Answer = { text: string; pct: number };
type Check = {
  ok: boolean;
  errors: string[];
  template: number[];
  answers: { tokens: number[]; pct: number }[];
  maxReply: number;
  worstLen: number;
  slots: string[];
  sample: { role: string; parts: { text: string; slot?: string }[] }[];
};

const PRESETS: { label: string; values: number[] }[] = [
  { label: "0–100 by 20", values: [0, 20, 40, 60, 80, 100] },
  { label: "0–100 by 25", values: [0, 25, 50, 75, 100] },
  { label: "0, 50, 100", values: [0, 50, 100] },
];

const EPOCHS = [
  { secs: 900, label: "Every 15 minutes" },
  { secs: 3_600, label: "Hourly" },
  { secs: 14_400, label: "Every 4 hours" },
  { secs: 86_400, label: "Daily" },
];

const sym = (s: string) => s.replace(/^t/, "");

function defaultSystem(symbol: string) {
  return `You are the portfolio manager of an on-chain ${sym(symbol)}/USDC vault. You always answer with a single number and nothing else.`;
}

function defaultUser(symbol: string, answers: number[]) {
  const x = sym(symbol);
  return [
    `Decide the vault's target ${x} allocation for the next period.`,
    "",
    "Snapshot (epoch {epoch}):",
    `- ${x} price now: \${price}`,
    `- ${x} price one epoch ago: \${price_ago:1}`,
    "- Highest and lowest price over the last 24 epochs: ${high:24} and ${low:24}",
    `- Current allocation: {base_pct}% ${x} / {usdc_pct}% USDC`,
    "- Vault value: ${nav}",
    "",
    "Rules:",
    `- Choose the target ${x} allocation from exactly these options: ${answers.join(", ")}.`,
    "- Reply with only the number. No % sign, no words, no punctuation, no explanation.",
  ].join("\n");
}

function Field({ label, hint, children }: { label: string; hint?: string; children: React.ReactNode }) {
  return (
    <label className="block">
      <span className="text-[14px] font-medium">{label}</span>
      {hint && <span className="ml-2 text-[13px] text-faint">{hint}</span>}
      <div className="mt-1.5">{children}</div>
    </label>
  );
}

const input = "w-full rounded border border-line-strong bg-transparent px-3 py-2 text-[15px] outline-none focus:border-fg";

export type ModelOption = { address: string; name: string; commitmentId: string };

export function CreateForm({ models }: { models: ModelOption[] }) {
  const [model, setModel] = useState(models[0]?.address ?? "");
  const { connection } = useConnection();
  const { publicKey, signAllTransactions } = useWallet();
  const [tokenSym, setTokenSym] = useState(TOKENS[0].symbol);
  const token = TOKENS.find((t) => t.symbol === tokenSym)!;
  const [name, setName] = useState("");
  const [answers, setAnswers] = useState<Answer[]>(PRESETS[0].values.map((v) => ({ text: String(v), pct: v })));
  const [system, setSystem] = useState(defaultSystem(TOKENS[0].symbol));
  const [user, setUser] = useState(defaultUser(TOKENS[0].symbol, PRESETS[0].values));
  const [touched, setTouched] = useState(false);
  const [epochSecs, setEpochSecs] = useState(3_600);
  const [maxMove, setMaxMove] = useState("20");
  const [slippage, setSlippage] = useState("1");
  const [mgmt, setMgmt] = useState("1");
  const [perf, setPerf] = useState("10");
  const [cap, setCap] = useState("");
  const [check, setCheck] = useState<Check | null>(null);
  const [checkedFor, setCheckedFor] = useState("");
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<{ text: string; err?: boolean; sig?: string } | null>(null);
  const [created, setCreated] = useState<string | null>(null);
  const userRef = useRef<HTMLTextAreaElement>(null);

  const key = useMemo(() => JSON.stringify({ system, user, answers, d: token.price_decimals }), [system, user, answers, token.price_decimals]);
  const checked = check?.ok && checkedFor === key;

  function pickToken(s: string) {
    setTokenSym(s);
    if (!touched) {
      setSystem(defaultSystem(s));
      setUser(defaultUser(s, answers.map((a) => a.pct)));
    }
  }

  function preset(values: number[]) {
    setAnswers(values.map((v) => ({ text: String(v), pct: v })));
    if (!touched) setUser(defaultUser(tokenSym, values));
  }

  function insert(slot: string) {
    const el = userRef.current;
    const text = `{${slot.replace(":N", ":1")}}`;
    if (!el) return setUser((u) => u + text);
    const [a, b] = [el.selectionStart, el.selectionEnd];
    const next = user.slice(0, a) + text + user.slice(b);
    setUser(next);
    setTouched(true);
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(a + text.length, a + text.length);
    });
  }

  async function runCheck() {
    setBusy(true);
    setStatus(null);
    try {
      const r: Check = await fetch("/api/template", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ system, user, answers, priceDecimals: token.price_decimals }),
      }).then((r) => r.json());
      setCheck(r);
      setCheckedFor(key);
    } catch {
      setStatus({ text: "Couldn't reach the checker. Try again.", err: true });
    } finally {
      setBusy(false);
    }
  }

  const n = (s: string) => Number(s);
  const problems = [
    !name.trim() && "Give the vault a name.",
    !(n(maxMove) > 0 && n(maxMove) <= 100) && "Largest move must be between 0 and 100%.",
    !(n(slippage) > 0 && n(slippage) <= 3) && "Slippage must be between 0 and 3%.",
    !(n(mgmt) >= 0 && n(mgmt) <= 3) && "Management fee can be 0 to 3% a year.",
    !(n(perf) >= 0 && n(perf) <= 30) && "Performance fee can be 0 to 30%.",
    cap !== "" && !(n(cap) >= 10) && "Cap must be at least $10, or empty for none.",
  ].filter(Boolean) as string[];

  async function create() {
    if (!publicKey || !signAllTransactions || !check?.ok) return;
    setBusy(true);
    try {
      const sol = await connection.getBalance(publicKey);
      if (sol < 0.045 * LAMPORTS_PER_SOL) {
        setStatus({ text: "Creating a vault needs about 0.045 devnet SOL for account rent.", err: true });
        return;
      }
      const { vault, txs } = await buildCreateVault(
        connection,
        publicKey,
        {
          name: name.trim(),
          token,
          epochSecs,
          maxMoveBps: Math.round(n(maxMove) * 100),
          maxSlippageBps: Math.round(n(slippage) * 100),
          creatorMgmtBps: Math.round(n(mgmt) * 100),
          creatorPerfBps: Math.round(n(perf) * 100),
          maxNavUsd: cap === "" ? 0 : n(cap),
          priceDecimals: token.price_decimals,
          priceStep: token.price_step,
          model: model || undefined,
        },
        check,
      );
      setStatus({ text: `Approve ${txs.length} transactions in your wallet (one approval).` });
      await prepare(connection, publicKey, txs);
      const signed = await signAllTransactions(txs);
      await sendAll(connection, signed, (i) => setStatus({ text: `Sent ${i + 1} of ${txs.length}…` }));
      setCreated(vault.toBase58());
      setStatus({ text: "Vault created." });
    } catch (e) {
      setStatus({ text: `Couldn't create the vault: ${(e as Error).message?.slice(0, 200) ?? e}`, err: true });
    } finally {
      setBusy(false);
    }
  }

  if (created)
    return (
      <div className="max-w-xl rounded-md border border-line-strong p-6">
        <h2 className="text-[22px] font-semibold tracking-[-0.02em]">Your vault is live.</h2>
        <p className="mt-3 text-[15px] leading-relaxed text-muted">
          The first epoch runs one {EPOCHS.find((e) => e.secs === epochSecs)?.label.toLowerCase().replace("every ", "") ?? "epoch"} from now. Make
          the first deposit (at least $10) so it has something to manage.
        </p>
        <Link href={`/vaults/${created}`} className="mt-5 inline-block rounded bg-fg px-4 py-2.5 text-[15px] font-medium text-bg hover:bg-paper">
          Open your vault
        </Link>
      </div>
    );

  return (
    <div className="grid gap-12 lg:grid-cols-[minmax(0,6fr)_minmax(0,5fr)] lg:gap-14">
      <div className="space-y-8">
        <section className="space-y-5">
          <h2 className="text-[20px] font-semibold tracking-[-0.02em]">1. The basics</h2>
          <Field label="Name" hint="up to 32 characters">
            <input className={input} maxLength={32} value={name} onChange={(e) => setName(e.target.value)} placeholder="e.g. Slow and steady SOL" />
          </Field>
          <Field label="Model" hint="the committed model that decides; fixed for the vault's life">
            <select className={`${input} bg-bg`} value={model} onChange={(e) => setModel(e.target.value)} disabled={models.length < 2}>
              {models.map((m) => (
                <option key={m.address} value={m.address}>
                  {m.name} · {m.commitmentId.slice(0, 8)}…
                </option>
              ))}
            </select>
          </Field>
          <div className="grid gap-5 sm:grid-cols-2">
            <Field label="Token" hint="against tUSDC">
              <select className={`${input} bg-bg`} value={tokenSym} onChange={(e) => pickToken(e.target.value)}>
                {TOKENS.map((t) => (
                  <option key={t.symbol} value={t.symbol}>
                    {t.symbol}
                  </option>
                ))}
              </select>
            </Field>
            <Field label="Decides">
              <select className={`${input} bg-bg`} value={epochSecs} onChange={(e) => setEpochSecs(Number(e.target.value))}>
                {EPOCHS.map((e) => (
                  <option key={e.secs} value={e.secs}>
                    {e.label}
                  </option>
                ))}
              </select>
            </Field>
          </div>
        </section>

        <section className="space-y-5">
          <h2 className="text-[20px] font-semibold tracking-[-0.02em]">2. The strategy</h2>
          <p className="text-[14px] leading-relaxed text-muted">
            Plain English. Every epoch the program fills in the inputs in curly braces with live values and asks the model.
            Once created, the text is locked; changes wait out a timelock so depositors can leave first.
          </p>
          <Field label="System message" hint="who the model is">
            <textarea className={`${input} h-20 font-mono text-[13px]`} value={system} onChange={(e) => (setSystem(e.target.value), setTouched(true))} />
          </Field>
          <Field label="Strategy" hint="what to look at and how to decide">
            <textarea ref={userRef} className={`${input} h-80 font-mono text-[13px] leading-relaxed`} value={user} onChange={(e) => (setUser(e.target.value), setTouched(true))} />
          </Field>
          <div>
            <div className="text-[13px] text-faint">Insert an input:</div>
            <div className="mt-2 flex flex-wrap gap-1.5">
              {SLOT_HELP.map((s) => (
                <button key={s.name} type="button" title={s.what} onClick={() => insert(s.name)} className="rounded border border-line-strong px-2 py-1 font-mono text-[12px] text-muted hover:border-fg hover:text-fg">
                  {`{${s.name}}`}
                </button>
              ))}
            </div>
            <p className="mt-2 text-[12px] leading-relaxed text-faint">N is a number of epochs, 1 to 24. Hover an input to see what it is.</p>
          </div>
        </section>

        <section className="space-y-4">
          <h2 className="text-[20px] font-semibold tracking-[-0.02em]">3. Allowed answers</h2>
          <p className="text-[14px] leading-relaxed text-muted">
            The model&apos;s reply must be exactly one of these. Each maps to a target share of the vault in {token.symbol}. Any other
            reply means the vault holds.
          </p>
          <div className="flex flex-wrap gap-2">
            {PRESETS.map((p) => (
              <button key={p.label} type="button" onClick={() => preset(p.values)} className="rounded border border-line-strong px-2.5 py-1 text-[13px] text-muted hover:border-fg hover:text-fg">
                {p.label}
              </button>
            ))}
          </div>
          <div className="space-y-2">
            {answers.map((a, i) => (
              <div key={i} className="flex items-center gap-2 text-[14px]">
                <span className="w-16 text-faint">Reply</span>
                <input className={`${input} w-24 font-mono`} value={a.text} onChange={(e) => setAnswers(answers.map((x, j) => (j === i ? { ...x, text: e.target.value } : x)))} />
                <span className="text-faint">→</span>
                <input className={`${input} w-20 font-mono`} inputMode="numeric" value={a.pct} onChange={(e) => setAnswers(answers.map((x, j) => (j === i ? { ...x, pct: Number(e.target.value) } : x)))} />
                <span className="text-faint">% {token.symbol}</span>
                <button type="button" onClick={() => setAnswers(answers.filter((_, j) => j !== i))} className="ml-auto text-[13px] text-faint hover:text-red" aria-label="Remove answer">
                  Remove
                </button>
              </div>
            ))}
            {answers.length < 16 && (
              <button type="button" onClick={() => setAnswers([...answers, { text: "", pct: 0 }])} className="link text-[13px] text-muted">
                Add an answer
              </button>
            )}
          </div>
        </section>

        <section className="space-y-5">
          <h2 className="text-[20px] font-semibold tracking-[-0.02em]">4. Limits and fees</h2>
          <div className="grid gap-5 sm:grid-cols-2">
            <Field label="Largest move per epoch" hint="% of the vault">
              <input className={`${input} font-mono`} value={maxMove} onChange={(e) => setMaxMove(e.target.value)} />
            </Field>
            <Field label="Maximum slippage" hint="%, up to 3">
              <input className={`${input} font-mono`} value={slippage} onChange={(e) => setSlippage(e.target.value)} />
            </Field>
            <Field label="Your management fee" hint="% a year, up to 3">
              <input className={`${input} font-mono`} value={mgmt} onChange={(e) => setMgmt(e.target.value)} />
            </Field>
            <Field label="Your performance fee" hint="% of gains, up to 30">
              <input className={`${input} font-mono`} value={perf} onChange={(e) => setPerf(e.target.value)} />
            </Field>
            <Field label="Deposit cap" hint="USD, empty for none">
              <input className={`${input} font-mono`} value={cap} onChange={(e) => setCap(e.target.value)} placeholder="none" />
            </Field>
          </div>
          <p className="text-[13px] leading-relaxed text-faint">
            Sworn adds 1% a year and keeps 20% of your performance fee. Fees are paid as new shares of your vault, and the
            performance fee only applies above the vault&apos;s previous high.
          </p>
        </section>
      </div>

      <div className="lg:sticky lg:top-6 lg:self-start">
        <div className="flex flex-wrap items-center gap-3">
          <button onClick={runCheck} disabled={busy} className="rounded border border-line-strong px-4 py-2.5 text-[15px] font-medium hover:border-fg disabled:opacity-40">
            Check the strategy
          </button>
          {publicKey ? (
            <>
              <button
                onClick={create}
                disabled={busy || !checked || problems.length > 0}
                className="rounded bg-fg px-4 py-2.5 text-[15px] font-medium text-bg hover:bg-paper disabled:opacity-40"
              >
                Create vault
              </button>
            </>
          ) : (
            <ConnectButton className="!px-4 !py-2.5 !text-[15px]" />
          )}
        </div>
        {status && (
          <p className={`mt-3 text-[13px] ${status.err ? "text-red" : "text-muted"}`}>
            {status.text}{" "}
            {status.sig && (
              <a className="link text-fg" href={explorerTx(status.sig)} target="_blank" rel="noreferrer">
                View transaction
              </a>
            )}
          </p>
        )}
        {problems.length > 0 && checked && <ul className="mt-3 list-disc pl-5 text-[13px] text-red">{problems.map((p) => <li key={p}>{p}</li>)}</ul>}
        {check && checkedFor !== key && <p className="mt-3 text-[13px] text-faint">You changed something since the last check. Check again before creating.</p>}
        {check && !check.ok && (
          <ul className="mt-4 space-y-1.5 text-[14px] text-red">
            {check.errors.map((e) => (
              <li key={e}>{e}</li>
            ))}
          </ul>
        )}
        {check?.ok && (
          <div className="mt-5">
            <p className="mb-3 text-[13px] text-muted">
              Looks good. What the model will see, with sample values (red), {check.template.length} tokens now, at most {check.worstLen} of 1,020:
            </p>
            <Turns turns={check.sample} />
          </div>
        )}
        {!check && (
          <p className="mt-4 text-[14px] leading-relaxed text-muted">
            Checking turns your text into the exact tokens the program will store, and makes sure every number the program
            writes in later reads the same way to the model. Then you&apos;ll see a preview here.
          </p>
        )}
      </div>
    </div>
  );
}
