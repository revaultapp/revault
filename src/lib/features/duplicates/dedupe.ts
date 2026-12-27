import { writable, get } from "svelte/store";
import { cancellable, errorMessage, invoke, withListener } from "#lib/ipc/index.ts";
import { history } from "#lib/shared/history.ts";
import { t } from "#lib/shared/locale.svelte.ts";
import { formatCount, oneOf, persisted } from "#lib/shared/utils.ts";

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
// Photos the last scan looked at.
export const totalScanned = writable(0);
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
// Copies are on their way to the Trash, one or all. An update waits for them (updates.ts).
export const isMovingToTrash = writable(false);
export const movingCount = writable(0);
// The warning about a copy that could not be moved is put away. `scanError` stays: Home's figure is old.
export const errorRead = writable(false);

let scanRequestId = 0;
let searchedAt = 0;

/** Tells Home what is left of this search. */
function recordLeft() {
  const left = copiesToTrash(get(duplicateGroups), get(deletedPaths));
  // "None left" would be a guess when part of the folder was not looked at.
  const unseen = get(unreadable) + get(notDownloaded) + get(skippedLibraries);
  if (left.length === 0 && unseen > 0) return history.setDuplicates(null);
  history.setDuplicates({
    ts: searchedAt,
    mode: get(scanMode),
    copies: left.length,
    bytes: left.reduce((acc, { file }) => acc + file.size, 0),
    old: get(scanError) !== null,
  });
}

deletedPaths.subscribe((gone) => {
  if (gone.size === 0) return;
  // A move that ends after its search was cleared: nothing left to count it against.
  if (get(duplicateGroups).length === 0) history.setDuplicates(null);
  else recordLeft();
});
// A copy that could not be moved may no longer be there.
scanError.subscribe((error) => {
  if (error !== null) history.markDuplicatesOld();
});
// One per scan: a new scan may start before a cancelled one has ended.
let scanJob = cancellable("cancel_dedupe_scan");
// Settles when the last search has ended in the backend, which takes one at a time: a cancelled
// one still finishes the photos it has in hand.
let lastScan: Promise<unknown> = Promise.resolve();

export function setMode(m: "exact" | "similar") {
  scanMode.set(m);
  clearResults();
}

export async function scanForDuplicates(paths: string[], recursive = true) {
  const requestId = ++scanRequestId;
  history.markDuplicatesOld();
  const job = (scanJob = cancellable("cancel_dedupe_scan"));
  const previous = lastScan;
  isScanning.set(true);
  duplicateGroups.set([]);
  totalFound.set(0);
  totalScanned.set(0);
  scanError.set(null);
  scanProgress.set(null);
  scanComplete.set(false);
  notDownloaded.set(0);
  skippedLibraries.set(0);
  unreadable.set(0);

  try {
    // Progress events from Rust — scoped to this call via the request id.
    const scan = withListener<FindDuplicatesResult, ScanProgress>(
      "dedupe-progress",
      (p) => {
        if (requestId !== scanRequestId || p.request_id !== requestId) return;
        scanProgress.set(p);
      },
      async () => {
        await previous;
        return job.invoke<FindDuplicatesResult>("find_duplicates", {
          paths,
          recursive,
          mode: get(scanMode),
          requestId,
        });
      },
    );
    lastScan = scan.catch(() => {});
    const result = await scan;
    if (requestId !== scanRequestId) return;
    const total = result.groups.reduce((acc, g) => acc + g.files.length - 1, 0);
    duplicateGroups.set(result.groups);
    totalFound.set(total);
    totalScanned.set(result.total_scanned);
    notDownloaded.set(result.not_downloaded);
    skippedLibraries.set(result.skipped_libraries);
    unreadable.set(result.errors.length);
    scanComplete.set(true);
    searchedAt = Date.now();
    recordLeft();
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
  history.markDuplicatesOld();
  isScanning.set(false);
  duplicateGroups.set([]);
  totalFound.set(0);
  totalScanned.set(0);
  scanError.set(null);
  scanProgress.set(null);
  scanComplete.set(false);
  notDownloaded.set(0);
  skippedLibraries.set(0);
  unreadable.set(0);
  selectedFolders.set([]);
  deletedPaths.set(new Set());
}

/**
 * Moves copies to the Trash, one or all. Only what the results still show as a copy goes: never a
 * group's keeper, which goes along so that the backend looks again at both before it moves the
 * copy. It also refuses files inside another app's photo library (#128).
 */
export async function moveToTrash(paths: string[]) {
  const wanted = new Set(paths);
  const copies = copiesToTrash(get(duplicateGroups), get(deletedPaths)).filter(({ file }) =>
    wanted.has(file.path),
  );
  if (copies.length === 0 || get(isMovingToTrash)) return;
  const fail = (message: string) => {
    errorRead.set(false);
    scanError.set(message);
  };
  isMovingToTrash.set(true);
  // The warning is about the last move: this one says anew what it could not do.
  errorRead.set(true);
  movingCount.set(copies.length);
  try {
    const results = await invoke<
      { path: string; success: boolean; error?: string; changed?: boolean }[]
    >("delete_files", { copies });
    const moved = results.filter((r) => r.success).map((r) => r.path);
    if (moved.length > 0) deletedPaths.update((gone) => new Set([...gone, ...moved]));
    // Each reason once, although the system names the file in its own.
    const reasons = new Map<string, { name: string; error: string; count: number }>();
    for (const r of results.filter((r) => !r.success)) {
      const name = baseName(r.path);
      const error = r.changed ? t("analyze.changedSince") : (r.error ?? "");
      const kind = error.replaceAll(r.path, "").replaceAll(name, "");
      const count = (reasons.get(kind)?.count ?? 0) + 1;
      reasons.set(kind, { name, error, ...reasons.get(kind), count });
    }
    if (reasons.size > 0)
      fail(
        [...reasons.values()]
          .map(({ count, ...first }) =>
            t(count === 1 ? "analyze.moveFailedOne" : "analyze.moveFailedOther", {
              count: formatCount(count),
              ...first,
            }),
          )
          .join(" · "),
      );
  } catch (e) {
    fail(errorMessage(e));
  } finally {
    isMovingToTrash.set(false);
  }
}

/** The last part of a path, or the path itself for a disk ("C:\\", "/"). */
export const baseName = (path: string) => path.split(/[\\/]/).findLast(Boolean) ?? path;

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

/** The copies that can go to the Trash: never a group's keeper, never one already gone. */
export function copiesToTrash(groups: DuplicateGroup[], deleted: Set<string>): CopyToTrash[] {
  return groups.flatMap(({ files: [kept, ...copies] }) =>
    copies.filter((f) => !deleted.has(f.path)).map((file) => ({ file, kept })),
  );
}

/** Bytes freed so far, however the copies were moved (one by one or all at once). */
export function freedBytes(groups: DuplicateGroup[], deleted: Set<string>): number {
  return groups
    .flatMap((g) => g.files)
    .reduce((acc, f) => (deleted.has(f.path) ? acc + f.size : acc), 0);
}
