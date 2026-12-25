import { readFileSync } from "node:fs";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createRawSnippet, flushSync, mount, unmount } from "svelte";

import { activePage, redesigned } from "#lib/shared/nav.ts";
import Layout from "./+layout.svelte";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => []), isTauri: () => false }));

let instance: ReturnType<typeof mount> | undefined;

beforeEach(() => {
  instance = mount(Layout, {
    target: document.body,
    props: { children: createRawSnippet(() => ({ render: () => "<p>page</p>" })) },
  });
  flushSync();
});

afterEach(async () => {
  if (instance) await unmount(instance);
  redesigned.clear();
  activePage.set("dashboard");
  document.body.replaceChildren();
});

it("the menu is words, with the shield once, and marks where you are", () => {
  const items = [...document.querySelectorAll<HTMLButtonElement>("aside .nav-item")];
  expect(items.map((i) => i.textContent?.trim())).toEqual([
    "Home",
    "Optimize",
    "Duplicates",
    "Privacy",
    "Video",
    "PDF",
    "Settings",
  ]);
  expect(document.querySelectorAll("aside svg")).toHaveLength(1);
  items[5].click();
  flushSync();
  expect(items.map((i) => i.getAttribute("aria-current"))).toEqual([
    ...Array(5).fill(null),
    "page",
    null,
  ]);
});

it("a redesigned page brings its own heading, so the shell shows none", () => {
  expect(document.querySelector("h1")?.textContent).toBe("Home");
  redesigned.add("settings");
  activePage.set("settings");
  flushSync();
  expect(document.querySelector("h1")).toBeNull();
  activePage.set("video");
  flushSync();
  expect(document.querySelector("h1")?.textContent).toBe("Video");
});

// Tauri draws the system's title bar unless `decorations` is off; macOS lays its three buttons
// over the page, and only there the app drags the window itself.
it("the window's buttons are the system's", () => {
  for (const file of ["tauri.conf.json", "tauri.e2e.conf.json"]) {
    const [window] = JSON.parse(readFileSync(`src-tauri/${file}`, "utf8")).app.windows;
    expect(window.decorations ?? true).toBe(true);
    expect(window.titleBarStyle).toBe("Overlay");
  }
  expect(readFileSync("src-tauri/src/lib.rs", "utf8")).not.toContain("set_decorations");
  // jsdom is neither: no drag region in the page.
  expect(document.querySelector("[data-tauri-drag-region]")).toBeNull();
});
