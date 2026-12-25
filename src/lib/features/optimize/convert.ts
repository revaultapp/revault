import { writable, derived } from "svelte/store";
import { invoke } from "#lib/ipc/index.ts";
import { isLinux } from "#lib/shared/platform.ts";
import type { BaseFile } from "#lib/shared/types.ts";
import { defaultOutputDir } from "#lib/features/settings/settings.ts";
import { photoBatch } from "./photoBatch.ts";

export type FileStatus = "pending" | "converting" | "done" | "error" | "cancelled";
export type TargetFormat = "Jpeg" | "Png" | "Webp" | "Avif";

export interface ConvertFile extends BaseFile {
  size: number;
  status: FileStatus;
  sourceFormat: string;
  outputPath?: string;
  outputSize?: number;
  error?: string;
}

export const files = writable<ConvertFile[]>([]);
export const targetFormat = writable<TargetFormat>("Jpeg");
export const outputDir = writable<string | null>(null);
export const resolvedOutputDir = derived(
  [outputDir, defaultOutputDir],
  ([$out, $def]) => $out ?? $def,
);
export const isConverting = writable(false);
export const convertBatch = photoBatch("Convert");
export const selectedPlatforms = writable<string[]>([]);
export const heicBannerDismissed = writable(false);

export const hasHeicFiles = derived(
  files,
  ($files) => !isLinux && $files.some((f) => /\.heic$/i.test(f.path)),
);

export const summary = derived(files, ($files) => {
  const done = $files.filter((f) => f.status === "done");
  return {
    done: done.length,
    failed: $files.filter((f) => f.status === "error").length,
    pending: $files.filter((f) => f.status === "pending" || f.status === "converting").length,
    savedBytes: Math.max(
      0,
      done.reduce((acc, f) => acc + ((f.size ?? 0) - (f.outputSize ?? f.size ?? 0)), 0),
    ),
  };
});

export async function addFiles(paths: string[]) {
  let newPaths: string[] = [];
  let hasHeic = false;
  files.update((current) => {
    const existing = new Set(current.map((f) => f.path));
    const newFiles: ConvertFile[] = paths
      .filter((p) => !existing.has(p))
      .map((p) => ({
        path: p,
        name: p.split(/[\\/]/).pop() ?? p,
        size: 0,
        status: "pending" as const,
        sourceFormat: p.split(".").pop()?.toUpperCase() ?? "?",
      }));
    newPaths = newFiles.map((f) => f.path);
    hasHeic = newFiles.some((f) => /\.heic$/i.test(f.path));
    return [...current, ...newFiles];
  });
  if (hasHeic) {
    heicBannerDismissed.set(false);
  }
  if (newPaths.length === 0) return;
  try {
    const bytes = await invoke<number[]>("get_file_sizes", { paths: newPaths });
    const sizes = new Map(newPaths.map((path, i) => [path, bytes[i]]));
    files.update((current) =>
      current.map((f) => {
        const size = sizes.get(f.path);
        return size ? { ...f, size } : f;
      }),
    );
  } catch {
    // sizes stay at 0, not critical
  }
}

export function removeFile(path: string) {
  files.update((current) => current.filter((f) => f.path !== path));
}

export function clearFiles() {
  files.set([]);
  isConverting.set(false);
  selectedPlatforms.set([]);
  heicBannerDismissed.set(false);
}
