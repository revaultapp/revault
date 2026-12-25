import { writable } from "svelte/store";
import { cancellable, isCancelled, withListener } from "#lib/ipc/index.ts";

/** Mirrors Rust's `PhotoTool`: the page a batch belongs to. */
export type PhotoTool = "Compress" | "Convert" | "Resize";

export interface BatchProgress {
  tool: PhotoTool;
  current: number;
  total: number;
}

/** Progress and Cancel of one page's photo batches. */
export function photoBatch(tool: PhotoTool) {
  const progress = writable({ current: 0, total: 0 });
  const job = cancellable("cancel_photo_batch", { tool });

  function begin(total: number) {
    job.begin();
    progress.set({ current: 0, total });
  }

  /** Runs a batch command. Answers each photo's result by path, `null` for one the cancel left undone. */
  async function run<T extends { input_path: string }>(
    command: string,
    paths: string[],
    args: Record<string, unknown>,
  ): Promise<Map<string, T | null>> {
    begin(paths.length);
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

  return { progress, cancelling: job.cancelling, begin, cancel: job.cancel, run };
}
