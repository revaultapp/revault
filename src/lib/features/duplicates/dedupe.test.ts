import { describe, it, expect, beforeEach, vi } from "vitest";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  duplicateGroups,
  isScanning,
  scanError,
  scanProgress,
  scanComplete,
  notDownloaded,
  skippedLibraries,
  totalFound,
  cancelScan,
  clearResults,
  scanForDuplicates,
  wastedBytes,
  copiesToTrash,
  moveToTrash,
  deletedPaths,
  freedBytes,
} from "./dedupe";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

const mockInvoke = vi.mocked(invoke);
const mockListen = vi.mocked(listen);
let progressHandler:
  | ((event: {
      payload: { request_id?: number; current: number; total: number; phase: string };
    }) => void)
  | undefined;

describe("dedupe store", () => {
  beforeEach(() => {
    clearResults();
    isScanning.set(false);
    mockInvoke.mockReset();
    progressHandler = undefined;
    mockListen.mockReset();
    mockListen.mockImplementation(async (_event, handler) => {
      progressHandler = handler as typeof progressHandler;
      return () => {};
    });
  });

  it("clearResults resets all state", () => {
    duplicateGroups.set([
      { hash: "abc", distance: 0, max_distance: 0, files: [{ path: "a", size: 1, modified: 0 }] },
    ]);
    totalFound.set(5);
    scanError.set("oops");
    scanProgress.set({ current: 3, total: 10, phase: "hashing" });

    clearResults();

    expect(get(duplicateGroups)).toEqual([]);
    expect(get(totalFound)).toBe(0);
    expect(get(scanError)).toBeNull();
    expect(get(scanProgress)).toBeNull();
  });

  it("scanForDuplicates on error sets scanError and clears isScanning", async () => {
    mockInvoke.mockRejectedValueOnce(new Error("scan failed"));

    await scanForDuplicates(["/some/folder"]);

    expect(get(scanError)).toBe("scan failed");
    expect(get(isScanning)).toBe(false);
  });

  it("totalFound counts files minus one per group", async () => {
    mockInvoke.mockResolvedValueOnce({
      groups: [
        {
          hash: "abc",
          distance: 0,
          max_distance: 0,
          files: [
            { path: "a", size: 1, modified: 0 },
            { path: "b", size: 1, modified: 0 },
            { path: "c", size: 1, modified: 0 },
          ],
        },
      ],
      total_scanned: 3,
      errors: [],
    });

    await scanForDuplicates(["/some/folder"]);

    // 3 files in group - 1 = 2 duplicates
    expect(get(totalFound)).toBe(2);
    expect(get(duplicateGroups)).toHaveLength(1);
    expect(get(scanComplete)).toBe(true);
  });

  it("reports online-only files and photo libraries the scan skipped, and clears them with the results", async () => {
    mockInvoke.mockResolvedValueOnce({
      groups: [],
      total_scanned: 0,
      errors: [],
      not_downloaded: 4,
      skipped_libraries: 1,
    });

    await scanForDuplicates(["/cloud"]);
    expect(get(notDownloaded)).toBe(4);
    expect(get(skippedLibraries)).toBe(1);

    clearResults();
    expect(get(notDownloaded)).toBe(0);
    expect(get(skippedLibraries)).toBe(0);
  });

  it("passes a requestId and ignores progress for other requests", async () => {
    let resolveScan: (value: unknown) => void = () => {};
    mockInvoke.mockReturnValueOnce(
      new Promise((resolve) => {
        resolveScan = resolve;
      }),
    );

    const scanPromise = scanForDuplicates(["/some/folder"]);
    await Promise.resolve();

    const findArgs = mockInvoke.mock.calls[0][1] as { requestId: number };
    const requestId = findArgs.requestId;
    expect(mockInvoke).toHaveBeenCalledWith("find_duplicates", {
      paths: ["/some/folder"],
      recursive: true,
      mode: "exact",
      requestId,
    });

    progressHandler?.({
      payload: { request_id: requestId + 1, current: 9, total: 10, phase: "hashing" },
    });
    expect(get(scanProgress)).toBeNull();

    progressHandler?.({
      payload: { request_id: requestId, current: 3, total: 10, phase: "hashing" },
    });
    expect(get(scanProgress)).toEqual({
      request_id: requestId,
      current: 3,
      total: 10,
      phase: "hashing",
    });

    resolveScan({ groups: [], total_scanned: 0, errors: [] });
    await scanPromise;
  });

  it("cancelScan invokes Rust cancellation and prevents stale scan results", async () => {
    let resolveScan: (value: unknown) => void = () => {};
    mockInvoke.mockImplementation((command) => {
      if (command === "find_duplicates") {
        return new Promise((resolve) => {
          resolveScan = resolve;
        });
      }
      return Promise.resolve(null);
    });

    const scanPromise = scanForDuplicates(["/some/folder"]);
    await Promise.resolve();

    await cancelScan();

    expect(mockInvoke).toHaveBeenCalledWith("cancel_dedupe_scan", undefined);
    expect(get(isScanning)).toBe(false);

    resolveScan({
      groups: [
        {
          hash: "stale",
          distance: 0,
          max_distance: 0,
          files: [
            { path: "a", size: 1, modified: 0 },
            { path: "b", size: 1, modified: 0 },
          ],
        },
      ],
      total_scanned: 2,
      errors: [],
    });
    await scanPromise;

    expect(get(duplicateGroups)).toEqual([]);
    expect(get(totalFound)).toBe(0);
  });

  it("a cancel before the scan reaches the backend stops it, and the next one runs", async () => {
    const started = () => mockInvoke.mock.calls.filter(([cmd]) => cmd === "find_duplicates").length;
    mockInvoke.mockResolvedValue({ groups: [], total_scanned: 0, errors: [] });
    let listening!: (unlisten: () => void) => void;
    mockListen.mockReturnValueOnce(new Promise((resolve) => (listening = resolve)));

    const cancelled = scanForDuplicates(["/some/folder"]);
    await cancelScan();
    // The next scan may begin while the cancelled one still waits for its listener.
    const next = scanForDuplicates(["/some/folder"]);
    listening(() => {});
    await Promise.all([cancelled, next]);

    expect(started()).toBe(1);
    expect(get(scanError)).toBeNull();
    expect(get(scanComplete)).toBe(true);
  });

  it("ignores stale scan results after clearResults", async () => {
    let resolveScan: (value: unknown) => void = () => {};
    mockInvoke.mockReturnValueOnce(
      new Promise((resolve) => {
        resolveScan = resolve;
      }),
    );

    const scanPromise = scanForDuplicates(["/some/folder"]);
    clearResults();
    resolveScan({
      groups: [
        {
          hash: "stale",
          distance: 0,
          max_distance: 0,
          files: [
            { path: "a", size: 1, modified: 0 },
            { path: "b", size: 1, modified: 0 },
          ],
        },
      ],
      total_scanned: 2,
      errors: [],
    });
    await scanPromise;

    expect(get(duplicateGroups)).toEqual([]);
    expect(get(totalFound)).toBe(0);
    expect(get(isScanning)).toBe(false);
    expect(get(scanComplete)).toBe(false);
  });

  it("clearResults during a scan cancels the backend scan", async () => {
    mockInvoke.mockImplementation((command) =>
      command === "find_duplicates" ? new Promise(() => {}) : Promise.resolve(null),
    );

    void scanForDuplicates(["/some/folder"]);
    await Promise.resolve();
    clearResults();

    expect(mockInvoke).toHaveBeenCalledWith("cancel_dedupe_scan", undefined);
    expect(get(isScanning)).toBe(false);
  });

  it("wastedBytes keeps the first file (Rust's keeper) and skips deleted duplicates", () => {
    const group = {
      hash: "g",
      distance: 0,
      max_distance: 0,
      files: [
        // The keeper can be smaller than a copy: a higher-resolution original beats a heavier one.
        { path: "keep", size: 10, modified: 0 },
        { path: "big", size: 50, modified: 0 },
        { path: "mid", size: 20, modified: 0 },
      ],
    };
    expect(wastedBytes(group, new Set())).toBe(70);
    expect(wastedBytes(group, new Set(["mid"]))).toBe(50);
  });

  it("moves only copies in bulk and counts freed bytes however they were moved", () => {
    const groups = [
      {
        hash: "a",
        distance: 0,
        max_distance: 0,
        files: [
          { path: "a-keep", size: 40, modified: 0 },
          { path: "a-copy", size: 50, modified: 0 },
        ],
      },
      {
        hash: "b",
        distance: 0,
        max_distance: 0,
        files: [
          { path: "b-keep", size: 9, modified: 0 },
          { path: "b-copy1", size: 7, modified: 0 },
          { path: "b-copy2", size: 5, modified: 0 },
        ],
      },
    ];
    // One copy already moved by hand: the bulk move leaves it and every keeper alone.
    const deleted = new Set(["b-copy1"]);
    expect(copiesToTrash(groups, deleted).map((c) => [c.file.path, c.kept.path])).toEqual([
      ["a-copy", "a-keep"],
      ["b-copy2", "b-keep"],
    ]);
    expect(freedBytes(groups, deleted)).toBe(7);
    expect(freedBytes(groups, new Set(["a-copy", "b-copy1", "b-copy2"]))).toBe(62);
  });

  it("says each reason why copies stayed once, and forgets them when the next move works", async () => {
    const file = (path: string) => ({ path, size: 1, modified: 0 });
    const copies = ["a", "b", "c", "d", "e"].map((n) => ({
      file: file(`/p/${n}.jpg`),
      kept: file("/p/keep.jpg"),
    }));
    const failed = (n: string, rest: object) => ({ path: `/p/${n}.jpg`, success: false, ...rest });
    mockInvoke.mockResolvedValueOnce([
      failed("a", { error: "“a.jpg” is in use (/p/a.jpg)" }),
      failed("b", { error: "“b.jpg” is in use (/p/b.jpg)" }),
      failed("c", { error: "from the core", changed: true }),
      failed("d", { error: "from the core", changed: true }),
      failed("e", { error: "no Trash on this disk" }),
    ]);
    await moveToTrash(copies);
    const said = get(scanError)!.split(" · ");
    expect(said).toHaveLength(3);
    expect(said[0]).toBe("“a.jpg” is in use (/p/a.jpg)");
    expect(said[1]).toMatch(/^2 copies were not moved/);
    expect(said[2]).toBe("no Trash on this disk");

    mockInvoke.mockResolvedValueOnce([{ path: "/p/a.jpg", success: true }]);
    await moveToTrash(copies.slice(0, 1));
    expect(get(scanError)).toBeNull();
  });

  it("a double click on one copy is not told that the copy is gone", async () => {
    const file = (path: string) => ({ path, size: 1, modified: 0 });
    const copies = [{ file: file("copy"), kept: file("keep") }];
    mockInvoke.mockResolvedValueOnce([{ path: "copy", success: true }]);
    mockInvoke.mockResolvedValueOnce([{ path: "copy", success: false, changed: true }]);
    await Promise.all([moveToTrash(copies), moveToTrash(copies)]);
    expect(get(deletedPaths)).toEqual(new Set(["copy"]));
    expect(get(scanError)).toBeNull();
  });
});
