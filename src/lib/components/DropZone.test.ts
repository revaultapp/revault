import { describe, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";

const unlisten = vi.fn();
let resolveListener: (fn: () => void) => void = () => {};

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({
    onDragDropEvent: () =>
      new Promise((resolve) => {
        resolveListener = resolve;
      }),
  }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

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
});
