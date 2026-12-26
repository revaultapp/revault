import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { get } from "svelte/store";

import OrganizePanel from "./OrganizePanel.svelte";
import { clearOrganize, organizeFile, organizePages, organizeThumbs } from "./organize.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => new Promise(() => {})) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

// jsdom has no Web Animations API; animate:flip only needs a cancellable handle.
Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve() })) as never;
Element.prototype.getAnimations ??= () => [];

const instances: ReturnType<typeof mount>[] = [];

afterEach(async () => {
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  document.body.replaceChildren();
  clearOrganize();
});

function mountThreePages() {
  organizeFile.set({ path: "/docs/a.pdf", name: "a.pdf" });
  organizeThumbs.set(["data:1", "data:2", "data:3"]);
  organizePages.set([1, 2, 3].map((page) => ({ page, rotate: 0 })));
  const target = document.createElement("div");
  document.body.append(target);
  instances.push(mount(OrganizePanel, { target }));
  flushSync();
  return (label: string) =>
    target.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!;
}

const settle = async () => {
  await tick();
  await tick();
};
const chosen = () => document.querySelector("[role=radio][aria-checked=true]");

describe("OrganizePanel", () => {
  it("acts on the chosen page and keeps the focus, on the other direction at an end", async () => {
    const button = mountThreePages();
    button("Page 2").click();
    flushSync();

    button("Earlier: move page 2").focus();
    button("Earlier: move page 2").click();
    await settle();

    expect(get(organizePages).map((p) => p.page)).toEqual([2, 1, 3]);
    expect(chosen()?.getAttribute("aria-label")).toBe("Page 2");
    // Page 2 is now first, so "earlier" is disabled and focus goes to "later".
    expect(button("Earlier: move page 2").disabled).toBe(true);
    expect(document.activeElement).toBe(button("Later: move page 2"));
  });

  it("chooses the next page after a delete, and the last page cannot be deleted", async () => {
    const button = mountThreePages();
    button("Page 2").click();
    flushSync();

    button("Delete the page 2").click();
    await settle();
    expect(chosen()?.getAttribute("aria-label")).toBe("Page 3");

    button("Delete the page 3").focus();
    button("Delete the page 3").click();
    await settle();
    // Only page 1 is left: its delete button is disabled, so focus lands on rotate.
    expect(get(organizePages).map((p) => p.page)).toEqual([1]);
    expect(button("Delete the page 1").disabled).toBe(true);
    expect(document.activeElement).toBe(button("Left: rotate page 1"));
  });

  it("is one stop for Tab, with the arrows going from page to page", () => {
    const button = mountThreePages();
    const stops = () => document.querySelectorAll("[role=radio][tabindex='0']");
    expect(stops()).toHaveLength(1);

    button("Page 1").focus();
    button("Page 1").dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }),
    );
    flushSync();
    expect(document.activeElement).toBe(button("Page 2"));
    expect(chosen()).toBe(button("Page 2"));
    expect(stops()).toHaveLength(1);
  });
});
