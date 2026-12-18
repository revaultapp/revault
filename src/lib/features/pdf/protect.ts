// --- Protect / Unlock: 1 PDF -> 1 password-protected or decrypted copy ---
// The password is never put in a store: it lives in the panel's local state
// and is passed straight to the command.
import { writable, get } from "svelte/store";
import { errorMessage, invoke } from "#lib/ipc/index.ts";
import type { MergeResultInfo, SplitFile } from "./pdf.ts";

export type LockKind = "protect" | "unlock";

export const lockFile = writable<SplitFile | null>(null);
export const isLocking = writable(false);
export const lockResult = writable<MergeResultInfo | null>(null);
export const lockError = writable<string | null>(null);

export function setLockFile(path: string) {
  lockFile.set({ path, name: path.split(/[\\/]/).pop() ?? path });
  lockResult.set(null);
  lockError.set(null);
}

export function clearLock() {
  lockFile.set(null);
  lockResult.set(null);
  lockError.set(null);
  isLocking.set(false);
}

export async function lockPdf(kind: LockKind, password: string, outDir: string | null) {
  const input = get(lockFile);
  if (!input) return;
  isLocking.set(true);
  lockError.set(null);
  try {
    const result = await invoke<{ output_path: string; output_size: number; page_count: number }>(
      kind === "protect" ? "protect_pdf" : "unlock_pdf",
      { input: input.path, password, outputDir: outDir },
    );
    lockResult.set({
      outputPath: result.output_path,
      outputSize: result.output_size,
      pageCount: result.page_count,
    });
  } catch (e) {
    lockError.set(errorMessage(e));
  } finally {
    isLocking.set(false);
  }
}
