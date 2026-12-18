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

describe("OrganizePanel focus", () => {
  it("keeps focus on the moved page, falling back to the other direction at an end", async () => {
    const button = mountThreePages();

    button("Move page 2 earlier").focus();
    button("Move page 2 earlier").click();
    await tick();
    await tick();

    expect(get(organizePages).map((p) => p.page)).toEqual([2, 1, 3]);
    // Page 2 is now first, so "earlier" is disabled and focus goes to "later".
    expect(button("Move page 2 earlier").disabled).toBe(true);
    expect(document.activeElement).toBe(button("Move page 2 later"));
  });

  it("moves focus to the next page after a delete, and the last page cannot be deleted", async () => {
    const button = mountThreePages();

    button("Delete page 2").click();
    await tick();
    await tick();
    expect(document.activeElement).toBe(button("Delete page 3"));

    button("Delete page 3").click();
    await tick();
    await tick();
    // Only page 1 is left: its delete button is disabled, so focus lands on rotate.
    expect(button("Delete page 1").disabled).toBe(true);
    expect(document.activeElement).toBe(button("Rotate page 1 left"));
  });
});
