import { derived, writable } from "svelte/store";
import { history, monthlySeries, type SavingsKind } from "./history";

const SAVED_KEY = "revault_saved_bytes";
const OPS_KEY = "revault_operations_count";
const HEIC_KEY = "revault_heic_count";
const ORIG_KEY = "revault_original_bytes";
const COMP_KEY = "revault_compressed_bytes";

export interface SavingsState {
  totalSavedBytes: number;
  filesProcessed: number;
  operationsCount: number;
  heicCount: number;
  totalOriginalBytes: number;
  totalCompressedBytes: number;
}

function safeParse(key: string): number {
  try {
    const val = localStorage.getItem(key);
    if (val === null) return 0;
    const n = Number(val);
    return Number.isFinite(n) ? n : 0;
  } catch {
    return 0;
  }
}

function persist(key: string, value: number) {
  try {
    localStorage.setItem(key, String(value));
  } catch {
    // localStorage unavailable or quota exceeded — state still updated in-memory
  }
}

function createSavingsStore() {
  const { subscribe, update } = writable<SavingsState>({
    totalSavedBytes: safeParse(SAVED_KEY),
    filesProcessed: safeParse("revault_files_processed"),
    operationsCount: safeParse(OPS_KEY),
    heicCount: safeParse(HEIC_KEY),
    totalOriginalBytes: safeParse(ORIG_KEY),
    totalCompressedBytes: safeParse(COMP_KEY),
  });

  return {
    subscribe,
    add(bytes: number) {
      if (bytes <= 0) return;
      update((s) => {
        const next = { ...s, totalSavedBytes: s.totalSavedBytes + bytes };
        persist(SAVED_KEY, next.totalSavedBytes);
        return next;
      });
    },
    incrementOps(count: number) {
      if (count <= 0) return;
      update((s) => {
        const next = {
          ...s,
          operationsCount: s.operationsCount + count,
          filesProcessed: s.filesProcessed + count,
        };
        persist(OPS_KEY, next.operationsCount);
        persist("revault_files_processed", next.filesProcessed);
        return next;
      });
    },
    incrementHeic(count: number) {
      if (count <= 0) return;
      update((s) => {
        const next = { ...s, heicCount: s.heicCount + count };
        persist(HEIC_KEY, next.heicCount);
        return next;
      });
    },
    addOriginalBytes(bytes: number) {
      if (bytes <= 0) return;
      update((s) => {
        const next = { ...s, totalOriginalBytes: s.totalOriginalBytes + bytes };
        persist(ORIG_KEY, next.totalOriginalBytes);
        return next;
      });
    },
    addCompressedBytes(bytes: number) {
      if (bytes <= 0) return;
      update((s) => {
        const next = { ...s, totalCompressedBytes: s.totalCompressedBytes + bytes };
        persist(COMP_KEY, next.totalCompressedBytes);
        return next;
      });
    },
  };
}

export const savings = createSavingsStore();
export { createSavingsStore };

/**
 * One finished Compress/Convert/PDF batch: all-time totals (Dashboard KPIs,
 * Sidebar badge) plus the monthly history. `saved` defaults to the net delta;
 * callers that clamp per file pass their own. With `paths`, the source files,
 * the batch also joins the latest jobs, with its net delta: what its own page says.
 */
export function recordResult(
  kind: SavingsKind,
  ops: number,
  original: number,
  compressed: number,
  saved = original - compressed,
  paths: string[] = [],
) {
  savings.incrementOps(ops);
  savings.addOriginalBytes(original);
  savings.addCompressedBytes(compressed);
  savings.add(saved);
  history.recordSavings(kind, original, compressed, saved);
  history.recordJob(kind, paths, original, original - compressed);
}

/**
 * The last 12 months, each with `upTo`: everything saved until its end. Counted back from the
 * all-time total, so the last bar is the total however many older months were dropped. Months
 * past the last one, stored while the clock ran ahead, count only in that last bar.
 */
export const savedUpTo = derived([savings, history, monthlySeries], ([$savings, $h, $series]) =>
  $series.map((month, i) => {
    const later = Object.entries($h.months)
      .filter(([key]) => i < $series.length - 1 && key > month.key)
      .reduce((acc, [, m]) => acc + m.img + m.vid + m.pdf, 0);
    return { ...month, upTo: Math.max(0, $savings.totalSavedBytes - later) };
  }),
);
