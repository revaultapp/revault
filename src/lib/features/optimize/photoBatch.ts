import { get, writable } from "svelte/store";
import { invoke, withListener } from "#lib/ipc/index.ts";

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
  /** Set by Cancel until the next batch begins; the photos being encoded still finish. */
  const cancelling = writable(false);

  const sendCancel = () => invoke("cancel_photo_batch", { tool }).catch(() => {});

  function begin(total: number) {
    cancelling.set(false);
    progress.set({ current: 0, total });
  }

  function cancel() {
    cancelling.set(true);
    return sendCancel();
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
        if (p.tool !== tool) return;
        progress.set(p);
        // Rust still reports after a cancel only for the last photos, or if the cancel got there
        // before the batch did and found nothing to stop.
        if (get(cancelling)) void sendCancel();
      },
      // Cancelled while the listener was being attached: there is no batch to stop yet.
      async () => (get(cancelling) ? [] : invoke<T[]>(command, { paths, ...args })),
    );
    const done = new Map(results.map((r) => [r.input_path, r]));
    return new Map(paths.map((path) => [path, done.get(path) ?? null]));
  }

  return { progress, cancelling, begin, cancel, run };
}
