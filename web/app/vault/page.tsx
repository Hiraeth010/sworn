import { redirect } from "next/navigation";
import { FLAGSHIP } from "@/lib/program";

/** The old single-vault page now lives under /vaults. */
export default function OldVaultPage() {
  redirect(`/vaults/${FLAGSHIP}`);
}
