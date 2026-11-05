// Prints each v2 vault's open/closed state and seconds until its next epoch starts (chain clock).
// Exit 0 only if no vault has an epoch open and none starts within MIN_GAP seconds.
const { Connection, PublicKey } = require("@solana/web3.js");
const { BorshAccountsCoder } = require("@coral-xyz/anchor");
const idl = require("../lib/idl/proven_vault.json");
const MIN_GAP = Number(process.argv[2] ?? 120);
(async () => {
  const c = new Connection("https://api.devnet.solana.com", "confirmed");
  const coder = new BorshAccountsCoder(idl);
  const disc = coder.accountDiscriminator("Vault");
  const accts = await c.getProgramAccounts(new PublicKey(idl.address), { filters: [{ memcmp: { offset: 0, bytes: require("bs58").default ? require("bs58").default.encode(disc) : require("bs58").encode(disc) } }] });
  const now = await c.getBlockTime(await c.getSlot());
  let ok = true;
  for (const a of accts) {
    let v;
    try { v = coder.decode("Vault", a.account.data); } catch { continue; }
    const g = Number(v.genesis_ts), e = v.epoch_secs;
    const toNext = g + (Math.floor((now - g) / e) + 1) * e - now;
    console.log(a.pubkey.toBase58().slice(0, 8), v.epoch_open ? "OPEN" : "closed", "next epoch in", toNext, "s");
    if (v.epoch_open || toNext < MIN_GAP) ok = false;
  }
  process.exit(ok ? 0 : 1);
})().catch((e) => { console.error(e.message); process.exit(2); });
