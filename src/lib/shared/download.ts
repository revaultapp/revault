import { get, writable } from "svelte/store";
import { cancellable, invoke, isCancelled, withListener } from "#lib/ipc/index.ts";

export type DownloadStatus = "checking" | "needs_download" | "downloading" | "ready";

/** Payload of every `*-download-progress` event (Rust `commands::emit_download_progress`). */
export interface DownloadProgress {
  downloaded: number;
  total: number;
  percent: number;
}

const NO_PROGRESS: DownloadProgress = { downloaded: 0, total: 0, percent: 0 };

/**
 * Status, progress and actions of a component fetched on first use (FFmpeg, the OCR models).
 * `job` is the Cancel that stops the download, if there is one.
 */
export function onDemandDownload(
  check: string,
  download: string,
  progressEvent: string,
  job?: ReturnType<typeof cancellable>,
) {
  const status = writable<DownloadStatus>("checking");
  const progress = writable<DownloadProgress>(NO_PROGRESS);
  return {
    status,
    progress,
    async check(): Promise<void> {
      if (get(status) === "downloading") return; // it would offer the download again meanwhile
      status.set("checking");
      try {
        status.set((await invoke<boolean>(check)) ? "ready" : "needs_download");
      } catch {
        status.set("needs_download");
      }
    },
    /** Rejects on failure (not on cancel) so the download gate can show its error. */
    async download(): Promise<void> {
      job?.begin();
      status.set("downloading");
      progress.set(NO_PROGRESS);
      try {
        await withListener<void, DownloadProgress>(
          progressEvent,
          (p) => progress.set(p),
          () => (job ?? { invoke }).invoke(download),
        );
        status.set("ready");
      } catch (e) {
        status.set("needs_download");
        if (!isCancelled(e)) throw e;
      }
    },
  };
}
