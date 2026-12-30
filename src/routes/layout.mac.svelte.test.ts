import { afterEach, expect, it, vi } from "vitest";
import { createRawSnippet, flushSync, mount, unmount } from "svelte";

import { activePage, redesigned } from "#lib/shared/nav.ts";
import ToolLayout from "#lib/ui/ToolLayout.svelte";
import Layout from "./+layout.svelte";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => []), isTauri: () => false }));
vi.mock("#lib/shared/platform.ts", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  isMac: true,
}));

const instances: ReturnType<typeof mount>[] = [];

afterEach(async () => {
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  redesigned.clear();
  activePage.set("dashboard");
  document.body.replaceChildren();
});

const text = createRawSnippet(() => ({ render: () => "<p>page</p>" }));
/** Tauri's rule for a bare attribute: only a press on the element itself drags. */
const drags = (selector: string) =>
  document.querySelector(selector)!.getAttribute("data-tauri-drag-region");

/** Whether a press at `x` on the element gets to Tauri, which listens on the document. */
function reaches(selector: string, x: number) {
  const el = document.querySelector(selector)!;
  // 300 px wide, with a scroll bar in the last 15.
  Object.defineProperty(el, "clientWidth", { value: 285, configurable: true });
  const press = new MouseEvent("mousedown", { bubbles: true });
  Object.defineProperty(press, "offsetX", { value: x });
  const tauri = vi.fn();
  document.addEventListener("mousedown", tauri, { once: true });
  el.dispatchEvent(press);
  document.removeEventListener("mousedown", tauri);
  return tauri.mock.calls.length === 1;
}

// With scroll bars always in sight, a drag on one took the window with it.
it("macOS: a press on a scroll bar scrolls, and beside it drags", () => {
  redesigned.add("dashboard");
  instances.push(mount(Layout, { target: document.body, props: { children: text } }));
  instances.push(mount(ToolLayout, { target: document.body, props: { children: text } }));
  flushSync();
  for (const scroller of ["aside .scroll", "main", ".tool-layout"]) {
    expect.soft(reaches(scroller, 290), scroller).toBe(false);
    expect.soft(reaches(scroller, 280), scroller).toBe(true);
  }
});

// With no title bar, macOS moves the window only from where the page says.
it("macOS: the window moves from the edge, the menu and the strip over a page", () => {
  redesigned.clear();
  instances.push(mount(Layout, { target: document.body, props: { children: text } }));
  flushSync();
  expect(drags(".shell")).toBe("");
  expect(drags("aside")).toBe("deep");
  expect(drags(".topbar")).toBe("deep");
  expect(drags("main")).toBeNull();

  redesigned.add("optimize");
  activePage.set("optimize");
  flushSync();
  expect(drags("main")).toBe("");
});

// In a low window it covers the strip around the cards, so it has to drag too.
it("macOS: a tool's layout drags from its own gaps", () => {
  instances.push(mount(ToolLayout, { target: document.body, props: { children: text } }));
  flushSync();
  expect(drags(".tool-layout")).toBe("");
});
