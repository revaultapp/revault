import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { invoke } from "@tauri-apps/api/core";

import PrivacyPage from "./PrivacyPage.svelte";
import { get } from "svelte/store";
import { files } from "./privacy.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({ onDragDropEvent: async () => () => {} }),
}));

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
    // A photo added after a run brings the panel back; the run covers the cleaned one again.
    files.set([
      { path: "/a.jpg", name: "a.jpg", status: "done", gps: "1,2", hasMetadata: true },
      { path: "/c.jpg", name: "c.jpg", status: "scanned", hasMetadata: false },
    ]);
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(PrivacyPage, { target }));
    flushSync();

    target.querySelector<HTMLButtonElement>(".action-btn")!.click();
    await tick();

    expect(invoke).toHaveBeenCalledWith(
      "strip_files_selective",
      expect.objectContaining({ paths: ["/a.jpg", "/c.jpg"] }),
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

describe("PrivacyPage synced folder", () => {
  function mountWithCloudFolder(imageCount: number) {
    const images = Array.from({ length: imageCount }, (_, i) => ({ path: `/cloud/${i}.jpg` }));
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      if (cmd === "detect_cloud_folders") return [{ label: "iCloud Drive", path: "/cloud" }];
      if (cmd === "scan_folder") return { images, not_downloaded: 0 };
      return { path: (args as { path: string }).path, gps: null, error: null };
    });
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(PrivacyPage, { target }));
    return target;
  }

  async function clickCloudButton(target: HTMLElement) {
    const button = await vi.waitFor(() => {
      const b = target.querySelector<HTMLButtonElement>(
        '[aria-label="Scan your iCloud Drive folder"]',
      );
      if (!b) throw new Error("cloud button not rendered");
      return b;
    });
    button.click();
  }

  it("asks before adding a very large folder and adds nothing when declined", async () => {
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
    const target = mountWithCloudFolder(501);
    await clickCloudButton(target);

    await vi.waitFor(() => expect(confirm).toHaveBeenCalledOnce());
    expect(get(files)).toEqual([]);
    confirm.mockRestore();
  });

  it("warns that copies saved next to the originals will sync", async () => {
    const target = mountWithCloudFolder(2);
    await clickCloudButton(target);

    await vi.waitFor(() => expect(get(files)).toHaveLength(2));
    flushSync();
    expect(target.textContent).toContain("will sync to the cloud");
  });

  it("keeps the action disabled until every photo has been checked", () => {
    files.set([
      { path: "/a.jpg", name: "a.jpg", status: "scanned", hasMetadata: false },
      { path: "/b.jpg", name: "b.jpg", status: "scanning" },
    ]);
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(PrivacyPage, { target }));
    flushSync();
    // A click now would skip the photo still being checked, so the run must wait for it.
    expect(target.querySelector<HTMLButtonElement>(".action-btn")!.disabled).toBe(true);

    files.update((all) => all.map((f) => ({ ...f, status: "scanned" as const })));
    flushSync();
    expect(target.querySelector<HTMLButtonElement>(".action-btn")!.disabled).toBe(false);
  });

  it("opens with a verdict that leaves out what no photo stores", () => {
    files.set([
      {
        path: "/a.jpg",
        name: "a.jpg",
        status: "scanned",
        gps: "1,2",
        datetime: "2026:01:02 10:00:00",
        hasMetadata: true,
      },
      { path: "/b.jpg", name: "b.jpg", status: "scanned", hasMetadata: false },
    ]);
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(PrivacyPage, { target }));
    flushSync();

    expect(target.querySelector(".v-title")?.textContent).toBe(
      "1 of 2 photos shows where it was taken",
    );
    expect(target.querySelector(".v-sub")?.textContent).toBe("Also stored: the date in 1.");
  });

  it("says plainly when no photo shows a location, with no zero counts", () => {
    files.set([{ path: "/b.jpg", name: "b.jpg", status: "scanned", hasMetadata: false }]);
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(PrivacyPage, { target }));
    flushSync();

    expect(target.querySelector(".v-title")?.textContent).toBe(
      "None of these photos show a location",
    );
    expect(target.querySelector(".v-sub")).toBeNull();
  });
});

describe("PrivacyPage names", () => {
  it("names each switch after what it controls, and the row × as leaving the list", () => {
    files.set([{ path: "/b.jpg", name: "b.jpg", status: "scanned", hasMetadata: false }]);
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(PrivacyPage, { target }));
    flushSync();

    const switches = [...target.querySelectorAll('[role="switch"]')];
    expect(switches.map((s) => s.getAttribute("aria-label"))).toEqual([
      "Location",
      "Phone or camera",
      "Date and time",
      "Author name",
    ]);
    expect(target.querySelector('[aria-label="Remove b.jpg from the list"]')).not.toBeNull();
  });
});
