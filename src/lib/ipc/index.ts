// The app's single Tauri boundary: nothing outside src/lib/ipc/ may import
// @tauri-apps/* (enforced by boundary.test.ts).
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

export { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
export { getCurrentWebview } from "@tauri-apps/api/webview";
export { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
export { getCurrentWindow } from "@tauri-apps/api/window";
export { open } from "@tauri-apps/plugin-dialog";
export { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";

export async function browseOutputDir(): Promise<string | null> {
  const dir = await open({ directory: true, multiple: false });
  return typeof dir === "string" ? dir : null;
}

/**
 * Runs `work` with a Tauri event listener attached, guaranteeing the listener
 * is removed on every exit path — including a rejection from `listen()`
 * itself. Replaces the listen-before-try pattern that could leave stores
 * stuck in a busy state if listen() rejected outside the caller's try/catch.
 */
export async function withListener<T, P>(
  event: string,
  onEvent: (payload: P) => void,
  work: () => Promise<T>,
): Promise<T> {
  let unlisten: (() => void) | null = null;
  try {
    unlisten = await listen<P>(event, (e) => onEvent(e.payload));
    return await work();
  } finally {
    unlisten?.();
  }
}
