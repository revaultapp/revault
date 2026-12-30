import { describe, expect, it, vi } from "vitest";
import { flushSync } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import { ThumbCache } from "./thumbs.svelte.ts";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (_cmd: string, args: { path: string }) =>
    args.path === "/bad.png" ? Promise.reject(new Error("decode")) : `data:${args.path}`,
  ),
}));

describe("ThumbCache", () => {
  it("requests each path once, skips failures and re-requests after reset()", async () => {
    let paths = $state(["/a.png", "/bad.png"]);
    let cache!: ThumbCache;
    const cleanup = $effect.root(() => {
      cache = new ThumbCache(() => paths);
    });
    flushSync();
    await vi.waitFor(() => expect(cache.uris).toEqual({ "/a.png": "data:/a.png" }));

    paths = ["/a.png", "/bad.png", "/b.png"];
    flushSync();
    await vi.waitFor(() => expect(cache.uris["/b.png"]).toBe("data:/b.png"));
    expect(vi.mocked(invoke)).toHaveBeenCalledTimes(3);

    cache.reset();
    expect(cache.uris).toEqual({});
    paths = [...paths];
    flushSync();
    await vi.waitFor(() => expect(vi.mocked(invoke)).toHaveBeenCalledTimes(6));
    cleanup();
  });

  it("makes no picture whose turn comes after its photo, or the page, is gone", async () => {
    const made: (() => void)[] = [];
    vi.mocked(invoke)
      .mockReset()
      .mockImplementation(
        (() => new Promise((ready) => made.push(() => ready("data:,")))) as never,
      );
    const finish = async () => {
      for (let i = 0; i < 400; i++) {
        made.forEach((ready) => ready());
        await Promise.resolve();
      }
    };
    const lots = Array.from({ length: 200 }, (_, i) => `/${i}.jpg`);
    let paths = $state(lots);
    const leave = $effect.root(() => {
      new ThumbCache(() => paths);
    });
    flushSync();
    await vi.waitFor(() => expect(made.length).toBeGreaterThan(0));
    const underWay = made.length;
    paths = []; // Clear
    flushSync();
    await finish();
    expect(made).toHaveLength(underWay);

    paths = lots; // chosen again
    flushSync();
    await vi.waitFor(() => expect(made).toHaveLength(2 * underWay));
    leave();
    await finish();
    expect(made).toHaveLength(2 * underWay);
  });
});
