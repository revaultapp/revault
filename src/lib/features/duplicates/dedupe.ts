import { writable, get } from "svelte/store";
import { errorMessage, invoke, withListener } from "#lib/ipc/index.ts";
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

let scanRequestId = 0;

export function setMode(m: "exact" | "similar") {
  scanMode.set(m);
  clearResults();
}

export async function scanForDuplicates(paths: string[], recursive = true) {
  const requestId = ++scanRequestId;
  isScanning.set(true);
  duplicateGroups.set([]);
  totalFound.set(0);
  scanError.set(null);
  scanProgress.set(null);
  scanComplete.set(false);
  notDownloaded.set(0);
  skippedLibraries.set(0);

  try {
    // Progress events from Rust — scoped to this call via the request id.
    const result = await withListener<FindDuplicatesResult, ScanProgress>(
      "dedupe-progress",
      (p) => {
        if (requestId !== scanRequestId || p.request_id !== requestId) return;
        scanProgress.set(p);
      },
      () =>
        invoke<FindDuplicatesResult>("find_duplicates", {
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
  try {
    await invoke("cancel_dedupe_scan");
  } catch (err) {
    scanError.set(errorMessage(err));
  }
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
}

/** Bytes reclaimable in a group: every file but the largest (the kept original), minus files already deleted. */
export function wastedBytes(group: DuplicateGroup, deleted: Set<string>): number {
  const [, ...dupes] = [...group.files].sort((a, b) => b.size - a.size);
  return dupes.reduce((acc, f) => (deleted.has(f.path) ? acc : acc + f.size), 0);
}
