import { afterEach, describe, it, expect, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as dialogOpen } from "@tauri-apps/plugin-dialog";
import {
  cloudFolders,
  errorMessage,
  isCancelled,
  onOpenRequests,
  open,
  withListener,
} from "./index";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(async () => "from-dialog") }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(),
}));

const mockListen = listen as ReturnType<typeof vi.fn>;

describe("withListener", () => {
  it("attaches, forwards payloads, and unlistens after work resolves", async () => {
    const unlisten = vi.fn();
    let handler: ((e: { payload: unknown }) => void) | undefined;
    mockListen.mockImplementationOnce(
      async (_evt: string, cb: (e: { payload: unknown }) => void) => {
        handler = cb;
        return unlisten;
      },
    );
    const seen: unknown[] = [];
    const result = await withListener(
      "test-evt",
      (p) => seen.push(p),
      async () => {
        handler?.({ payload: 42 });
        return "done";
      },
    );
    expect(result).toBe("done");
    expect(seen).toEqual([42]);
    expect(unlisten).toHaveBeenCalledOnce();
  });

  it("unlistens even when work rejects", async () => {
    const unlisten = vi.fn();
    mockListen.mockImplementationOnce(async () => unlisten);
    await expect(
      withListener(
        "test-evt",
        () => {},
        async () => {
          throw new Error("boom");
        },
      ),
    ).rejects.toThrow("boom");
    expect(unlisten).toHaveBeenCalledOnce();
  });

  it("propagates a listen() rejection without invoking work", async () => {
    mockListen.mockRejectedValueOnce(new Error("ipc down"));
    const work = vi.fn();
    await expect(withListener("test-evt", () => {}, work)).rejects.toThrow("ipc down");
    expect(work).not.toHaveBeenCalled();
  });
});

describe("IPC error helpers", () => {
  it("isCancelled is a tag check, not a substring match", () => {
    expect(isCancelled({ kind: "cancelled" })).toBe(true);
    expect(isCancelled({ kind: "failed", message: "cancelled" })).toBe(false);
    expect(isCancelled("cancelled")).toBe(false);
    expect(isCancelled(new Error("cancelled"))).toBe(false);
    expect(isCancelled(null)).toBe(false);
    expect(isCancelled(undefined)).toBe(false);
  });

  it("errorMessage reads IpcErrors, plain strings and Error objects", () => {
    expect(errorMessage({ kind: "failed", message: "disk full" })).toBe("disk full");
    expect(errorMessage({ kind: "cancelled" })).toBe("cancelled");
    expect(errorMessage("plugin said no")).toBe("plugin said no");
    expect(errorMessage(new Error("boom"))).toBe("boom");
    expect(errorMessage(null)).toBe("null");
    expect(errorMessage(42)).toBe("42");
  });
});

describe("cloudFolders", () => {
  it("detects once per session and treats a failure as no folders", async () => {
    vi.mocked(invoke).mockRejectedValueOnce(new Error("boom"));

    expect(await cloudFolders()).toEqual([]);
    expect(await cloudFolders()).toEqual([]);
    expect(invoke).toHaveBeenCalledTimes(1);
  });
});

describe("onOpenRequests", () => {
  it("drains requests queued before load, then each time open-paths fires", async () => {
    const mockInvoke = vi.mocked(invoke);
    const unlisten = vi.fn();
    let fire: (() => void) | undefined;
    mockListen.mockImplementationOnce(async (_evt: string, cb: () => void) => {
      fire = cb;
      return unlisten;
    });
    const early = { action: "optimize", files: ["/a.jpg"], folders: [] };
    const later = { action: "dedupe", files: [], folders: ["/photos"] };
    mockInvoke.mockResolvedValueOnce([early]).mockResolvedValueOnce([later]);
    const handle = vi.fn();

    const stop = await onOpenRequests(handle);
    expect(mockListen).toHaveBeenLastCalledWith("open-paths", expect.any(Function));
    expect(handle).toHaveBeenCalledWith(early);

    fire?.();
    await vi.waitFor(() => expect(handle).toHaveBeenCalledWith(later));
    expect(mockInvoke).toHaveBeenCalledWith("take_open_requests");
    stop();
    expect(unlisten).toHaveBeenCalledOnce();
  });
});

describe("open (file picker e2e seam)", () => {
  const g = globalThis as { __REVAULT_E2E_PICK__?: unknown };
  afterEach(() => {
    vi.unstubAllEnvs();
    delete g.__REVAULT_E2E_PICK__;
  });

  it("ignores a preset pick in normal builds", async () => {
    g.__REVAULT_E2E_PICK__ = ["/tmp/a.jpg"];
    expect(await open({ multiple: true })).toBe("from-dialog");
  });

  it("returns a preset pick once in e2e builds, then falls back to the dialog", async () => {
    vi.stubEnv("VITE_E2E", "1");
    g.__REVAULT_E2E_PICK__ = ["/tmp/a.jpg"];
    expect(await open({ multiple: true })).toEqual(["/tmp/a.jpg"]);
    expect(await open({ multiple: true })).toBe("from-dialog");
    expect(dialogOpen).toHaveBeenCalledTimes(1);
  });
});
