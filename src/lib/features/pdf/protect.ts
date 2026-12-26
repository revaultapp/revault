// --- Protect / Unlock: 1 PDF -> 1 password-protected or decrypted copy ---
// The password is never put in a store: it lives in the panel's local state
// and is passed straight to the command.
import { derived, get, writable } from "svelte/store";
import { errorMessage, invoke } from "#lib/ipc/index.ts";
import type { MergeResultInfo } from "./pdf.ts";

export type LockKind = "protect" | "unlock";

export const lockFile = writable<{ path: string; name: string; size?: number } | null>(null);
/** The PDFs whose copy is being written, on screen or not. */
const locking = writable<string[]>([]);
export const isLocking = derived(locking, ($locking) => $locking.length > 0);
/** The one on screen is among them: a PDF from outside may have taken its place. */
export const isLockingShown = derived(
  [locking, lockFile],
  ([$locking, $file]) => $file !== null && $locking.includes($file.path),
);
export const lockResult = writable<(MergeResultInfo & { kind: LockKind }) | null>(null);
export const lockError = writable<string | null>(null);

export async function setLockFile(path: string) {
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
  lockFile.set(null);
  lockResult.set(null);
  lockError.set(null);
}

/** True once the copy is written, if its PDF is still the one on screen. */
export async function lockPdf(
  kind: LockKind,
  password: string,
  outDir: string | null,
): Promise<boolean> {
  const input = get(lockFile);
  if (!input || get(isLockingShown)) return false;
  const shown = () => get(lockFile)?.path === input.path;
  locking.update((paths) => [...paths, input.path]);
  lockError.set(null);
  try {
    const result = await invoke<{ output_path: string; output_size: number; page_count: number }>(
      kind === "protect" ? "protect_pdf" : "unlock_pdf",
      { input: input.path, password, outputDir: outDir },
    );
    if (!shown()) return false;
    lockResult.set({
      kind,
      outputPath: result.output_path,
      outputSize: result.output_size,
      pageCount: result.page_count,
    });
    return true;
  } catch (e) {
    if (shown()) lockError.set(errorMessage(e));
    return false;
  } finally {
    locking.update((paths) => paths.filter((path) => path !== input.path));
  }
}
