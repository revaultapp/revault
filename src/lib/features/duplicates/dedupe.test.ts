import { describe, it, expect, beforeEach, vi } from "vitest";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  duplicateGroups,
  isScanning,
  moveToTrash,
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
  freedBytes,
  deletedPaths,
  errorRead,
  setMode,
} from "./dedupe";
import { history } from "#lib/shared/history.ts";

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
    await vi.waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith("find_duplicates", expect.anything()),
    );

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
    await vi.waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith("find_duplicates", expect.anything()),
    );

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

  it("a search right after Cancel waits for the cancelled one to end", async () => {
    // The backend takes one search at a time, and a cancelled one still finishes its photos.
    const running: { end: () => void }[] = [];
    mockInvoke.mockImplementation((command) => {
      if (command !== "find_duplicates") return Promise.resolve(null);
      if (running.length > 0)
        return Promise.reject({ kind: "failed", message: "dedupe scan already running" });
      return new Promise((_, reject) => {
        running.push({ end: () => (running.pop(), reject({ kind: "cancelled" })) });
      });
    });
    const cancelled = scanForDuplicates(["/one"]);
    await vi.waitFor(() => expect(running).toHaveLength(1));
    clearResults();

    const next = scanForDuplicates(["/two"]);
    await new Promise((resolve) => setTimeout(resolve));
    expect(get(scanError)).toBeNull();
    expect(get(isScanning)).toBe(true);

    mockInvoke.mockImplementation(async (_command, args) => {
      expect((args as { paths: string[] }).paths).toEqual(["/two"]);
      return { groups: [], total_scanned: 7, errors: [] };
    });
    running[0].end();
    await Promise.all([cancelled, next]);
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
    let end!: (reason: unknown) => void;
    mockInvoke.mockImplementation((command) =>
      command === "find_duplicates"
        ? new Promise((_, reject) => (end = reject))
        : Promise.resolve(null),
    );

    const scan = scanForDuplicates(["/some/folder"]);
    await vi.waitFor(() => expect(end).toBeDefined());
    clearResults();
    end({ kind: "cancelled" });
    await scan;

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
});

describe("moveToTrash", () => {
  it("sends only copies still on screen: never a keeper, one already gone or an unknown path", async () => {
    const file = (path: string) => ({ path, size: 1, modified: 0 });
    clearResults();
    duplicateGroups.set([
      { hash: "a", distance: 0, max_distance: 0, files: ["keep", "copy", "gone"].map(file) },
    ]);
    deletedPaths.set(new Set(["gone"]));
    mockInvoke.mockReset();
    mockInvoke.mockResolvedValue([{ path: "copy", success: true }]);
    await moveToTrash(["keep", "copy", "gone", "/elsewhere"]);
    await moveToTrash(["keep"]);
    // With the photo that stays, for the backend to look at both again.
    const copies = [{ file: file("copy"), kept: file("keep") }];
    expect(mockInvoke.mock.calls).toEqual([["delete_files", { copies }]]);
    expect(get(deletedPaths)).toEqual(new Set(["gone", "copy"]));
  });

  it("says each reason why copies stayed once, and puts it away when the next move works", async () => {
    const file = (path: string) => ({ path, size: 1, modified: 0 });
    const paths = ["a", "b", "c", "d", "e"].map((n) => `/${n}/${n}.jpg`);
    clearResults();
    duplicateGroups.set([
      { hash: "g", distance: 0, max_distance: 0, files: ["/keep.jpg", ...paths].map(file) },
    ]);
    const failed = (n: string, rest: object) => ({
      path: `/${n}/${n}.jpg`,
      success: false,
      ...rest,
    });
    mockInvoke.mockResolvedValueOnce([
      failed("a", { error: "“a.jpg” is in use (/a/a.jpg)" }),
      failed("b", { error: "“b.jpg” is in use (/b/b.jpg)" }),
      failed("c", { error: "from the core", changed: true }),
      failed("d", { error: "from the core", changed: true }),
      failed("e", { error: "no Trash on this disk" }),
    ]);
    await moveToTrash(paths);
    expect(get(scanError)).toBe(
      [
        "Couldn’t move 2 photos. a.jpg: “a.jpg” is in use (/a/a.jpg)",
        "Couldn’t move 2 photos. c.jpg: it, or the photo that stays, is gone or has changed. Search again.",
        "Couldn’t move e.jpg: no Trash on this disk",
      ].join(" · "),
    );
    expect(get(errorRead)).toBe(false);

    mockInvoke.mockResolvedValueOnce([{ path: "/a/a.jpg", success: true }]);
    await moveToTrash(paths.slice(0, 1));
    expect(get(errorRead)).toBe(true);
  });

  it("asked twice for one copy, moves it once and says nothing", async () => {
    const file = (path: string) => ({ path, size: 1, modified: 0 });
    clearResults();
    duplicateGroups.set([
      { hash: "g", distance: 0, max_distance: 0, files: ["keep", "copy"].map(file) },
    ]);
    mockInvoke.mockReset();
    mockInvoke.mockResolvedValueOnce([{ path: "copy", success: true }]);
    mockInvoke.mockResolvedValue([{ path: "copy", success: false, changed: true }]);
    await Promise.all([moveToTrash(["copy"]), moveToTrash(["copy"])]);
    await moveToTrash(["copy"]);
    expect(mockInvoke).toHaveBeenCalledTimes(1);
    expect(get(deletedPaths)).toEqual(new Set(["copy"]));
    expect(get(scanError)).toBeNull();
  });
});

describe("the copies left that Home shows", () => {
  const file = (path: string, size: number) => ({ path, size, modified: 0 });
  const found = {
    groups: [
      {
        hash: "a",
        distance: 0,
        max_distance: 0,
        files: [file("keep", 50), file("copy1", 40), file("copy2", 30)],
      },
    ],
    total_scanned: 3,
    errors: [] as string[],
    not_downloaded: 0,
    skipped_libraries: 0,
  };
  const left = () => get(history).duplicates;
  const search = (result: unknown = found) => {
    mockInvoke.mockResolvedValueOnce(result);
    return scanForDuplicates(["/pics"]);
  };

  beforeEach(() => {
    clearResults();
    history.setDuplicates(null);
    mockInvoke.mockReset();
    mockListen.mockReset();
    mockListen.mockResolvedValue(() => {});
  });

  it("follows the search and every copy that goes to the Trash, and keeps the search's date", async () => {
    const before = Date.now();
    await search();
    expect(left()).toMatchObject({ mode: "exact", copies: 2, bytes: 70, old: false });
    const { ts } = left()!;
    expect(ts).toBeGreaterThanOrEqual(before);

    deletedPaths.set(new Set(["copy1"]));
    expect(left()).toEqual({ ts, mode: "exact", copies: 1, bytes: 30, old: false });
    deletedPaths.set(new Set(["copy1", "copy2"]));
    expect(left()).toMatchObject({ copies: 0, bytes: 0, old: false });
  });

  it("says which kind of search it was", async () => {
    setMode("similar");
    await search();
    expect(left()?.mode).toBe("similar");
    setMode("exact");
    expect(left()).toMatchObject({ mode: "similar", old: true });
  });

  it("turns old when another search starts, and stays so if that one fails", async () => {
    await search();
    mockInvoke.mockRejectedValueOnce({ kind: "failed", message: "no" });
    const next = scanForDuplicates(["/other"]);
    expect(left()).toMatchObject({ copies: 2, old: true });
    await next;
    expect(left()).toMatchObject({ copies: 2, old: true });

    await search({ ...found, groups: [] });
    expect(left()).toMatchObject({ copies: 0, old: false });
  });

  it("turns old when a copy could not be moved, even if others move later", async () => {
    await search();
    scanError.set("No such file");
    expect(left()).toMatchObject({ copies: 2, old: true });
    deletedPaths.set(new Set(["copy2"]));
    expect(left()).toMatchObject({ copies: 1, old: true });
  });

  it.each([
    { errors: ["/pics/locked: Permission denied"] },
    { not_downloaded: 2 },
    { skipped_libraries: 1 },
  ])(
    "says nothing rather than none when part of the folder was not looked at: %o",
    async (part) => {
      await search({ ...found, ...part, groups: [] });
      expect(left()).toBeNull();

      await search({ ...found, ...part });
      expect(left()).toMatchObject({ copies: 2, old: false });
      deletedPaths.set(new Set(["copy1", "copy2"]));
      expect(left()).toBeNull();
      deletedPaths.set(new Set());
    },
  );

  it("says nothing when a move ends after its search was cleared", async () => {
    await search();
    clearResults();
    expect(left()).toMatchObject({ copies: 2, old: true });
    deletedPaths.set(new Set(["copy1"]));
    expect(left()).toBeNull();
  });
});
