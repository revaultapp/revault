import { get, writable, derived } from "svelte/store";
import { errorMessage, invoke } from "#lib/ipc/index.ts";
import { activity } from "#lib/shared/activity.ts";
import { activeTool } from "#lib/shared/nav.ts";
import { recordResult } from "#lib/shared/savings.ts";
import {
  isBoolean,
  isStringOrNull,
  oneOf,
  persisted,
  persistedWithGlobalDefault,
} from "#lib/shared/utils.ts";
import {
  defaultOutputDir,
  defaultImagePreset,
  isQualityPreset,
} from "#lib/features/settings/settings.ts";
import { photoBatch, photoPhase, type PhotoFile } from "./photoBatch.ts";

export type FileStatus = "pending" | "compressing" | "done" | "error" | "cancelled";
export type OutputFormat = "Jpeg" | "Png" | "Webp" | "Avif";
export type QualityPreset = "Smallest" | "Balanced" | "HighQuality";

export interface CompressFile extends PhotoFile {
  status: FileStatus;
  alreadyOptimal?: boolean;
}

interface CompressionResult {
  input_path: string;
  output_path: string;
  original_size: number;
  compressed_size: number;
  already_optimal: boolean;
  error: string | null;
}

export interface PreviewResult {
  input_path: string;
  original_size: number;
  compressed_size: number;
  may_increase: boolean;
  error: string | null;
}

export interface PreviewResponse {
  total_original_bytes: number;
  sample_results: PreviewResult[];
}

export interface SavingsEstimate {
  estimatedSavedBytes: number;
  sampleRatio: number;
  filesMayIncrease: number;
  sampleSize: number;
  totalOriginalBytes: number;
}

export const files = writable<CompressFile[]>([]);
// Global default (Settings → Defaults) seeds this store at init and tracks it
// live: picking a preset in Settings applies here immediately. Changes made on
// the Optimize page still persist as the new last-used value, and "remember
// last use" (null) never overrides them.
export const qualityPreset = persistedWithGlobalDefault<QualityPreset>(
  "compress_quality_preset",
  "Balanced",
  defaultImagePreset,
  isQualityPreset,
);
export const format = persisted<OutputFormat | null>(
  "compress_format",
  null,
  oneOf(null, "Jpeg", "Png", "Webp", "Avif"),
);
export const outputDir = persisted<string | null>("compress-output-dir", null, isStringOrNull);
export const resolvedOutputDir = derived(
  [outputDir, defaultOutputDir],
  ([$out, $def]) => $out ?? $def,
);
export const isCompressing = writable(false);
export const batch = photoBatch("Compress");
export const phase = photoPhase(files, isCompressing);
export const isEstimating = writable(false);
export const stripGps = persisted<boolean>("compress_strip_gps", false, isBoolean);

export const summary = derived(files, ($files) => {
  const done = $files.filter((f) => f.status === "done");
  const failed = $files.filter((f) => f.status === "error");
  const pending = $files.filter((f) => f.status === "pending" || f.status === "compressing");
  const savedBytes = Math.max(
    0,
    done.reduce((acc, f) => acc + (f.size - (f.outputSize ?? f.size)), 0),
  );
  return { done: done.length, failed: failed.length, pending: pending.length, savedBytes };
});

export async function addFiles(paths: string[]) {
  let newPaths: string[] = [];
  files.update((current) => {
    const existing = new Set(current.map((f) => f.path));
    const newFiles: CompressFile[] = paths
      .filter((p) => !existing.has(p))
      .map((p) => ({
        path: p,
        name: p.split(/[\\/]/).pop() ?? p,
        size: 0,
        status: "pending" as const,
      }));
    newPaths = newFiles.map((f) => f.path);
    return [...current, ...newFiles];
  });
  if (newPaths.length === 0) return;
  // Sizes for the file list before the run (same as Convert/Resize).
  try {
    const bytes = await invoke<number[]>("get_file_sizes", { paths: newPaths });
    const sizes = new Map(newPaths.map((path, i) => [path, bytes[i]]));
    files.update((current) =>
      current.map((f) => {
        const size = sizes.get(f.path);
        return size && f.status === "pending" ? { ...f, size } : f;
      }),
    );
  } catch {
    // sizes stay at 0: the row falls back to "Ready"
  }
}

export function removeFile(path: string) {
  files.update((current) => current.filter((f) => f.path !== path));
}

export function clearFiles() {
  files.set([]);
  isCompressing.set(false);
}

/**
 * Estimate compression savings by:
 * 1. Reading sizes of ALL files (for accurate total)
 * 2. Compressing a sample (5 largest) to get compression ratio
 * 3. Applying ratio to total for accurate estimate
 */
export async function estimateSavings(
  allFiles: CompressFile[],
  preset: QualityPreset,
  fmt: OutputFormat | null,
): Promise<SavingsEstimate | null> {
  if (allFiles.length === 0) return null;

  isEstimating.set(true);
  try {
    const allPaths = allFiles.map((f) => f.path);

    const response = await invoke<PreviewResponse>("preview_compress", {
      allPaths,
      qualityPreset: preset,
      format: fmt,
    });

    const { total_original_bytes, sample_results } = response;

    let sampleOriginal = 0;
    let sampleCompressed = 0;
    let filesMayIncrease = 0;
    let validResults = 0;

    for (const r of sample_results) {
      if (r.error) continue;
      sampleOriginal += r.original_size;
      sampleCompressed += r.compressed_size;
      if (r.may_increase) filesMayIncrease++;
      validResults++;
    }

    if (validResults === 0) return null;

    const sampleRatio = sampleCompressed / sampleOriginal;
    const estimatedCompressed = Math.round(total_original_bytes * sampleRatio);
    const estimatedSavedBytes = total_original_bytes - estimatedCompressed;

    return {
      estimatedSavedBytes,
      sampleRatio,
      filesMayIncrease,
      sampleSize: validResults,
      totalOriginalBytes: total_original_bytes,
    };
  } catch {
    return null;
  } finally {
    isEstimating.set(false);
  }
}

/**
 * What compressing the list would save: `undefined` while it is being worked out, `null` when no
 * photo could be tried. The last figure stays until the next one is ready.
 */
export const estimate = derived<
  [typeof phase, typeof files, typeof qualityPreset, typeof format, typeof activeTool],
  SavingsEstimate | null | undefined
>(
  [phase, files, qualityPreset, format, activeTool],
  ([$phase, $files, $preset, $format, $tool], set) => {
    if ($phase !== "ready") set(undefined);
    if ($phase !== "ready" || $tool !== "compress") return;
    let stale = false;
    // Debounced: each estimate runs real sample compressions in Rust, and files/preset change in bursts.
    const timer = setTimeout(async () => {
      const result = await estimateSavings($files, $preset, $format);
      if (!stale) set(result);
    }, 300);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  },
);

export async function start() {
  const paths = get(files).map((f) => f.path);
  if (paths.length === 0) return;
  isCompressing.set(true);
  files.update((all) => all.map((f) => ({ ...f, status: "pending" as const })));
  try {
    const results = await batch.run<CompressionResult>("compress_images", paths, {
      qualityPreset: get(qualityPreset),
      format: get(format),
      outputDir: get(resolvedOutputDir),
      stripGps: get(stripGps),
    });
    files.update((all) =>
      all.map((f) => {
        const r = results.get(f.path);
        if (r === undefined) return f;
        if (r === null) return { ...f, status: "cancelled" as const };
        if (r.error)
          return { ...f, status: "error" as const, error: r.error, size: r.original_size };
        return {
          ...f,
          status: "done" as const,
          outputSize: r.compressed_size,
          outputPath: r.output_path,
          size: r.original_size,
          alreadyOptimal: r.already_optimal,
        };
      }),
    );
  } catch (err) {
    files.update((all) =>
      all.map((f) =>
        f.status === "pending" ? { ...f, status: "error" as const, error: errorMessage(err) } : f,
      ),
    );
  }
  const { done, savedBytes } = get(summary);
  if (done > 0) {
    const doneFiles = get(files).filter((f) => f.status === "done");
    const originalBytes = doneFiles.reduce((acc, f) => acc + f.size, 0);
    const compressedBytes = doneFiles.reduce((acc, f) => acc + (f.outputSize ?? f.size), 0);
    const paths = doneFiles.map((f) => f.path);
    recordResult("img", done, originalBytes, compressedBytes, savedBytes, paths);
    activity.add({ type: "compress", fileCount: done, savedBytes });
  }
  isCompressing.set(false);
}
