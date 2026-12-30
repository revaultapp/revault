import { afterEach, describe, expect, it, vi } from "vitest";
import { createRawSnippet, flushSync, mount, unmount } from "svelte";

import { invoke } from "@tauri-apps/api/core";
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

it("ToolShell shows no green panel while the page has no action to offer", () => {
  const empty = createRawSnippet(() => ({ render: () => "<span></span>" }));
  const props = $state({
    files: [{ path: "/a.mov", name: "a.mov", status: "pending" }],
    isProcessing: false,
    targetPct: 0,
    progressLabel: "",
    onfiles: () => {},
    onbrowse: () => {},
    onclear: () => {},
    actionLabel: "",
    onaction: () => {},
    headerText: "1 video",
    showThumbnails: false,
    fileDetail: empty,
    fileStatus: empty,
  });
  instances.push(mount(ToolShell, { target: document.body, props }));
  flushSync();
  expect(document.querySelector(".lit")).toBeNull();
  props.actionLabel = "Trim clip";
  flushSync();
  expect(document.querySelector(".lit .action-btn")).not.toBeNull();
});

describe("ToolShell thumbnails", () => {
  it("does not walk the whole list again for each thumbnail", async () => {
    // Pinned: the number of thumbnails asked for at once follows the machine's CPUs.
    vi.spyOn(navigator, "hardwareConcurrency", "get").mockReturnValue(10);
    // One task per answer, as the IPC delivers them, over several groups.
    vi.mocked(invoke).mockImplementation(
      () => new Promise((resolve) => setTimeout(resolve, 10, "data:image/png;base64,AA==")),
    );
    const empty = createRawSnippet(() => ({ render: () => "<span></span>" }));
    let reads = 0;
    const files = Array.from({ length: 200 }, (_, i) => ({
      get path() {
        reads++;
        return `/${i}.jpg`;
      },
      name: `${i}.jpg`,
      status: "pending",
    }));
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(
      mount(ToolShell, {
        target,
        props: {
          files,
          isProcessing: false,
          targetPct: 0,
          progressLabel: "",
          onfiles: () => {},
          onbrowse: () => {},
          onclear: () => {},
          actionLabel: "Go",
          onaction: () => {},
          headerText: "",
          fileDetail: empty,
          fileStatus: empty,
        },
      }),
    );
    flushSync();

    await vi.waitFor(() => expect(target.querySelectorAll("img.file-thumb")).toHaveLength(200), {
      timeout: 4000,
    });

    expect(invoke).toHaveBeenCalledTimes(200);
    expect(reads / files.length).toBeLessThan(20);
  });
});
