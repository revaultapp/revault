import { writable, get } from "svelte/store";
import { cancellable, errorMessage, invoke, withListener } from "#lib/ipc/index.ts";
import { t } from "#lib/shared/locale.svelte.ts";
import { oneOf, persisted } from "#lib/shared/utils.ts";

export interface DuplicateFile {
  path: string;
  size: number;
  modified: number;
}

export interface DuplicateGroup {
  hash: string;
  distance: number;
  max_distance: number;
  /** The file to keep comes first (chosen in Rust: resolution, then sharpness, then bytes); the rest are copies. */
  files: DuplicateFile[];
}

export interface FindDuplicatesResult {
  groups: DuplicateGroup[];
  total_scanned: number;
  errors: string[];
  not_downloaded: number;
  skipped_libraries: number;
}

export interface ScanProgress {
  request_id?: number;
  current: number;
  total: number;
  phase: string;
}

export const scanMode = persisted<"exact" | "similar">(
  "dedupe-scan-mode",
  "exact",
  oneOf("exact", "similar"),
);

export const duplicateGroups = writable<DuplicateGroup[]>([]);
export const isScanning = writable(false);
export const totalFound = writable(0);
export const scanError = writable<string | null>(null);
export const scanProgress = writable<ScanProgress | null>(null);
// True only after a scan finished successfully: lets the UI tell "no duplicates" from "not scanned / cancelled".
export const scanComplete = writable(false);
// Online-only cloud files the last scan left alone rather than download.
export const notDownloaded = writable(0);
// Photo libraries managed by another app (Photos, Lightroom...) the scan never entered.
export const skippedLibraries = writable(0);
// Files and folders the last scan could not read: a copy in there would not show.
export const unreadable = writable(0);
// The search lives here, not in the page, so leaving Duplicates mid-scan or after it loses nothing.
export const selectedFolders = writable<string[]>([]);
// Copies moved to the Trash since the last search, one by one or all at once.
export const deletedPaths = writable<Set<string>>(new Set());
// The bulk move to the Trash is running. An update waits for it (updates.ts).
export const isMovingToTrash = writable(false);

let scanRequestId = 0;
// One per scan: a new scan may start before a cancelled one has ended.
let scanJob = cancellable("cancel_dedupe_scan");

export function setMode(m: "exact" | "similar") {
  scanMode.set(m);
  clearResults();
}

export async function scanForDuplicates(paths: string[], recursive = true) {
  const requestId = ++scanRequestId;
  const job = (scanJob = cancellable("cancel_dedupe_scan"));
  isScanning.set(true);
  duplicateGroups.set([]);
  totalFound.set(0);
  scanError.set(null);
  scanProgress.set(null);
  scanComplete.set(false);
  notDownloaded.set(0);
  skippedLibraries.set(0);
  unreadable.set(0);

  try {
    // Progress events from Rust — scoped to this call via the request id.
    const result = await withListener<FindDuplicatesResult, ScanProgress>(
      "dedupe-progress",
      (p) => {
        if (requestId !== scanRequestId || p.request_id !== requestId) return;
        scanProgress.set(p);
      },
      () =>
        job.invoke<FindDuplicatesResult>("find_duplicates", {
          paths,
          recursive,
          mode: get(scanMode),
          requestId,
        }),
    );
    if (requestId !== scanRequestId) return;
    const total = result.groups.reduce((acc, g) => acc + g.files.length - 1, 0);
    duplicateGroups.set(result.groups);
    totalFound.set(total);
    notDownloaded.set(result.not_downloaded);
    skippedLibraries.set(result.skipped_libraries);
    unreadable.set(result.errors.length);
    scanComplete.set(true);
  } catch (err) {
    if (requestId !== scanRequestId) return;
    scanError.set(errorMessage(err));
  } finally {
    if (requestId === scanRequestId) {
      isScanning.set(false);
      scanProgress.set(null);
    }
  }
}

export async function cancelScan() {
  if (!get(isScanning)) return;
  scanRequestId++;
  isScanning.set(false);
  scanProgress.set(null);
  await scanJob.cancel();
}

export function clearResults() {
  // The backend refuses a new scan while one runs, so stop it rather than just ignoring its result.
  if (get(isScanning)) void cancelScan();
  scanRequestId++;
  isScanning.set(false);
  duplicateGroups.set([]);
  totalFound.set(0);
  scanError.set(null);
  scanProgress.set(null);
  scanComplete.set(false);
  notDownloaded.set(0);
  skippedLibraries.set(0);
  unreadable.set(0);
  selectedFolders.set([]);
  deletedPaths.set(new Set());
}

/** Bytes reclaimable in a group: every copy not deleted yet. */
export function wastedBytes(group: DuplicateGroup, deleted: Set<string>): number {
  const [, ...copies] = group.files;
  return copies.reduce((acc, f) => (deleted.has(f.path) ? acc : acc + f.size), 0);
}

/** A copy to move, and the photo of its group that stays: the backend looks at both again. */
export interface CopyToTrash {
  file: DuplicateFile;
  kept: DuplicateFile;
}

/** The copies a bulk move sends to the Trash: never a group's keeper, never one already gone. */
export function copiesToTrash(groups: DuplicateGroup[], deleted: Set<string>): CopyToTrash[] {
  return groups.flatMap(({ files: [kept, ...copies] }) =>
    copies.filter((f) => !deleted.has(f.path)).map((file) => ({ file, kept })),
  );
}

/** Moves copies to the Trash, one or all. What could not be moved stays in the results. */
export async function moveToTrash(copies: CopyToTrash[]) {
  scanError.set(null);
  try {
    const results = await invoke<
      { path: string; success: boolean; error?: string; changed?: boolean }[]
    >("delete_files", { copies });
    const moved = results.filter((r) => r.success).map((r) => r.path);
    deletedPaths.update((gone) => new Set([...gone, ...moved]));
    // Asked twice (a double click), the second finds it gone: it is in the Trash already.
    const failed = results.filter((r) => !r.success && !get(deletedPaths).has(r.path));
    if (failed.length > 0) scanError.set(reasons(failed));
  } catch (e) {
    scanError.set(errorMessage(e));
  }
}

/** Why copies stayed: each reason once, although the system names the file in its own. */
function reasons(failed: { path: string; error?: string; changed?: boolean }[]) {
  const count = failed.filter((r) => r.changed).length;
  const said = new Map<string, string>();
  for (const { path, error, changed } of failed) {
    const reason = changed
      ? t(count === 1 ? "analyze.changedSinceOne" : "analyze.changedSinceOther", { count })
      : (error ?? t("analyze.failedToDeleteFile"));
    const kind = reason.replaceAll(path, "").replaceAll(path.split(/[\\/]/).pop()!, "");
    if (!said.has(kind)) said.set(kind, reason);
  }
  return [...said.values()].join(" · ");
}

/** Bytes freed so far, however the copies were moved (one by one or all at once). */
export function freedBytes(groups: DuplicateGroup[], deleted: Set<string>): number {
  return groups
    .flatMap((g) => g.files)
    .reduce((acc, f) => (deleted.has(f.path) ? acc + f.size : acc), 0);
}
