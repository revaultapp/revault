import { derived, writable, type Readable, type Writable } from "svelte/store";
import { cancellable, isCancelled, withListener } from "#lib/ipc/index.ts";
import type { BaseFile } from "#lib/shared/types.ts";
import type { QualityPreset } from "./compress.ts";

/** Mirrors Rust's `PhotoTool`: the page a batch belongs to. */
export type PhotoTool = "Compress" | "Convert" | "Resize";

export interface BatchProgress {
  tool: PhotoTool;
  current: number;
  total: number;
}

/** What a batch was asked to do. The page's own settings can change while it runs. */
export interface BatchArgs {
  qualityPreset?: QualityPreset;
  outputDir?: string | null;
  stripGps?: boolean;
  [more: string]: unknown;
}

/** One photo of any of the three lists. */
export interface PhotoFile extends BaseFile {
  size: number;
  status: "pending" | "done" | "error" | "cancelled";
  outputPath?: string;
  outputSize?: number;
  error?: string;
}

/** What the page needs from `compress.ts`, `convert.ts` and `resize.ts` alike. */
export interface PhotoStore {
  files: Readable<PhotoFile[]>;
  phase: Readable<Phase>;
  summary: Readable<{ done: number; failed: number }>;
  batch: ReturnType<typeof photoBatch>;
  outputDir: Writable<string | null>;
  resolvedOutputDir: Readable<string | null>;
  addFiles(paths: string[]): void;
  removeFile(path: string): void;
  clearFiles(): void;
  /** Back to before any run, to choose again: the failed ones too. */
  again(): void;
  start(): void;
}

/** A photo as it was before any run. */
export const unrun = <F extends PhotoFile>(file: F): F => ({
  ...file,
  status: "pending",
  outputPath: undefined,
  outputSize: undefined,
  error: undefined,
});

export const photoSummary = ($files: PhotoFile[]) => ({
  done: $files.filter((f) => f.status === "done").length,
  failed: $files.filter((f) => f.status === "error").length,
});

/** `done` only when every photo has finished: after a cancel, or with new ones, there is work left. */
export type Phase = "empty" | "ready" | "working" | "done";

export const photoPhase = (files: Readable<BaseFile[]>, running: Readable<boolean>) =>
  derived([files, running], ([$files, $running]): Phase => {
    if ($running) return "working";
    if ($files.length === 0) return "empty";
    const finished = $files.every((f) => f.status === "done" || f.status === "error");
    return finished && $files.some((f) => f.status === "done") ? "done" : "ready";
  });

/** Progress and Cancel of one page's photo batches. */
export function photoBatch(tool: PhotoTool) {
  const progress = writable({ current: 0, total: 0 });
  /** What the batch that runs, or the last one, was asked to do. */
  const asked = writable<BatchArgs>({});
  const job = cancellable("cancel_photo_batch", { tool });

  function begin(total: number, args: BatchArgs) {
    job.begin();
    asked.set(args);
    progress.set({ current: 0, total });
  }

  /** Runs a batch command. Answers each photo's result by path, `null` for one the cancel left undone. */
  async function run<T extends { input_path: string }>(
    command: string,
    paths: string[],
    args: BatchArgs,
  ): Promise<Map<string, T | null>> {
    begin(paths.length, args);
    const results = await withListener<T[], BatchProgress>(
      "photo-batch-progress",
      (p) => {
        if (p.tool === tool) progress.set(p);
      },
      () => job.invoke<T[]>(command, { paths, ...args }),
    ).catch((e) => {
      if (isCancelled(e)) return []; // cancelled before it was sent: no photo was touched
      throw e;
    });
    const done = new Map(results.map((r) => [r.input_path, r]));
    return new Map(paths.map((path) => [path, done.get(path) ?? null]));
  }

  return { ...job, progress, asked, begin, run };
}
