import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";

import CompressPage from "./CompressPage.svelte";
import { files, qualityPreset } from "./compress.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => new Promise(() => {})) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ revealItemInDir: vi.fn() }));

// jsdom has no Web Animations API; Svelte transitions only need a cancellable handle.
Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve() })) as never;
Element.prototype.getAnimations ??= () => [];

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

describe("CompressPage clarity", () => {
  function render() {
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(CompressPage, { target }));
    flushSync();
    return target;
  }

  it("offers quality as three choices the arrow keys move through, and explains the chosen one", () => {
    qualityPreset.set("Balanced");
    files.set([{ path: "/a.jpg", name: "a.jpg", size: 100, status: "pending" }]);
    const target = render();
    const radios = [...target.querySelectorAll<HTMLButtonElement>("[role=radio]")];
    expect(radios.map((r) => r.textContent?.trim())).toEqual([
      "High quality",
      "Balanced The best mix of size and quality.",
      "Smallest",
    ]);
    radios[1].dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    expect(get(qualityPreset)).toBe("Smallest");
    expect(target.querySelector(".action-btn")?.textContent?.trim()).toBe("Compress 1 photo");
  });

  it("leads with the done card only once every file has finished", () => {
    files.set([
      { path: "/a.jpg", name: "a.jpg", size: 100, status: "done", compressedSize: 40 },
      { path: "/b.jpg", name: "b.jpg", size: 100, status: "pending" },
    ]);
    let target = render();
    expect(target.querySelector(".action-btn")).not.toBeNull();

    files.set([{ path: "/a.jpg", name: "a.jpg", size: 100, status: "done", compressedSize: 40 }]);
    flushSync();
    target = document.body as HTMLDivElement;
    expect(target.querySelector(".action-btn")).toBeNull();
    expect(target.querySelector(".result h2")?.textContent).toBe("60 B lighter.");
  });
});

describe("CompressPage failure", () => {
  it("shows no success tick on the button when the only photo failed", async () => {
    files.set([{ path: "/a.heic", name: "a.heic", size: 100, status: "pending" }]);
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(CompressPage, { target }));
    flushSync();
    vi.mocked(invoke).mockImplementation((async (cmd: string) =>
      cmd === "compress_images"
        ? [{ input_path: "/a.heic", original_size: 100, error: "cannot open" }]
        : null) as never);

    target.querySelector<HTMLButtonElement>(".action-btn")!.click();
    await vi.waitFor(() => expect(target.querySelector(".file-row.failed")).not.toBeNull());

    expect(target.querySelector("h2")?.textContent).toBe("0 of 1 compressed · 1 failed");
    expect(target.querySelector(".action-btn")?.textContent?.trim()).toBe("Compress 1 photo");
    expect(target.querySelector(".action-btn svg")).toBeNull();
  });
});
