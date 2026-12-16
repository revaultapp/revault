import { writable, derived } from "svelte/store";
import type { BaseFile } from "#lib/shared/types.ts";
import { isStringOrNull, persisted } from "#lib/shared/utils.ts";
import { defaultOutputDir } from "#lib/features/settings/settings.ts";

export const outputDir = persisted<string | null>(
  "revault-privacy-outputDir",
  null,
  isStringOrNull,
);
export const resolvedOutputDir = derived(
  [outputDir, defaultOutputDir],
  ([$out, $def]) => $out ?? $def,
);

export interface PrivacyFile extends BaseFile {
  status: "pending" | "scanning" | "scanned" | "stripping" | "done" | "error";
  gps?: string;
  device?: string;
  datetime?: string;
  author?: string;
  technical?: string;
  hasMetadata?: boolean;
  outputPath?: string;
  originalSize?: number;
  strippedSize?: number;
  error?: string;
}

export const files = writable<PrivacyFile[]>([]);
export const isProcessing = writable(false);
export const stripGps = writable(true);
export const stripDevice = writable(true);
export const stripDatetime = writable(false);
export const stripAuthor = writable(true);

export const summary = derived(files, ($f) => ({
  scanned: $f.filter((f) => f.status === "scanned" || f.status === "done").length,
  stripped: $f.filter((f) => f.status === "done").length,
  failed: $f.filter((f) => f.status === "error").length,
}));

export function addFiles(paths: string[]) {
  files.update((curr) => {
    const existing = new Set(curr.map((f) => f.path));
    const newPaths = paths.filter((p) => {
      if (existing.has(p)) return false;
      existing.add(p);
      return true;
    });
    return [
      ...curr,
      ...newPaths.map((p) => ({
        path: p,
        name: p.split(/[\\/]/).pop() ?? p,
        status: "pending" as const,
      })),
    ];
  });
}

export function removeFile(path: string) {
  files.update((curr) => curr.filter((f) => f.path !== path));
}

export function clearFiles() {
  files.set([]);
  isProcessing.set(false);
}
