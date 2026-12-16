import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { invoke } from "@tauri-apps/api/core";

import PrivacyPage from "./PrivacyPage.svelte";
import { files } from "./privacy.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

// jsdom has no Web Animations API; Svelte transitions only need a cancellable handle.
Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve() })) as never;

const instances: ReturnType<typeof mount>[] = [];

afterEach(async () => {
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  document.body.replaceChildren();
  files.set([]);
});

describe("PrivacyPage strip", () => {
  it("re-strips files that were already stripped", async () => {
    vi.mocked(invoke).mockResolvedValue([
      {
        input_path: "/a.jpg",
        output_path: "/a_clean.jpg",
        original_size: 10,
        stripped_size: 8,
        error: null,
      },
    ]);
    files.set([{ path: "/a.jpg", name: "a.jpg", status: "done", gps: "1,2", hasMetadata: true }]);
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(PrivacyPage, { target }));
    flushSync();

    target.querySelector<HTMLButtonElement>(".action-btn")!.click();
    await tick();

    expect(invoke).toHaveBeenCalledWith(
      "strip_files_selective",
      expect.objectContaining({ paths: ["/a.jpg"] }),
    );
  });

  it("strips files whose metadata scan failed", async () => {
    vi.mocked(invoke).mockResolvedValue([
      {
        input_path: "/b.jpg",
        output_path: "/b_clean.jpg",
        original_size: 10,
        stripped_size: 8,
        error: null,
      },
    ]);
    files.set([
      { path: "/b.jpg", name: "b.jpg", status: "error", error: "metadata could not be read" },
    ]);
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(PrivacyPage, { target }));
    flushSync();

    target.querySelector<HTMLButtonElement>(".action-btn")!.click();
    await tick();

    expect(invoke).toHaveBeenCalledWith(
      "strip_files_selective",
      expect.objectContaining({ paths: ["/b.jpg"] }),
    );
  });
});
