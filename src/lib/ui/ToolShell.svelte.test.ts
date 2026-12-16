import { afterEach, describe, expect, it, vi } from "vitest";
import { createRawSnippet, flushSync, mount, unmount } from "svelte";

import ToolShell from "./ToolShell.svelte";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => new Promise(() => {})) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

// jsdom has no Web Animations API; Svelte transitions only need a cancellable handle.
Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve() })) as never;

const instances: ReturnType<typeof mount>[] = [];

afterEach(async () => {
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  document.body.replaceChildren();
});

describe("ToolShell focus", () => {
  it("moves focus to the results heading when processing finishes", () => {
    const empty = createRawSnippet(() => ({ render: () => "<span></span>" }));
    const props = $state({
      files: [{ path: "/a.jpg", name: "a.jpg", status: "pending" }],
      isProcessing: false,
      targetPct: 0,
      progressLabel: "",
      onfiles: () => {},
      onbrowse: () => {},
      onclear: () => {},
      actionLabel: "Go",
      onaction: () => {},
      headerText: "1 of 1 done",
      showThumbnails: false,
      fileDetail: empty,
      fileStatus: empty,
    });
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(ToolShell, { target, props }));
    flushSync();
    expect(document.activeElement?.tagName).not.toBe("H2");

    props.isProcessing = true;
    flushSync();
    props.isProcessing = false;
    flushSync();

    expect(document.activeElement?.textContent).toBe("1 of 1 done");
  });
});
