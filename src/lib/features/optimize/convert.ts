import { get, writable, derived } from "svelte/store";
import { errorMessage, invoke } from "#lib/ipc/index.ts";
import { activity } from "#lib/shared/activity.ts";
import { t } from "#lib/shared/locale.svelte.ts";
import { isLinux } from "#lib/shared/platform.ts";
import { recordResult, savings } from "#lib/shared/savings.ts";
import { defaultOutputDir } from "#lib/features/settings/settings.ts";
import { qualityPreset, stripGps } from "./compress.ts";
import { photoBatch, photoPhase, type PhotoFile } from "./photoBatch.ts";

export type FileStatus = "pending" | "converting" | "done" | "error" | "cancelled";
export type TargetFormat = "Jpeg" | "Png" | "Webp" | "Avif";

export interface ConvertFile extends PhotoFile {
  status: FileStatus;
  sourceFormat: string;
}

interface ConversionResult {
  input_path: string;
  output_path: string;
  original_size: number;
  compressed_size: number;
  error: string | null;
}

interface SocialCopy {
  input_path: string;
  output_path: string;
  original_size: number;
  resized_size: number;
  error: string | null;
}

/** The networks a copy can be made for, and the box it has to fit in. */
export const PLATFORMS = [
  { id: "instagram-portrait", label: "platformInstagramPortrait", width: 1080, height: 1350 },
  { id: "instagram-square", label: "platformInstagramSquare", width: 1080, height: 1080 },
  { id: "youtube", label: "platformYoutube", width: 1280, height: 720 },
  { id: "linkedin", label: "platformLinkedin", width: 1200, height: 627 },
  { id: "tiktok", label: "platformTiktok", width: 1080, height: 1920 },
];

export const files = writable<ConvertFile[]>([]);
export const targetFormat = writable<TargetFormat>("Jpeg");
export const outputDir = writable<string | null>(null);
export const resolvedOutputDir = derived(
  [outputDir, defaultOutputDir],
  ([$out, $def]) => $out ?? $def,
);
export const isConverting = writable(false);
export const batch = photoBatch("Convert");
export const phase = photoPhase(files, isConverting);
export const selectedPlatforms = writable<string[]>([]);
export const heicBannerDismissed = writable(false);

/** JPEG is what the notice recommends, so with JPEG chosen it has nothing to say. */
export const showHeicNotice = derived(
  [files, targetFormat, heicBannerDismissed],
  ([$files, $format, $dismissed]) =>
    !isLinux &&
    !$dismissed &&
    $format !== "Jpeg" &&
    $files.some((f) => /\.(heic|heif)$/i.test(f.path)),
);

export const summary = derived(files, ($files) => ({
  done: $files.filter((f) => f.status === "done").length,
  failed: $files.filter((f) => f.status === "error").length,
  pending: $files.filter((f) => f.status === "pending" || f.status === "converting").length,
}));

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

export async function start() {
  const paths = get(files).map((f) => f.path);
  if (paths.length === 0) return;
  isConverting.set(true);
  files.update((all) => all.map((f) => ({ ...f, status: "pending" as const })));
  try {
    const results = await batch.run<ConversionResult>("convert_images", paths, {
      format: get(targetFormat),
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
          outputSize: r.compressed_size,
          size: r.original_size,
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
  const doneFiles = get(files).filter((f) => f.status === "done");
  if (doneFiles.length > 0) {
    const originalBytes = doneFiles.reduce((acc, f) => acc + f.size, 0);
    const compressedBytes = doneFiles.reduce((acc, f) => acc + (f.outputSize ?? f.size), 0);
    const savedBytes = originalBytes - compressedBytes;
    const paths = doneFiles.map((f) => f.path);
    recordResult("img", doneFiles.length, originalBytes, compressedBytes, savedBytes, paths);
    const heicCount = doneFiles.filter((f) => /\.(heic|heif)$/i.test(f.path)).length;
    if (heicCount > 0) savings.incrementHeic(heicCount);
    activity.add({ type: "convert", fileCount: doneFiles.length, savedBytes });
  }
  isConverting.set(false);
}

export async function startSocialExport() {
  const platforms = PLATFORMS.filter((p) => get(selectedPlatforms).includes(p.id));
  const paths = get(files).map((f) => f.path);
  if (platforms.length === 0 || paths.length === 0) return;
  isConverting.set(true);
  const settings = {
    qualityPreset: get(qualityPreset),
    outputDir: get(resolvedOutputDir),
    stripGps: get(stripGps),
  };
  batch.begin(paths.length, { ...settings, networks: platforms.length });
  try {
    files.update((all) => all.map((f) => ({ ...f, status: "pending" as const })));
    // The last copy of each photo that got one: a photo counts once, however many platforms.
    const written: SocialCopy[] = [];
    // Photo by photo, so a cancel leaves the finished ones with every platform they need.
    for (const [index, path] of paths.entries()) {
      let copy: SocialCopy | undefined;
      let error: string | undefined;
      for (const { id, width, height } of platforms) {
        if (get(batch.cancelling)) break;
        try {
          const [result] = await batch.invoke<SocialCopy[]>("resize_images", {
            ...settings,
            tool: "Convert",
            paths: [path],
            width,
            height,
            mode: "Fit",
            suffix: `_${id}`,
          });
          if (result?.error) error ??= result.error;
          else if (result) copy = result;
          else if (!get(batch.cancelling)) error ??= t("convert.noResult");
        } catch (err) {
          error ??= errorMessage(err);
        }
      }
      if (copy) written.push(copy);
      // One verdict from all the platforms: a failure always shows, "cancelled" means no copy.
      files.update((all) =>
        all.map((f) => {
          if (f.path !== path) return f;
          if (error !== undefined) return { ...f, status: "error" as const, error };
          if (!copy) return { ...f, status: "cancelled" as const };
          return {
            ...f,
            status: "done" as const,
            outputPath: copy.output_path,
            outputSize: copy.resized_size,
            size: copy.original_size,
          };
        }),
      );
      batch.progress.set({ current: index + 1, total: paths.length });
    }
    if (written.length > 0) {
      const originalBytes = written.reduce((acc, r) => acc + r.original_size, 0);
      const compressedBytes = written.reduce((acc, r) => acc + r.resized_size, 0);
      const savedBytes = originalBytes - compressedBytes;
      const copied = written.map((r) => r.input_path);
      recordResult("img", written.length, originalBytes, compressedBytes, savedBytes, copied);
      activity.add({ type: "convert", fileCount: written.length, savedBytes });
    }
  } finally {
    isConverting.set(false);
  }
}
