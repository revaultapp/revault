import { afterEach, expect, it } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import Sidebar from "./Sidebar.svelte";

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
});

it("a count is part of its page's name, and none is shown for zero", () => {
  instance = mount(Sidebar, { target: document.body, props: { counts: { video: 2, pdf: 0 } } });
  flushSync();
  const names = [...document.querySelectorAll(".nav-item")].map((b) =>
    b.textContent?.trim().replace(/\s+/g, " "),
  );
  expect(names).toEqual([
    "Home",
    "Optimize",
    "Duplicates",
    "Privacy",
    "Video 2",
    "PDF",
    "Settings",
  ]);
});
