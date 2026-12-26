import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

import { get } from "svelte/store";
import { isUpdateProcessing } from "#lib/features/updates/updates.ts";
import DuplicatesPage from "./DuplicatesPage.svelte";
import { scanError, setMode } from "./dedupe.ts";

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
  setMode("exact");
  vi.mocked(invoke).mockReset();
});

const group = {
  hash: "g",
  distance: 0,
  max_distance: 0,
  // Keeper first, as Rust sends it.
  files: [
    { path: "/pics/keep.jpg", size: 50, modified: 0 },
    { path: "/pics/copy.jpg", size: 40, modified: 0 },
  ],
};

// What a move sends: the copy, and the photo that stays for the backend to look at again.
const copies = [{ file: group.files[1], kept: group.files[0] }];

const found = {
  groups: [group],
  total_scanned: 2,
  errors: [],
  not_downloaded: 0,
  skipped_libraries: 0,
};

function mountPage() {
  const target = document.createElement("div");
  document.body.append(target);
  instances.push(mount(DuplicatesPage, { target }));
  flushSync();
  return target;
}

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
    expect(invoke).toHaveBeenCalledWith("delete_files", { copies });
    expect(target.querySelector(".result h2")?.textContent).toBe("40 B back.");
  });

  it("holds an update back until the copies are in the Trash", async () => {
    vi.mocked(open).mockResolvedValue(["/pics"]);
    let finish!: (r: { path: string; success: boolean }[]) => void;
    vi.mocked(invoke).mockImplementation((cmd: string) =>
      cmd === "delete_files"
        ? new Promise((resolve) => (finish = resolve))
        : Promise.resolve(cmd === "find_duplicates" ? found : []),
    );
    const target = mountPage();
    for (const button of [".intro .pick button", ".move-all", ".confirm-move"]) {
      expect(get(isUpdateProcessing)).toBe(false);
      target.querySelector<HTMLButtonElement>(button)!.click();
      await settle();
    }
    expect(invoke).toHaveBeenCalledWith("delete_files", { copies });
    expect(get(isUpdateProcessing)).toBe(true);

    finish([{ path: "/pics/copy.jpg", success: true }]);
    await settle();
    expect(get(isUpdateProcessing)).toBe(false);
  });

  it("keeps a copy on screen, and says why, when the photo that stays is gone or changed", async () => {
    vi.mocked(open).mockResolvedValue(["/pics"]);
    const refused = {
      path: "/pics/copy.jpg",
      success: false,
      error: "from the core",
      changed: true,
    };
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "find_duplicates" ? found : cmd === "delete_files" ? [refused] : [],
    );
    const target = mountPage();
    // One copy by its own button, then all of them.
    for (const button of [".intro .pick button", ".trash", ".move-all", ".confirm-move"]) {
      target.querySelector<HTMLButtonElement>(button)!.click();
      await settle();
      if (button !== ".trash" && button !== ".confirm-move") continue;
      expect(target.querySelector("[role=alert]")?.textContent).toContain("is gone or has changed");
      expect(target.querySelectorAll(".tile:not(.gone)")).toHaveLength(2);
      scanError.set(null);
    }
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "delete_files")).toEqual([
      ["delete_files", { copies }],
      ["delete_files", { copies }],
    ]);
  });

  it("never says a folder is tidy when part of it could not be read", async () => {
    vi.mocked(open).mockResolvedValue(["/pics"]);
    const errors = ["/pics/locked: Permission denied", "/pics/b.jpg: Permission denied"];
    let result = { ...found, groups: [] as (typeof group)[], errors };
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "find_duplicates" ? result : [],
    );
    const target = mountPage();
    const search = async () => {
      target.querySelector<HTMLButtonElement>(".intro .pick button")!.click();
      await settle();
    };

    await search();
    const text = target.textContent;
    expect(text).toContain("2 items could not be checked");
    expect(text).not.toContain("No repeated photos here");
    expect(text).not.toContain("already tidy");

    // With copies found, the count still shows next to them. The first click is "New search".
    await search();
    result = { ...found, errors: errors.slice(1) };
    await search();
    expect(target.querySelector(".summary")?.textContent).toContain("1 item could not be checked");

    // A new search forgets the old count.
    setMode("exact");
    flushSync();
    result = { ...found, groups: [] };
    await search();
    expect(target.textContent).toContain("No repeated photos here");
    expect(target.textContent).not.toContain("could not be checked");
  });

  it("keeps a running search, then its results, across leaving the page and coming back", async () => {
    vi.mocked(open).mockResolvedValue(["/pics"]);
    let finish!: (r: typeof found) => void;
    vi.mocked(invoke).mockImplementation((cmd: string) =>
      cmd === "find_duplicates"
        ? new Promise((resolve) => (finish = resolve))
        : Promise.resolve([]),
    );
    let target = mountPage();
    target.querySelector<HTMLButtonElement>(".intro .pick button")!.click();
    await settle();
    expect(target.querySelector(".scanning")).not.toBeNull();

    // Navigating away unmounts the page; the search goes on without it.
    await unmount(instances.pop()!);
    target = mountPage();
    expect(target.querySelector(".scanning")).not.toBeNull();

    await unmount(instances.pop()!);
    finish(found);
    await settle();
    target = mountPage();
    expect(target.querySelector(".sum-title")?.textContent?.trim()).toBe("1 copy takes up 40 B");
    expect(target.querySelector(".sum-tag")?.textContent).toContain("pics");
    expect(invoke).toHaveBeenCalledTimes(1);
  });

  it("asks in place, never in a native dialog, before trashing one similar photo", async () => {
    setMode("similar");
    const confirm = vi.spyOn(window, "confirm");
    vi.mocked(open).mockResolvedValue(["/pics"]);
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "find_duplicates") return found;
      if (cmd === "delete_files") return [{ path: "/pics/copy.jpg", success: true }];
      return [];
    });
    const target = mountPage();
    target.querySelector<HTMLButtonElement>(".intro .pick button")!.click();
    await settle();

    target.querySelector<HTMLButtonElement>(".trash")!.click();
    await settle();
    expect(confirm).not.toHaveBeenCalled();
    expect(invoke).not.toHaveBeenCalledWith("delete_files", expect.anything());
    const ask = target.querySelector(".ask")!;
    expect(document.activeElement?.textContent?.trim()).toBe("Move to Trash");

    // Cancel leaves the photo where it is and the question goes away.
    ask.querySelectorAll<HTMLButtonElement>("button")[1].click();
    await settle();
    expect(target.querySelector(".ask")).toBeNull();

    target.querySelector<HTMLButtonElement>(".trash")!.click();
    await settle();
    target.querySelector<HTMLButtonElement>(".ask button")!.click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("delete_files", { copies });
    confirm.mockRestore();
  });
});
