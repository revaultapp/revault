import { afterEach, beforeEach, describe, it, expect, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as dialogOpen } from "@tauri-apps/plugin-dialog";
import {
  cancellable,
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

describe("cancellable", () => {
  const mockInvoke = vi.mocked(invoke);
  const cancels = () =>
    mockInvoke.mock.calls.filter(([command]) => command === "cancel_job").length;

  beforeEach(() => {
    vi.useFakeTimers();
    mockInvoke.mockReset();
  });
  afterEach(() => void vi.useRealTimers());

  it("repeats a cancel that overtook its job, and stops when the job ends", async () => {
    let end!: (value: string) => void;
    mockInvoke.mockImplementation(((command: string) =>
      command === "run_job"
        ? new Promise((resolve) => (end = resolve))
        : Promise.resolve()) as never);
    const job = cancellable("cancel_job", { tool: "Resize" });
    const running = job.invoke("run_job", { path: "/a" });
    await vi.advanceTimersByTimeAsync(1000);
    expect(cancels()).toBe(0);

    // Reached the backend first and found no job to stop.
    await job.cancel();
    expect(mockInvoke).toHaveBeenLastCalledWith("cancel_job", { tool: "Resize" });
    expect(cancels()).toBe(1);
    await vi.advanceTimersByTimeAsync(300);
    expect(cancels()).toBe(2);

    end("done");
    expect(await running).toBe("done");
    await vi.advanceTimersByTimeAsync(1000);
    expect(cancels()).toBe(2);
  });

  it("never sends a job cancelled before it, and sends the next one after begin", async () => {
    const job = cancellable("cancel_job");
    mockInvoke.mockResolvedValue("done");
    await job.cancel();
    await expect(job.invoke("run_job")).rejects.toEqual({ kind: "cancelled" });
    expect(mockInvoke).not.toHaveBeenCalledWith("run_job", undefined);

    job.begin();
    expect(await job.invoke("run_job")).toBe("done");
  });

  it("does not reject when the cancel command fails", async () => {
    mockInvoke.mockRejectedValue({ kind: "failed", message: "poisoned" });
    await expect(cancellable("cancel_job").cancel()).resolves.toBeUndefined();
  });
});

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
