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
});
