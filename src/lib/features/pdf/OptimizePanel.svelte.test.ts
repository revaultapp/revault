import { afterEach, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import OptimizePanel from "./OptimizePanel.svelte";
import { files } from "./pdf.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => new Promise(() => {})) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve() })) as never;
Element.prototype.getAnimations ??= () => [];

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
  files.set([]);
});

it.each([
  [538_400, 536_100, "538.4 KB → 536.1 KB (2.3 KB smaller)"],
  [536_100, 538_400, "536.1 KB → 538.4 KB (2.3 KB larger)"],
  [1_000_000, 600_000, "1 MB → 600 KB (40% smaller)"],
  [538_400, 538_400, "538.4 KB → 538.4 KB (no change)"],
])("a PDF that went from %d to %d bytes says so", (originalSize, outputSize, text) => {
  files.set([{ path: "/a.pdf", name: "a.pdf", status: "done", originalSize, outputSize }]);
  const target = document.createElement("div");
  document.body.append(target);
  instance = mount(OptimizePanel, { target, props: { revealError: "", onprivacy: () => {} } });
  flushSync();

  expect(target.querySelector(".size-delta")?.textContent).toBe(text);
});
