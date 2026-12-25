import { get, writable, derived } from "svelte/store";
import type { Readable } from "svelte/store";
import { errorMessage, invoke } from "#lib/ipc/index.ts";
import { isStringOrNull, persisted } from "#lib/shared/utils.ts";
import { defaultOutputDir } from "#lib/features/settings/settings.ts";
import { qualityPreset, stripGps } from "./compress.ts";
import { photoBatch, photoPhase, type PhotoFile } from "./photoBatch.ts";

export type FileStatus = "pending" | "resizing" | "done" | "error" | "cancelled";
export type ResizeMode = "Fit" | "Exact";

export interface ResizeFile extends PhotoFile {
  status: FileStatus;
  outputWidth?: number;
  outputHeight?: number;
  originalWidth?: number;
  originalHeight?: number;
}

interface ResizeResult {
  input_path: string;
  output_path: string;
  original_width: number;
  original_height: number;
  new_width: number;
  new_height: number;
  original_size: number;
  resized_size: number;
  error: string | null;
}

export const files = writable<ResizeFile[]>([]);
export const isResizing = writable(false);
export const batch = photoBatch("Resize");
export const phase = photoPhase(files, isResizing);
export const outputDir = persisted<string | null>("resize-output-dir", null, isStringOrNull);
export const resolvedOutputDir = derived(
  [outputDir, defaultOutputDir],
  ([$out, $def]) => $out ?? $def,
);
export const resizeMode = writable<ResizeMode>("Fit");
export const width = writable(1920);
export const height = writable(1080);

/** Mirrors Rust core's MAX_IMAGE_DIMENSION; resize targets above it are rejected. */
export const MAX_DIMENSION = 8192;

/** Rust takes width/height as u32; the number inputs can yield null or decimals. */
export function isValidDimension(n: number | null): boolean {
  return Number.isInteger(n) && n! >= 1 && n! <= MAX_DIMENSION;
}

export function willUpscale(
  file: Pick<ResizeFile, "originalWidth" | "originalHeight">,
  targetWidth: number,
  targetHeight: number,
  mode: ResizeMode,
): boolean {
  if (file.originalWidth === undefined || file.originalHeight === undefined) return false;
  if (mode === "Exact") {
    return targetWidth > file.originalWidth || targetHeight > file.originalHeight;
  }
  return targetWidth > file.originalWidth && targetHeight > file.originalHeight;
}

/** The size a photo will have. Mirrors Rust core's `fit_dimensions`. */
export function targetSize(
  [w, h]: [number, number],
  targetWidth: number,
  targetHeight: number,
  mode: ResizeMode,
): [number, number] {
  if (mode === "Exact") return [targetWidth, targetHeight];
  const ratio = Math.min(targetWidth / w, targetHeight / h);
  return [Math.max(1, Math.round(w * ratio)), Math.max(1, Math.round(h * ratio))];
}

export const summary = derived(files, ($files) => ({
  done: $files.filter((f) => f.status === "done").length,
  failed: $files.filter((f) => f.status === "error").length,
  pending: $files.filter((f) => f.status === "pending" || f.status === "resizing").length,
}));

export const dimensionsValid = derived(
  [width, height],
  ([$width, $height]) => isValidDimension($width) && isValidDimension($height),
);

export const upscaleCount: Readable<number> = derived(
  [files, width, height, resizeMode],
  ([$files, $width, $height, $resizeMode]) =>
    $files.filter((f) => willUpscale(f, $width, $height, $resizeMode)).length,
);

export async function addFiles(paths: string[]) {
  let newPaths: string[] = [];
  files.update((current) => {
    const existing = new Set(current.map((f) => f.path));
    const newFiles: ResizeFile[] = paths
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
  // Applied in groups: an update copies and redraws the whole list, too slow once per photo.
  const dimensions = new Map<string, [number, number]>();
  const apply = () => {
    if (dimensions.size === 0) return;
    files.update((current) =>
      current.map((f) => {
        const [originalWidth, originalHeight] = dimensions.get(f.path) ?? [];
        return originalWidth === undefined ? f : { ...f, originalWidth, originalHeight };
      }),
    );
    dimensions.clear();
  };
  const timer = setInterval(apply, 100);
  await Promise.allSettled(
    newPaths.map(async (path) => {
      // On failure the dimensions stay undefined — the warning simply won't show.
      dimensions.set(path, await invoke<[number, number]>("get_image_dimensions", { path }));
    }),
  );
  clearInterval(timer);
  apply();
}

export function removeFile(path: string) {
  files.update((current) => current.filter((f) => f.path !== path));
}

export function clearFiles() {
  files.set([]);
  isResizing.set(false);
}

export async function start() {
  const paths = get(files).map((f) => f.path);
  if (paths.length === 0 || !get(dimensionsValid)) return;
  isResizing.set(true);
  files.update((all) => all.map((f) => ({ ...f, status: "pending" as const })));
  try {
    const results = await batch.run<ResizeResult>("resize_images", paths, {
      tool: "Resize",
      width: get(width),
      height: get(height),
      mode: get(resizeMode),
      qualityPreset: get(qualityPreset),
      outputDir: get(resolvedOutputDir),
      stripGps: get(stripGps),
    });
    files.update((all) =>
      all.map((f) => {
        const r = results.get(f.path);
        if (r === undefined) return f;
        if (r === null) return { ...f, status: "cancelled" as const };
        if (r.error) return { ...f, status: "error" as const, error: r.error };
        return {
          ...f,
          status: "done" as const,
          outputPath: r.output_path,
          outputWidth: r.new_width,
          outputHeight: r.new_height,
          originalWidth: r.original_width,
          originalHeight: r.original_height,
          size: r.original_size,
          outputSize: r.resized_size,
        };
      }),
    );
  } catch (err) {
    files.update((all) =>
      all.map((f) =>
        f.status === "pending" ? { ...f, status: "error" as const, error: errorMessage(err) } : f,
      ),
    );
  } finally {
    isResizing.set(false);
  }
}
