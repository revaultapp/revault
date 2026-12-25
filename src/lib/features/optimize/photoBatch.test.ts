import { beforeEach, describe, expect, it, vi } from "vitest";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { photoBatch } from "./photoBatch.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

const calls = (command: string) =>
  vi.mocked(invoke).mock.calls.filter(([name]) => name === command);

let emit: (payload: unknown) => void;
let answer: (results: { input_path: string }[]) => void;

beforeEach(() => {
  vi.mocked(listen).mockReset();
  vi.mocked(listen).mockImplementation(async (_event, handler) => {
    emit = (payload) => handler({ event: "", id: 0, payload } as never);
    return () => {};
  });
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(((command: string) =>
    command === "cancel_photo_batch"
      ? Promise.resolve()
      : new Promise((resolve) => (answer = resolve))) as never);
});

describe("photoBatch", () => {
  it("counts the photos of its own page, from zero in every batch", async () => {
    const batch = photoBatch("Convert");
    const run = batch.run("convert_images", ["/a.jpg", "/b.jpg"], { format: "Webp" });
    await vi.waitFor(() => expect(calls("convert_images")).toHaveLength(1));
    expect(calls("convert_images")[0][1]).toEqual({
      paths: ["/a.jpg", "/b.jpg"],
      format: "Webp",
    });

    emit({ tool: "Resize", current: 9, total: 9 });
    expect(get(batch.progress)).toEqual({ current: 0, total: 2 });
    emit({ tool: "Convert", current: 1, total: 2 });
    expect(get(batch.progress)).toMatchObject({ current: 1, total: 2 });
    answer([{ input_path: "/a.jpg" }, { input_path: "/b.jpg" }]);
    await run;

    void batch.run("convert_images", ["/c.jpg"], {});
    expect(get(batch.progress)).toEqual({ current: 0, total: 1 });
  });

  it("answers null for the photos a cancel left undone", async () => {
    const batch = photoBatch("Resize");
    const run = batch.run("resize_images", ["/a.jpg", "/b.jpg"], {});
    await vi.waitFor(() => expect(calls("resize_images")).toHaveLength(1));
    await batch.cancel();
    expect(calls("cancel_photo_batch")).toEqual([["cancel_photo_batch", { tool: "Resize" }]]);
    answer([{ input_path: "/a.jpg" }]);
    expect([...(await run)]).toEqual([
      ["/a.jpg", { input_path: "/a.jpg" }],
      ["/b.jpg", null],
    ]);
  });

  it("never starts a batch cancelled before it reached the backend, and starts the next one", async () => {
    let attached = () => {};
    vi.mocked(listen).mockImplementationOnce(
      () => new Promise((resolve) => (attached = () => resolve(() => {}))),
    );
    const batch = photoBatch("Compress");
    const run = batch.run("compress_images", ["/a.jpg"], {});
    await batch.cancel();
    attached();
    expect([...(await run)]).toEqual([["/a.jpg", null]]);
    expect(calls("compress_images")).toHaveLength(0);

    const next = batch.run("compress_images", ["/a.jpg"], {});
    await vi.waitFor(() => expect(calls("compress_images")).toHaveLength(1));
    expect(get(batch.cancelling)).toBe(false);
    answer([{ input_path: "/a.jpg" }]);
    expect((await next).get("/a.jpg")).toEqual({ input_path: "/a.jpg" });
  });

  it("asks again when the batch keeps reporting after a cancel that found nothing to stop", async () => {
    const batch = photoBatch("Compress");
    void batch.run("compress_images", ["/a.jpg", "/b.jpg", "/c.jpg"], {});
    await vi.waitFor(() => expect(calls("compress_images")).toHaveLength(1));
    emit({ tool: "Compress", current: 1, total: 3 });
    expect(calls("cancel_photo_batch")).toHaveLength(0);
    await batch.cancel();
    emit({ tool: "Compress", current: 2, total: 3 });
    expect(calls("cancel_photo_batch")).toHaveLength(2);
  });
});
