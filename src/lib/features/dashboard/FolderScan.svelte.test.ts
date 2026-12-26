import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

let svelte: typeof import("svelte");
let scan: Record<string, unknown>;
let answer: () => Promise<unknown>;

const settle = async () => {
  for (let i = 0; i < 8; i++) await svelte.tick();
  svelte.flushSync();
};
const text = () => document.querySelector(".scan")?.textContent?.replace(/\s+/g, " ");
const status = () => document.querySelector("[role=status]")?.textContent;

/** Fresh modules: the synced folders are looked up once a session. */
async function render(cloud: { label: string; path: string }[]) {
  vi.resetModules();
  vi.mocked(invoke).mockImplementation((command) =>
    command === "detect_cloud_folders" ? Promise.resolve(cloud) : answer(),
  );
  svelte = await import("svelte");
  const { default: FolderScan } = await import("./FolderScan.svelte");
  scan = svelte.mount(FolderScan, { target: document.body });
  await settle();
}

beforeEach(() => {
  answer = () => Promise.resolve({ images: [], total_size: 0, skipped: 0, not_downloaded: 0 });
  localStorage.clear();
});
afterEach(async () => {
  await svelte.unmount(scan);
  document.body.replaceChildren();
  vi.mocked(invoke).mockReset();
  vi.mocked(open).mockReset();
});

it("offers the synced folders and scans the chosen one without the picker", async () => {
  await render([{ label: "Dropbox", path: "/me/Dropbox" }]);
  const options = [...document.querySelectorAll<HTMLButtonElement>("[role=option]")];
  expect(options.map((o) => o.textContent?.trim())).toEqual(["On this computer", "Dropbox"]);
  options[1].click();
  await settle();
  expect(open).not.toHaveBeenCalled();
  expect(invoke).toHaveBeenCalledWith("scan_folder", { path: "/me/Dropbox", recursive: true });
  expect(text()).toContain("No photos found in that folder.");
  expect(status()).toBe("No photos found in that folder.");
});

it("shows what takes the most space, the small types together, and what it did not look at", async () => {
  await render([]);
  const images = ["heic", "jpg", "png", "tiff", "bmp", "webp"].map((extension, i) => ({
    path: `/p/${i}`,
    relative_path: `${i}`,
    size: 60 - i * 10,
    extension,
  }));
  answer = () =>
    Promise.resolve({
      images,
      total_size: 210,
      skipped: 0,
      not_downloaded: 38,
      skipped_libraries: 0,
    });
  vi.mocked(open).mockResolvedValueOnce("/me/Trip 2025");
  document.querySelector("button")!.click();
  await settle();
  expect(text()).toContain("What takes the most space in Trip 2025");
  expect(text()).toMatch(/Last folder, \w+ \d+, 210 B/);
  const list = document.querySelector<HTMLElement>("ul")!;
  expect([...list.children].map((li) => li.textContent)).toEqual([
    "HEIC 29%",
    "JPG 24%",
    "PNG 19%",
    "TIFF 14%",
    "Other 14%",
  ]);
  // The keyboard gets to the percentages, which rest until then.
  expect(list.tabIndex).toBe(0);
  expect(text()).toContain("38 online-only items skipped");
});

it("says when the folder could not be read, in the person's words, and lets them try again", async () => {
  await render([{ label: "Dropbox", path: "/me/Dropbox" }]);
  answer = () => Promise.reject({ kind: "failed", message: "Permission denied (os error 13)" });
  vi.mocked(open).mockResolvedValue("/locked");
  document.querySelector<HTMLElement>("[role=option]")!.click();
  await settle();
  const alert = document.querySelector("[role=alert]");
  expect(alert?.textContent).toContain("Couldn’t read that folder.");
  expect(alert?.textContent).not.toContain("os error");
  alert?.querySelector<HTMLElement>("[role=option]")!.click();
  await settle();
  expect(open).toHaveBeenCalledTimes(2);
});

it("keeps the keyboard's place while it looks and when it ends, whichever way", async () => {
  await render([]);
  for (const outcome of ["resolve", "reject"] as const) {
    let finish = () => {};
    answer = () =>
      new Promise((resolve, reject) => {
        finish = () =>
          outcome === "resolve"
            ? resolve({ images: [], total_size: 0, skipped: 0, not_downloaded: 0 })
            : reject({ kind: "failed", message: "no" });
      });
    vi.mocked(open).mockResolvedValueOnce("/me/Trip");
    const button = document.querySelector("button")!;
    button.focus();
    button.click();
    await settle();
    expect(status()).toBe("Looking through the folder");
    expect(document.activeElement?.tagName).toBe("H2");
    finish();
    await settle();
    expect(document.activeElement?.tagName).toBe("H2");
  }
});

it("rings the heading it moves the focus to only for a person at the keyboard", async () => {
  await render([]);
  const ringed = async (how: Event) => {
    vi.mocked(open).mockResolvedValueOnce("/me/Trip");
    const button = document.querySelector("button")!;
    button.dispatchEvent(how);
    button.click();
    await settle();
    expect(document.activeElement?.tagName).toBe("H2");
    return !document.activeElement!.matches(".by-mouse");
  };
  expect(await ringed(new MouseEvent("pointerdown", { bubbles: true }))).toBe(false);
  expect(await ringed(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }))).toBe(true);
});
