// The app's single Tauri boundary: nothing outside src/lib/ipc/ may import
// @tauri-apps/* (enforced by boundary.test.ts).
import { get, writable } from "svelte/store";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { open as dialogOpen } from "@tauri-apps/plugin-dialog";

export { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
export { getCurrentWebview } from "@tauri-apps/api/webview";
export { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
export { getCurrentWindow } from "@tauri-apps/api/window";
export { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";

/**
 * The native file picker. No WebDriver can drive an OS dialog, so in builds made
 * with `VITE_E2E=1` (`pnpm e2e` only) a spec can preset the answer on
 * `window.__REVAULT_E2E_PICK__`; it is used once. Vite replaces
 * `import.meta.env.VITE_E2E` at build time, so normal builds drop this branch.
 */
export const open = ((options) => {
  if (import.meta.env.VITE_E2E) {
    const g = globalThis as { __REVAULT_E2E_PICK__?: unknown };
    const picked = g.__REVAULT_E2E_PICK__;
    delete g.__REVAULT_E2E_PICK__;
    if (picked !== undefined) return Promise.resolve(picked);
  }
  return dialogOpen(options);
}) as typeof dialogOpen;

/** How every ReVault command rejects (`revault_core::Error` in Rust; see ARCHITECTURE.md, Key decisions). */
export type IpcError = { kind: "cancelled" } | { kind: "failed"; message: string };

export function isCancelled(e: unknown): boolean {
  return (e as { kind?: unknown } | null)?.kind === "cancelled";
}

/** Readable text for any rejection: an IpcError, a plugin's plain string, or an Error. */
export function errorMessage(e: unknown): string {
  if (isCancelled(e)) return "cancelled";
  const message = (e as { message?: unknown } | null)?.message;
  return typeof message === "string" ? message : String(e);
}

export async function browseOutputDir(): Promise<string | null> {
  const dir = await open({ directory: true, multiple: false });
  return typeof dir === "string" ? dir : null;
}

export interface CloudFolder {
  label: string;
  path: string;
}

let cloudFoldersOnce: Promise<CloudFolder[]> | undefined;

/** Synced cloud folders found on disk (Rust `cloud::detect_cloud_folders`), detected once per session. */
export function cloudFolders(): Promise<CloudFolder[]> {
  cloudFoldersOnce ??= invoke<CloudFolder[]>("detect_cloud_folders").catch(() => []);
  return cloudFoldersOnce;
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

/**
 * The Cancel of jobs that run one at a time, obeyed at any moment. Rust can only stop a job it
 * already knows: one not sent yet is never sent, and one the cancel overtook gets it again.
 */
export function cancellable(cancelCommand: string, cancelArgs?: Record<string, unknown>) {
  /** Set by `cancel` until `begin`. */
  const cancelling = writable(false);
  const sendCancel = () => invoke<void>(cancelCommand, cancelArgs).catch(() => {});

  return {
    cancelling,
    begin: () => cancelling.set(false),
    cancel() {
      cancelling.set(true);
      return sendCancel();
    },
    /** Sends a job. Rejects as cancelled, without sending it, after a `cancel`. */
    async invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
      if (get(cancelling)) throw { kind: "cancelled" } satisfies IpcError;
      const again = setInterval(() => {
        if (get(cancelling)) void sendCancel();
      }, 250);
      try {
        return await invoke<T>(command, args);
      } finally {
        clearInterval(again);
      }
    },
  };
}

/** Paths the OS file manager sent (right-click verbs, Open With), validated in Rust (`revault_core::open`). */
export interface OpenRequest {
  action: "optimize" | "privacy" | "dedupe" | "password";
  files: string[];
  folders: string[];
}

/**
 * Calls `handle` for every OpenRequest: the ones queued before the window
 * loaded (a launch from the file manager) and each one that arrives later.
 */
export async function onOpenRequests(handle: (req: OpenRequest) => void): Promise<() => void> {
  const drain = async () => {
    for (const req of await invoke<OpenRequest[]>("take_open_requests")) handle(req);
  };
  const unlisten = await listen("open-paths", () => void drain());
  await drain();
  return unlisten;
}
