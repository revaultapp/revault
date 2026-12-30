import { describe, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";

const unlisten = vi.fn();
let resolveListener: (fn: () => void) => void = () => {};
let emitDrag: (event: { payload: { type: string; paths: string[] } }) => void = () => {};

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({
    onDragDropEvent: (handler: typeof emitDrag) =>
      new Promise((resolve) => {
        emitDrag = handler;
        resolveListener = resolve;
      }),
  }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("svelte/motion", async (importOriginal) => {
  const actual = await importOriginal<typeof import("svelte/motion")>();
  return { ...actual, prefersReducedMotion: { current: true } };
});

import DropZone from "./DropZone.svelte";

describe("DropZone", () => {
  it("removes the drag-drop listener even if it registers after unmount", async () => {
    const target = document.createElement("div");
    document.body.append(target);
    const instance = mount(DropZone, { target, props: { onfiles: () => {} } });
    flushSync();

    await unmount(instance);
    resolveListener(unlisten);
    await Promise.resolve();

    expect(unlisten).toHaveBeenCalledOnce();
    target.remove();
  });

  it("shows the unsupported-format message without animating when reduced motion is on", async () => {
    // jsdom has no Web Animations API, which Svelte transitions run on.
    const animate = vi.fn(() => ({ cancel() {} }) as Animation);
    Element.prototype.animate = animate;
    const target = document.createElement("div");
    document.body.append(target);
    const instance = mount(DropZone, { target, props: { onfiles: () => {} } });
    flushSync();

    emitDrag({ payload: { type: "drop", paths: ["/notes.xyz"] } });
    await tick();

    expect(target.querySelector('[role="alert"]')?.textContent).toContain("not supported");
    expect(animate).not.toHaveBeenCalled();
    await unmount(instance);
    target.remove();
  });

  it("says the page's own words when what is dropped is not for it", async () => {
    const target = document.createElement("div");
    document.body.append(target);
    const props = { onfiles: () => {}, rejectedText: "That is a photo. Drop its folder." };
    const instance = mount(DropZone, { target, props });
    flushSync();
    emitDrag({ payload: { type: "drop", paths: ["/notes.xyz"] } });
    await tick();
    expect(target.querySelector('[role="alert"]')?.textContent?.trim()).toBe(props.rejectedText);
    await unmount(instance);
    target.remove();
  });
});
