import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import { invoke } from "@tauri-apps/api/core";

import CompressPage from "./CompressPage.svelte";
import { files, qualityPreset } from "#lib/stores/compress.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => new Promise(() => {})) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ revealItemInDir: vi.fn() }));

// jsdom has no Web Animations API; Svelte transitions only need a cancellable handle.
Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve() })) as never;

const instances: ReturnType<typeof mount>[] = [];

afterEach(async () => {
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  document.body.replaceChildren();
  files.set([]);
  vi.useRealTimers();
});

describe("CompressPage savings estimate", () => {
  it("debounces bursts of setting changes into one preview_compress call", () => {
    vi.useFakeTimers();
    files.set([{ path: "/a.jpg", name: "a.jpg", size: 100, status: "pending" }]);
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(CompressPage, { target }));
    flushSync();

    for (const preset of ["Smallest", "HighQuality", "Balanced"] as const) {
      qualityPreset.set(preset);
      flushSync();
    }
    vi.advanceTimersByTime(300);

    const previews = vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "preview_compress");
    expect(previews).toHaveLength(1);
  });
});
