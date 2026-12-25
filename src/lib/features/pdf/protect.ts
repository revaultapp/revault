// --- Protect / Unlock: 1 PDF -> 1 password-protected or decrypted copy ---
// The password is never put in a store: it lives in the panel's local state
// and is passed straight to the command.
import { writable, get } from "svelte/store";
import { errorMessage, invoke } from "#lib/ipc/index.ts";
import type { MergeResultInfo } from "./pdf.ts";

export type LockKind = "protect" | "unlock";

export const lockFile = writable<{ path: string; name: string; size?: number } | null>(null);
export const isLocking = writable(false);
export const lockResult = writable<(MergeResultInfo & { kind: LockKind }) | null>(null);
export const lockError = writable<string | null>(null);

// The job on screen. A PDF from outside may take its place: what the old one answers is not for it.
let job = 0;

export async function setLockFile(path: string) {
  job++;
  isLocking.set(false);
  lockFile.set({ path, name: path.split(/[\\/]/).pop() ?? path });
  lockResult.set(null);
  lockError.set(null);
  try {
    const [size] = await invoke<number[]>("get_file_sizes", { paths: [path] });
    lockFile.update((f) => (f?.path === path ? { ...f, size } : f));
  } catch {
    // It goes without a size.
  }
}

export function clearLock() {
  job++;
  lockFile.set(null);
  lockResult.set(null);
  lockError.set(null);
  isLocking.set(false);
}

/** True once the copy is written, if its PDF is still the one on screen. */
export async function lockPdf(
  kind: LockKind,
  password: string,
  outDir: string | null,
): Promise<boolean> {
  const input = get(lockFile);
  if (!input) return false;
  const mine = ++job;
  isLocking.set(true);
  lockError.set(null);
  try {
    const result = await invoke<{ output_path: string; output_size: number; page_count: number }>(
      kind === "protect" ? "protect_pdf" : "unlock_pdf",
      { input: input.path, password, outputDir: outDir },
    );
    if (mine !== job) return false;
    lockResult.set({
      kind,
      outputPath: result.output_path,
      outputSize: result.output_size,
      pageCount: result.page_count,
    });
    return true;
  } catch (e) {
    if (mine === job) lockError.set(errorMessage(e));
    return false;
  } finally {
    if (mine === job) isLocking.set(false);
  }
}
