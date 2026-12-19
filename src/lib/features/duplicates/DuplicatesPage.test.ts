import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

import DuplicatesPage from "./DuplicatesPage.svelte";
import { clearResults } from "./dedupe.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: async () => () => {} }),
}));

Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve() })) as never;
Element.prototype.getAnimations ??= () => [];

const instances: ReturnType<typeof mount>[] = [];

afterEach(async () => {
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  document.body.replaceChildren();
  clearResults();
  vi.mocked(invoke).mockReset();
});

const group = {
  hash: "g",
  distance: 0,
  max_distance: 0,
  files: [
    { path: "/pics/copy.jpg", size: 40, modified: 0 },
    { path: "/pics/keep.jpg", size: 50, modified: 0 },
  ],
};

async function settle() {
  for (let i = 0; i < 5; i++) await tick();
  flushSync();
}

describe("Duplicates", () => {
  it("searches as soon as a folder is chosen, and moves copies only after a confirmation", async () => {
    vi.mocked(open).mockResolvedValue(["/pics"]);
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "find_duplicates")
        return {
          groups: [group],
          total_scanned: 2,
          errors: [],
          not_downloaded: 0,
          skipped_libraries: 0,
        };
      if (cmd === "delete_files") return [{ path: "/pics/copy.jpg", success: true }];
      return [];
    });
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(DuplicatesPage, { target }));
    flushSync();

    target.querySelector<HTMLButtonElement>(".intro .pick button")!.click();
    await settle();
    expect(invoke).toHaveBeenCalledWith(
      "find_duplicates",
      expect.objectContaining({ paths: ["/pics"] }),
    );
    expect(target.querySelector(".sum-title")?.textContent?.trim()).toBe("1 copy takes up 40 B");

    target.querySelector<HTMLButtonElement>(".move-all")!.click();
    await settle();
    expect(invoke).not.toHaveBeenCalledWith("delete_files", expect.anything());

    target.querySelector<HTMLButtonElement>(".confirm-move")!.click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("delete_files", { paths: ["/pics/copy.jpg"] });
    expect(target.querySelector(".result h2")?.textContent).toBe("40 B back.");
  });
});
