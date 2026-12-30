import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

import { get } from "svelte/store";
import { isUpdateProcessing } from "#lib/features/updates/updates.ts";
import DuplicatesPage from "./DuplicatesPage.svelte";
import { scanError, setMode } from "./dedupe.ts";
import { routeOpen } from "#lib/shared/nav.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent }),
}));
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({ onDragDropEvent }),
}));

type Drop = (event: { payload: { type: "drop"; paths: string[] } }) => void;
const drops = new Set<Drop>();
async function onDragDropEvent(handler: Drop) {
  drops.add(handler);
  return () => drops.delete(handler);
}
const drop = (...paths: string[]) => drops.forEach((d) => d({ payload: { type: "drop", paths } }));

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
  for (let i = 0; i < 10; i++) await tick();
  flushSync();
}

const main = (target: HTMLElement) => target.querySelector<HTMLButtonElement>(".action-btn")!;
const words = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim();
const panel = (target: HTMLElement) => words(target.querySelector(".glass.lit"));
const button = (target: HTMLElement, name: string) =>
  [...target.querySelectorAll("button")].find(
    (b) => (b.getAttribute("aria-label") ?? b.textContent?.trim()) === name,
  );

const sent = (args: unknown) =>
  (args as { copies: { file: { path: string } }[] }).copies.map((c) => c.file.path);

/** Answers the search with `result` and every move with what `move` says of each path. */
function backend(
  result: () => unknown = () => found,
  move: (path: string) => object = () => ({ success: true }),
) {
  vi.mocked(open).mockResolvedValue(["/pics"]);
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    if (cmd === "find_duplicates") return result();
    if (cmd === "delete_files") return sent(args).map((path) => ({ path, ...move(path) }));
    return cmd === "generate_thumbnail" ? "data:," : [];
  });
}
const moves = () =>
  vi
    .mocked(invoke)
    .mock.calls.filter(([cmd]) => cmd === "delete_files")
    .map(([, args]) => sent(args));

async function search(target: HTMLElement) {
  main(target).click();
  await settle();
}

describe("Duplicates", () => {
  it("searches as soon as a folder is chosen, and moves copies only after a confirmation", async () => {
    backend();
    const target = mountPage();
    await search(target);
    expect(invoke).toHaveBeenCalledWith(
      "find_duplicates",
      expect.objectContaining({ paths: ["/pics"] }),
    );
    expect(panel(target)).toContain("40 B in 1 photo");

    main(target).click();
    await settle();
    const dialog = target.querySelector("dialog")!;
    expect(dialog.textContent).toContain("Move 1 copy to the Trash?");
    expect(dialog.textContent).toContain("get the copies back from the Trash");
    button(dialog, "Cancel")!.click();
    await settle();
    expect(target.querySelector("dialog")).toBeNull();
    expect(moves()).toEqual([]);

    main(target).click();
    await settle();
    target.querySelector<HTMLButtonElement>(".confirm-move")!.click();
    await settle();
    expect(moves()).toEqual([["/pics/copy.jpg"]]);
    // The space comes back when the Trash is emptied, not before.
    expect(panel(target)).toContain("40 B free when you empty the Trash");
    expect(target.textContent).toContain("1 copy in the Trash");
    expect(target.textContent).toContain("No copies left in pics");
    expect(target.textContent).toContain("One of each stayed");
    expect(target.querySelector("[role=status]")!.textContent).toContain("40 B free when");
  });

  it("marks the photo that stays, never offers it, and moves exactly the copies on screen", async () => {
    const file = (path: string) => ({ path, size: 10, modified: 0 });
    const groups = [
      { ...group, hash: "a", files: ["/p/A/1.jpg", "/p/B/1.jpg", "/p/C/1 (1).jpg"].map(file) },
      { ...group, hash: "b", files: ["/p/A/2.jpg", "/p/B/2.jpg"].map(file) },
    ];
    backend(() => ({ ...found, groups }));
    const target = mountPage();
    await search(target);
    for (const [i, el] of [...target.querySelectorAll(".group")].entries()) {
      const tiles = [...el.querySelectorAll<HTMLElement>(".tile")];
      expect(tiles.map((tile) => tile.title)).toEqual(groups[i].files.map((f) => f.path));
      expect(tiles.map((tile) => tile.querySelector(".keep") !== null)).toEqual(
        tiles.map((_, n) => n === 0),
      );
      expect(tiles.map((tile) => tile.querySelector("button") === null)).toEqual(
        tiles.map((_, n) => n === 0),
      );
    }

    // An exact copy goes on its own, without a question.
    button(target, "Move 1.jpg, in B, to the Trash")!.click();
    await settle();
    expect(moves()).toEqual([["/p/B/1.jpg"]]);
    const left = [...target.querySelectorAll<HTMLElement>(".tile:has(button)")].map((e) => e.title);
    expect(left).toEqual(["/p/C/1 (1).jpg", "/p/B/2.jpg"]);

    main(target).click();
    await settle();
    expect(target.querySelector("dialog")!.textContent).toContain("Move 2 copies");
    target.querySelector<HTMLButtonElement>(".confirm-move")!.click();
    await settle();
    expect(moves()[1]).toEqual(left);
    expect(target.textContent).toContain("3 copies in the Trash");
  });

  it("names a copy that could not be moved, and leaves it in the results", async () => {
    backend(undefined, () => ({ success: false, error: "in use" }));
    const target = mountPage();
    await search(target);
    main(target).click();
    await settle();
    target.querySelector<HTMLButtonElement>(".confirm-move")!.click();
    await settle();
    const alert = () => target.querySelector("[role=alert]");
    expect(alert()?.textContent).toContain("Couldn’t move copy.jpg: in use");
    expect(target.querySelectorAll(".tile")).toHaveLength(2);
    expect(target.textContent).not.toContain("One of each stayed");

    button(target, "Got it")!.focus();
    button(target, "Got it")!.click();
    await settle();
    expect(alert()).toBeNull();
    expect(document.activeElement).toBe(main(target));
    // Home's figure stays marked as old, and the same failure is said again.
    expect(get(scanError)).toContain("in use");
    button(target, "Move copy.jpg, in pics, to the Trash")!.click();
    await settle();
    expect(alert()?.textContent).toContain("copy.jpg");
  });

  it("says in the person's words that a photo changed since the search", async () => {
    backend(undefined, () => ({ success: false, error: "from the core", changed: true }));
    const target = mountPage();
    await search(target);
    button(target, "Move copy.jpg, in pics, to the Trash")!.click();
    await settle();
    const alert = target.querySelector("[role=alert]")?.textContent;
    expect(alert).toContain("Couldn’t move copy.jpg: it, or the photo that stays, is gone");
    expect(alert).not.toContain("from the core");
  });

  it("puts the warning away when the copy it names goes at last", async () => {
    let inUse = true;
    const files = ["keep", "one", "two"].map((n) => ({ ...group.files[1], path: `/p/${n}.jpg` }));
    backend(
      () => ({ ...found, groups: [{ ...group, files }] }),
      () => (inUse ? { success: false, error: "in use" } : { success: true }),
    );
    const target = mountPage();
    await search(target);
    const one = () => button(target, "Move one.jpg, in p, to the Trash")!;
    one().click();
    await settle();
    expect(target.querySelector("[role=alert]")?.textContent).toContain("one.jpg");

    inUse = false;
    one().click();
    await settle();
    expect(target.querySelectorAll(".tile")).toHaveLength(2);
    expect(target.querySelector("[role=alert]")).toBeNull();
  });

  it("a double click moves one copy, not the next one that slid under the pointer", async () => {
    const files = [1, 2, 3, 4].map((n) => ({ ...group.files[1], path: `/p/${n}.jpg` }));
    backend(() => ({ ...found, groups: [{ ...group, files }] }));
    const target = mountPage();
    await search(target);
    const press = async (detail: number) => {
      const first = target.querySelector(".tile button")!;
      first.dispatchEvent(new MouseEvent("click", { bubbles: true, detail }));
      await settle();
    };
    await press(1);
    await press(2);
    expect(moves()).toEqual([["/p/2.jpg"]]);
    // A click on another copy moves it at once, and so does the keyboard.
    await press(1);
    expect(moves()).toEqual([["/p/2.jpg"], ["/p/3.jpg"]]);
    await press(0);
    expect(moves()).toHaveLength(3);
  });

  it("holds an update, and any other search, back until the copies are in the Trash", async () => {
    backend();
    const target = mountPage();
    await search(target);
    let finish!: (r: { path: string; success: boolean }[]) => void;
    vi.mocked(invoke).mockImplementation(() => new Promise((resolve) => (finish = resolve)));
    main(target).click();
    await settle();
    expect(get(isUpdateProcessing)).toBe(false);
    target.querySelector<HTMLButtonElement>(".confirm-move")!.click();
    await settle();
    expect(get(isUpdateProcessing)).toBe(true);
    expect(panel(target)).toContain("Moving copies");
    expect(main(target).disabled).toBe(true);
    expect(button(target, "New search")!.disabled).toBe(true);
    drop("/other");
    expect(vi.mocked(invoke).mock.calls.at(-1)![0]).toBe("delete_files");

    finish([{ path: "/pics/copy.jpg", success: true }]);
    await settle();
    expect(get(isUpdateProcessing)).toBe(false);
  });

  it("never says a folder is tidy when part of it was not looked at", async () => {
    const some = { errors: ["/pics/b.jpg: Permission denied"], not_downloaded: 38 };
    let result: object = { ...found, ...some, groups: [] };
    backend(() => result);
    const target = mountPage();
    await search(target);
    expect(target.textContent).toContain("No repeated photos in what was checked");
    expect(target.textContent).not.toContain("No repeated photos here");
    expect(target.textContent).not.toContain("tidy");
    button(target, "See details")!.click();
    await settle();
    const rows = () => [...target.querySelectorAll(".settings dl div")].map(words);
    expect(rows()).toEqual(["Only in the cloud 38", "Could not be read 1"]);

    // Beside the results, and once they are gone.
    await search(target);
    result = { ...found, skipped_libraries: 1 };
    await search(target);
    button(target, "See details")!.click();
    await settle();
    expect(rows()).toEqual(["Libraries of other apps 1"]);
    main(target).click();
    await settle();
    target.querySelector<HTMLButtonElement>(".confirm-move")!.click();
    await settle();
    expect(target.textContent).toContain("No repeated photos in what was checked");
    expect(target.textContent).not.toContain("No copies left");

    // A new search forgets it all.
    await search(target);
    result = { ...found, groups: [] };
    await search(target);
    expect(target.textContent).toContain("No repeated photos here");
    expect(target.textContent).not.toContain("Not checked");
  });

  it("says what was not checked before the rest: a low window hides the last card", async () => {
    backend(() => ({ ...found, not_downloaded: 38 }));
    const target = mountPage();
    await search(target);
    const cards = [...target.querySelectorAll(".settings h2")].map((h) => h.textContent);
    expect(cards).toEqual(["Not checked", "Which photo stays"]);
  });

  it("says that a folder could not be read, not that it has no repeats", async () => {
    backend(() => ({ ...found, groups: [], total_scanned: 0, errors: ["/pics: denied"] }));
    const target = mountPage();
    await search(target);
    expect(panel(target)).toContain("Couldn’t read that folder");
    expect(target.textContent).not.toContain("No repeated photos");

    vi.mocked(invoke).mockRejectedValue({ kind: "failed", message: "managed by another app" });
    await search(target);
    await search(target);
    expect(panel(target)).toContain("managed by another app");
  });

  it("takes a dropped folder: a new search when nothing is on screen, one more over the results", async () => {
    backend();
    const target = mountPage();
    const searched = () =>
      vi
        .mocked(invoke)
        .mock.calls.filter(([cmd]) => cmd === "find_duplicates")
        .map(([, args]) => (args as { paths: string[] }).paths);
    drop("/photo.JPG");
    await settle();
    expect(target.querySelector("[role=alert]")?.textContent).toContain("Drop the folder it is in");
    expect(searched()).toEqual([]);
    drop("/Trip.2024", "/photo.jpg");
    await settle();
    drop("/Trip.2024");
    drop("/more");
    await settle();
    expect(searched()).toEqual([["/Trip.2024"], ["/Trip.2024", "/more"]]);

    main(target).click();
    await settle();
    target.querySelector<HTMLButtonElement>(".confirm-move")!.click();
    await settle();
    routeOpen({ action: "dedupe", files: [], folders: ["/more"] });
    await settle();
    expect(searched().at(-1)).toEqual(["/more"]);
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
    await search(target);
    expect(panel(target)).toContain("Looking for repeated photos");

    // Navigating away unmounts the page; the search goes on without it.
    await unmount(instances.pop()!);
    target = mountPage();
    expect(panel(target)).toContain("Looking for repeated photos");

    await unmount(instances.pop()!);
    finish(found);
    await settle();
    target = mountPage();
    expect(panel(target)).toContain("in 1 photo");
    expect(target.querySelector("h2")?.textContent).toBe("pics");
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "find_duplicates")).toHaveLength(
      1,
    );
  });

  it("makes photos only near the view, four at a time, and lets them go when they leave it", async () => {
    let seen!: (entries: { isIntersecting: boolean; target: Element }[]) => void;
    vi.stubGlobal(
      "IntersectionObserver",
      class {
        constructor(callback: typeof seen) {
          seen = callback;
        }
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
    const files = (n: number) =>
      Array.from({ length: 6 }, (_, i) => ({ path: `/p/${n}/${i}.jpg`, size: 1, modified: 0 }));
    const groups = [1, 2, 3].map((n) => ({ ...group, hash: `${n}`, files: files(n) }));
    backend(() => ({ ...found, groups }));
    const target = mountPage();
    await search(target);
    const ready: (() => void)[] = [];
    vi.mocked(invoke).mockClear();
    vi.mocked(invoke).mockImplementation(
      () => new Promise((resolve) => ready.push(() => resolve("data:,"))),
    );
    const asked = () =>
      vi.mocked(invoke).mock.calls.map(([, args]) => (args as { path: string }).path);
    const at = (n: number, isIntersecting: boolean) =>
      seen([{ isIntersecting, target: target.querySelectorAll(".group")[n - 1] }]);
    expect(asked()).toEqual([]);

    at(1, true);
    at(2, true);
    expect(asked()).toEqual([0, 1, 2, 3].map((i) => `/p/1/${i}.jpg`));
    // Group 1 leaves before its turn is over: what it still waited for is not made.
    at(1, false);
    while (ready.length > 0) {
      ready.shift()!();
      await settle();
    }
    expect(asked().slice(4)).toEqual(files(2).map((f) => f.path));
    const photos = (n: number) => target.querySelectorAll(`.group:nth-child(${n}) img`).length;
    expect([photos(1), photos(2), photos(3)]).toEqual([0, 6, 0]);
    at(2, false);
    flushSync();
    expect(photos(2)).toBe(0);
    vi.unstubAllGlobals();
  });

  it("cancels a search and is ready for another at once", async () => {
    vi.mocked(open).mockResolvedValue(["/pics"]);
    let end: (reason: unknown) => void = () => {};
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "cancel_dedupe_scan") end({ kind: "cancelled" });
      return cmd === "find_duplicates"
        ? new Promise((_, reject) => (end = reject))
        : Promise.resolve([]);
    });
    const target = mountPage();
    await search(target);
    main(target).click();
    flushSync();
    expect(invoke).toHaveBeenCalledWith("cancel_dedupe_scan", undefined);
    expect(panel(target)).toContain("Choose folder");

    drop("/other");
    await settle();
    expect(panel(target)).toContain("Looking for repeated photos");
  });

  it("asks in place before moving one similar photo, and gives the focus back", async () => {
    setMode("similar");
    backend();
    const target = mountPage();
    await search(target);
    const one = "Move copy.jpg, in pics, to the Trash";
    button(target, one)!.click();
    await settle();
    expect(moves()).toEqual([]);
    const ask = target.querySelector<HTMLElement>(".group .notice")!;
    expect(ask.textContent).toContain("Move copy.jpg to the Trash?");
    expect(ask.contains(document.activeElement)).toBe(true);

    button(ask, "Cancel")!.click();
    await settle();
    expect(target.querySelector(".group .notice")).toBeNull();
    expect(document.activeElement).toBe(button(target, one));

    button(target, one)!.click();
    await settle();
    target.querySelector<HTMLButtonElement>(".confirm-one")!.click();
    await settle();
    expect(moves()).toEqual([["/pics/copy.jpg"]]);
  });
});
