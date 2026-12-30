import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import { get } from "svelte/store";

const open = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => false }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open }));

import { setLocale } from "#lib/shared/locale.svelte.ts";
import { updates } from "#lib/features/updates/updates.ts";
import type { AvailableUpdate, UpdateAdapter } from "#lib/features/updates/updates.ts";
import { isCompressing, qualityPreset } from "#lib/features/optimize/compress.ts";
import { videoPrivacyMode } from "#lib/features/video/video.ts";
import {
  defaultImagePreset,
  defaultOutputDir,
  defaultVideoPreset,
  defaultVideoPrivacy,
} from "./settings.ts";
import { theme } from "./theme.ts";
import SettingsPage from "./SettingsPage.svelte";

let instance: ReturnType<typeof mount>;

beforeEach(() => {
  open.mockReset();
  setLocale("en");
  for (const store of [
    defaultOutputDir,
    defaultImagePreset,
    defaultVideoPreset,
    defaultVideoPrivacy,
  ])
    store.set(null);
  instance = mount(SettingsPage, { target: document.body });
  flushSync();
});

afterEach(async () => {
  await unmount(instance);
  document.body.replaceChildren();
  isCompressing.set(false);
  updates.status.set("idle");
  updates.pendingUpdate.set(null);
  updates.errorOperation.set(null);
});

function button(name: string | RegExp): HTMLButtonElement {
  const found = [...document.querySelectorAll("button")].find((b) => {
    const label = b.getAttribute("aria-label") ?? b.textContent?.trim() ?? "";
    return typeof name === "string" ? label === name : name.test(label);
  });
  if (!found) throw new Error(`no button ${name}`);
  return found;
}

/** Opens the sheet of `label` and picks the option that starts with `option`. */
function choose(label: string, option: string) {
  button(new RegExp(`^${label}:`)).click();
  const options = document.querySelectorAll<HTMLElement>(
    `[role=listbox][aria-label="${label}"] [role=option]`,
  );
  [...options].find((o) => o.textContent?.trim().startsWith(option))!.click();
  flushSync();
}

const settle = async () => {
  await new Promise((done) => setTimeout(done));
  flushSync();
};
const said = () => document.querySelector("[role=status]")!.textContent;
const panel = () => document.querySelector(".panel")!.textContent;
const checked = (group: string) =>
  document
    .querySelector(`[role=radiogroup][aria-label="${group}"] [aria-checked="true"]`)
    ?.textContent?.trim();

const adapter = (over: Partial<UpdateAdapter>): UpdateAdapter => ({
  check: async () => null,
  download: async () => {},
  restart: async () => {},
  ...over,
});

it("a starting choice reaches its tool at once, and the last one used is no choice", () => {
  qualityPreset.set("Balanced");
  choose("Photos", "Smallest");
  expect(get(defaultImagePreset)).toBe("Smallest");
  expect(get(qualityPreset)).toBe("Smallest");

  choose("Videos", "High Quality");
  expect(get(defaultVideoPreset)).toBe("HighQuality");

  choose("Video privacy", "Maximum");
  expect(get(videoPrivacyMode)).toBe("full");

  choose("Photos", "Last used");
  expect(get(defaultImagePreset)).toBeNull();
  // Nothing imposed: the tool keeps what it had.
  expect(get(qualityPreset)).toBe("Smallest");
});

it("explains what is chosen in each row", () => {
  const row = () => document.querySelectorAll("li")[2].querySelector("p")!.textContent;
  expect(row()).toBe("Same as last time.");
  choose("Video privacy", "Location only");
  expect(row()).toBe("Keeps the date and the camera.");
});

it("another folder: asked for, kept, changed and undone", async () => {
  open.mockResolvedValueOnce("/Users/a/Light photos");
  button("Another folder").click();
  flushSync();
  button("Choose folder").click();
  await settle();
  expect(get(defaultOutputDir)).toBe("/Users/a/Light photos");
  expect(checked("Where to save")).toBe("Another folder");
  expect(said()).toContain("Light photos");

  open.mockResolvedValueOnce("D:\\");
  button("Choose another").click();
  await settle();
  expect(get(defaultOutputDir)).toBe("D:\\");
  expect(said()).toContain("D:\\");

  button("Same folder").click();
  await settle();
  expect(get(defaultOutputDir)).toBeNull();
  expect(said()).toContain("Next to each original");
});

it("another folder opens no dialog and stores nothing until one is chosen", async () => {
  const hint = () => document.querySelector(".where p")!.textContent;
  button("Same folder").focus();
  button("Same folder").dispatchEvent(
    new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }),
  );
  flushSync();
  expect(open).not.toHaveBeenCalled();
  expect(checked("Where to save")).toBe("Another folder");
  // Still true: that is where files go.
  expect(hint()).toContain("Next to each original");

  open.mockResolvedValueOnce(null);
  button("Choose folder").click();
  await settle();
  expect(open).toHaveBeenCalledOnce();
  expect(get(defaultOutputDir)).toBeNull();
  expect(hint()).toContain("Next to each original");

  await unmount(instance);
  instance = mount(SettingsPage, { target: document.body });
  flushSync();
  expect(checked("Where to save")).toBe("Same folder");
});

it("theme and language apply at once", () => {
  button("Dark").click();
  expect(get(theme)).toBe("dark");
  button("Español").click();
  flushSync();
  expect(document.querySelector("h2")!.textContent).toBe("Con qué se empieza");
});

it("asking for updates: waits, says how it went and keeps the focus", async () => {
  let answer!: (update: AvailableUpdate | null) => void;
  updates.setAdapter(adapter({ check: () => new Promise((done) => (answer = done)) }));
  button("Check for updates").click();
  flushSync();
  expect(panel()).toContain("Looking for a new version");
  expect(button("One moment").disabled).toBe(true);
  // What a browser does with the focus of a button that is off.
  (document.activeElement as HTMLElement).blur();

  answer(null);
  await settle();
  expect(panel()).toContain("Revault is up to date");
  expect(said()).toBe("Revault is up to date");
  expect(document.activeElement).toBe(button("Check for updates"));
});

it("a check that failed is said only to who asked for one", async () => {
  updates.setAdapter(adapter({ check: () => Promise.reject(new Error("offline")) }));
  await updates.checkForUpdates();
  flushSync();
  expect(panel()).toContain(`Version ${__APP_VERSION__}`);

  button("Check for updates").click();
  await settle();
  expect(panel()).toContain("Couldn’t check. See if you are online.");
  expect(button("Try again").disabled).toBe(false);
});

it("a new version: one button to download it, retry and restart", async () => {
  const download = vi.fn<UpdateAdapter["download"]>().mockRejectedValueOnce(new Error("cut"));
  const restart = vi
    .fn<UpdateAdapter["restart"]>()
    .mockRejectedValueOnce(Object.assign(new Error("no"), { operation: "install" }));
  updates.setAdapter(adapter({ check: async () => ({ version: "9.9.9" }), download, restart }));
  button("Check for updates").click();
  await settle();
  expect(panel()).toContain("9.9.9 is ready to download");

  button("Update now").click();
  await settle();
  expect(panel()).toContain("Couldn’t download 9.9.9");

  let finish!: () => void;
  download.mockImplementationOnce((_, progress) => {
    progress({ downloaded: 41e6, total: 96e6 });
    return new Promise((done) => (finish = done));
  });
  button("Try again").click();
  flushSync();
  expect(panel()).toContain("Downloading: 41 MB of 96 MB");
  // Read out at every tick, it would never stop talking.
  expect(said()).not.toContain("41 MB");
  finish();
  await settle();

  button("Restart to update").click();
  await settle();
  expect(panel()).toContain("Couldn’t install 9.9.9");
  button("Try again").click();
  await settle();
  expect(restart).toHaveBeenCalledTimes(2);
});

it("while a job runs, the update button is off and says why", async () => {
  const check = vi.fn<UpdateAdapter["check"]>().mockResolvedValue({ version: "9.9.9" });
  updates.setAdapter(adapter({ check }));
  const why = "Available once the current job finishes.";

  isCompressing.set(true);
  flushSync();
  expect(button("Check for updates").disabled).toBe(true);
  expect(panel()).toContain(why);

  isCompressing.set(false);
  flushSync();
  expect(panel()).not.toContain(why);
  button("Check for updates").click();
  await settle();
  expect(check).toHaveBeenCalledOnce();

  isCompressing.set(true);
  flushSync();
  expect(button("Update now").disabled).toBe(true);
  expect(panel()).toContain(why);
});

it("installed but not restarted: says so and offers to try again", async () => {
  const restart = vi
    .fn<UpdateAdapter["restart"]>()
    .mockRejectedValueOnce(Object.assign(new Error("no"), { operation: "restart" }));
  updates.setAdapter(adapter({ check: async () => ({ version: "9.9.9" }), restart }));
  for (const name of ["Check for updates", "Update now", "Restart to update"]) {
    button(name).click();
    await settle();
  }
  expect(panel()).toContain("The update is installed. Try restarting again.");
  button("Try again").click();
  await settle();
  expect(restart).toHaveBeenCalledTimes(2);
});
