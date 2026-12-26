import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, unmount, type Component } from "svelte";
import { get, type Writable } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";

import CompressPage from "./CompressPage.svelte";
import ConvertPage from "./ConvertPage.svelte";
import ResizePage from "./ResizePage.svelte";
import * as compress from "./compress.ts";
import * as convert from "./convert.ts";
import * as resize from "./resize.ts";
import { activity } from "#lib/shared/activity.ts";
import { history } from "#lib/shared/history.ts";
import { savings } from "#lib/shared/savings.ts";
import type { BaseFile } from "#lib/shared/types.ts";

const event = vi.hoisted(() => ({ emit: (_payload: unknown) => {} }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (_name: string, handler: (e: { payload: unknown }) => void) => {
    event.emit = (payload) => handler({ payload });
    return () => {};
  }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ revealItemInDir: vi.fn() }));

Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve() })) as never;
Element.prototype.getAnimations ??= () => [];

let instance: ReturnType<typeof mount> | undefined;
let target: HTMLElement;
/** The batch commands sent so far, each with the way to answer it. */
let sent: { command: string; args: Record<string, unknown>; answer: (r: unknown[]) => void }[];

beforeEach(() => {
  sent = [];
  vi.mocked(invoke).mockImplementation(((command: string, args: Record<string, unknown>) => {
    if (["compress_images", "convert_images", "resize_images"].includes(command))
      return new Promise((answer) => sent.push({ command, args, answer }));
    return command === "cancel_photo_batch" ? Promise.resolve() : new Promise(() => {});
  }) as never);
});

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
  for (const { files } of [compress, convert, resize]) files.set([]);
  convert.selectedPlatforms.set([]);
});

const names = ["a.jpg", "b.jpg", "c.jpg"];
const list = names.map((name) => ({
  path: `/${name}`,
  name,
  size: 100,
  status: "pending" as const,
  sourceFormat: "JPG",
}));
const result = (path: string, error: string | null = null) => ({
  input_path: path,
  output_path: error ? "" : `${path}.out`,
  original_size: 100,
  compressed_size: 40,
  resized_size: 40,
  already_optimal: false,
  error,
});

function render(page: Component) {
  target = document.createElement("div");
  document.body.append(target);
  instance = mount(page, { target });
  flushSync();
}
const click = (selector: string) => {
  target.querySelector<HTMLButtonElement>(selector)!.click();
  flushSync();
};
const cancelButton = () => target.querySelector<HTMLButtonElement>(".progress-wrap button")!;
const nextCall = async (count: number) => {
  await vi.waitFor(() => expect(sent).toHaveLength(count));
  flushSync();
};

describe.each([
  { tool: "Compress", page: CompressPage, files: compress.files, jobs: [3, 1] },
  { tool: "Convert", page: ConvertPage, files: convert.files, jobs: [3, 1] },
  { tool: "Resize", page: ResizePage, files: resize.files, jobs: [] },
])("$tool batch", ({ tool, page, files, jobs }) => {
  const statuses = () => get(files as Writable<BaseFile[]>).map((f) => f.status);

  it("counts photos, stops on Cancel, says what happened to each and can start again", async () => {
    history.clearJobs();
    files.set(list as never);
    render(page as Component);
    click(".action-btn");
    await nextCall(1);
    expect(target.textContent).toContain("0 of 3 files");

    event.emit({ tool, current: 2, total: 3 });
    flushSync();
    expect(target.textContent).toContain("2 of 3 files");
    expect(target.querySelector("[role=progressbar]")!.getAttribute("aria-valuenow")).toBe("67");

    const button = cancelButton();
    expect(button.textContent!.trim()).toBe("Cancel");
    button.click();
    flushSync();
    expect(invoke).toHaveBeenCalledWith("cancel_photo_batch", { tool });
    // The button stays, or keyboard focus would be lost while the last photos finish.
    expect(cancelButton()).toBe(button);
    expect(button.textContent!.trim()).toBe("Stopping after the current photos…");

    sent[0].answer([result("/a.jpg"), result("/b.jpg", "corrupt file")]);
    await vi.waitFor(() => expect(target.querySelector(".progress-wrap")).toBeNull());
    flushSync();
    expect(statuses()).toEqual(["done", "error", "cancelled"]);
    const rows = [...target.querySelectorAll(".file-row")].map((r) => r.textContent);
    expect(rows[1]).toContain("corrupt file");
    expect(rows[2]).toContain("Cancelled");
    expect(target.querySelector(".action-btn svg")).toBeNull();

    click(".action-btn");
    await nextCall(2);
    expect(cancelButton().textContent!.trim()).toBe("Cancel");
    sent[1].answer(names.map((name) => result(`/${name}`)));
    await vi.waitFor(() => expect(statuses()).toEqual(["done", "done", "done"]));
    // Home's latest jobs: only the photos that finished. Resize adds to no total, so to no job.
    expect(get(history).jobs.map((j) => j.files)).toEqual(jobs);
  });
});

describe("export for social media", () => {
  it("finishes each photo in every platform and stops at a cancel", async () => {
    convert.files.set(list);
    convert.selectedPlatforms.set(["youtube", "tiktok"]);
    render(ConvertPage as Component);
    click(".social-export-btn");
    await nextCall(1);
    sent[0].answer([result("/a.jpg")]);
    await nextCall(2);
    expect(target.textContent).toContain("0 of 3 files");
    sent[1].answer([result("/a.jpg")]);
    await nextCall(3);
    expect(target.textContent).toContain("1 of 3 files");
    expect(sent.map(({ args }) => [args.tool, args.paths, args.suffix])).toEqual([
      ["Convert", ["/a.jpg"], "_youtube"],
      ["Convert", ["/a.jpg"], "_tiktok"],
      ["Convert", ["/b.jpg"], "_youtube"],
    ]);

    cancelButton().click();
    sent[2].answer([result("/b.jpg")]);
    await vi.waitFor(() => expect(get(convert.isConverting)).toBe(false));
    expect(sent).toHaveLength(3);
    expect(get(convert.files).map((f) => f.status)).toEqual(["done", "done", "cancelled"]);
  });

  it("repeats a cancel that overtook its photo", async () => {
    convert.files.set(list.slice(0, 1));
    convert.selectedPlatforms.set(["youtube"]);
    render(ConvertPage as Component);
    click(".social-export-btn");
    await nextCall(1);
    const cancels = () =>
      vi.mocked(invoke).mock.calls.filter(([command]) => command === "cancel_photo_batch").length;
    const before = cancels();

    cancelButton().click();
    expect(cancels()).toBe(before + 1);
    await vi.waitFor(() => expect(cancels()).toBe(before + 2));

    sent[0].answer([]);
    await vi.waitFor(() => expect(get(convert.isConverting)).toBe(false));
    expect(get(convert.files)[0].status).toBe("cancelled");
  });

  // One photo, YouTube then TikTok: `null` is a copy the cancel left undone in the backend.
  it.each([
    { name: "a cancel after a written copy", errors: [""], status: "done", counted: 1 },
    { name: "a cancel after a failure", errors: ["disk full"], status: "error", counted: 0 },
    { name: "a cancel before any copy", errors: [null], status: "cancelled", counted: 0 },
    { name: "a failure, then a copy", errors: ["disk full", ""], status: "error", counted: 1 },
    { name: "a copy, then a failure", errors: ["", "disk full"], status: "error", counted: 1 },
  ])("tells a photo's row from all its platforms: $name", async ({ errors, status, counted }) => {
    convert.files.set(list.slice(0, 1));
    convert.selectedPlatforms.set(["youtube", "tiktok"]);
    const before = get(savings);
    const activities = get(activity);
    history.clearJobs();
    render(ConvertPage as Component);
    click(".social-export-btn");
    for (const [i, error] of errors.entries()) {
      await nextCall(i + 1);
      if (errors.length === 1) cancelButton().click();
      sent[i].answer(error === null ? [] : [result("/a.jpg", error || null)]);
    }
    await vi.waitFor(() => expect(get(convert.isConverting)).toBe(false));
    flushSync();

    expect(sent).toHaveLength(errors.length);
    expect(get(convert.files)[0].status).toBe(status);
    const row = target.querySelector(".file-row")!;
    expect(row.textContent!.includes("disk full")).toBe(status === "error");
    expect(row.textContent!.includes("Cancelled")).toBe(status === "cancelled");
    expect(row.querySelector(".compare-btn") !== null).toBe(status === "done");
    expect(get(savings).operationsCount - before.operationsCount).toBe(counted);
    expect(get(savings).totalSavedBytes - before.totalSavedBytes).toBe(counted * 60);
    expect(get(activity) !== activities).toBe(counted === 1);
    expect(get(history).jobs.map((j) => j.saved)).toEqual(counted ? [60] : []);
  });
});
