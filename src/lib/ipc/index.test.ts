import { describe, it, expect, vi } from "vitest";
import { listen } from "@tauri-apps/api/event";
import { withListener } from "./index";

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
