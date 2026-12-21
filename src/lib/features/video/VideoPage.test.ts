import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";

import VideoPage from "./VideoPage.svelte";
import { ffmpegStatus, videoFiles, videoMode, type VideoFile, type VideoMode } from "./video.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ revealItemInDir: vi.fn() }));

// jsdom has no Web Animations API; Svelte transitions only need a cancellable handle.
Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve() })) as never;
Element.prototype.getAnimations ??= () => [];

const instances: ReturnType<typeof mount>[] = [];
/** Rejects the job in flight the way the backend does when its cancel command arrives. */
let stopJob = () => {};

const file = (name: string): VideoFile => ({
  path: `/${name}`,
  name,
  status: "idle",
  originalSize: 100,
  progress: 0,
  fps: 0,
  speed: 0,
});

const calls = (command: string) =>
  vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === command).length;

const cancelButton = () =>
  [...document.querySelectorAll<HTMLButtonElement>(".progress-wrap button")].find(
    (b) => b.textContent?.trim() === "Cancel",
  );

async function start(mode: VideoMode, ...names: string[]) {
  videoMode.set(mode);
  videoFiles.set(names.map(file));
  const target = document.createElement("div");
  document.body.append(target);
  instances.push(mount(VideoPage, { target }));
  await vi.waitFor(() => expect(target.querySelector(".action-btn")).not.toBeNull());
  target.querySelector<HTMLButtonElement>(".action-btn")!.click();
  await vi.waitFor(() => expect(cancelButton()).toBeDefined());
}

beforeEach(() => {
  vi.mocked(invoke)
    .mockReset()
    .mockImplementation((async (cmd: string, args?: { input?: string }) => {
      if (cmd === "check_ffmpeg" || cmd === "check_gifski") return true;
      if (cmd === "estimate_gif_size") return 1000;
      if (cmd === "compress_video" && args?.input === "/done.mp4")
        return {
          input_path: "/done.mp4",
          output_path: "/done_compressed.mp4",
          original_size: 100,
          compressed_size: 40,
          kept_original: false,
        };
      if (["compress_video", "extract_audio", "export_gif"].includes(cmd))
        return new Promise((_, reject) => (stopJob = () => reject({ kind: "cancelled" })));
      if (cmd.startsWith("cancel_")) stopJob();
    }) as never);
});

afterEach(async () => {
  // The stores outlive the page: end the job the test left running.
  stopJob();
  await vi.waitFor(() => expect(cancelButton()).toBeUndefined());
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  document.body.replaceChildren();
  videoFiles.set([]);
  ffmpegStatus.set("checking");
  localStorage.clear();
});

describe("VideoPage cancel", () => {
  it.each([
    ["compress", "compress_video", "cancel_video_compress"],
    ["audio", "extract_audio", "cancel_audio_extract"],
    ["gif", "export_gif", "cancel_gif_export"],
  ] as const)("a running %s job can be cancelled and started again", async (mode, job, cancel) => {
    await start(mode, "a.mp4");
    await vi.waitFor(() => expect(calls(job)).toBe(1));

    cancelButton()!.click();
    await vi.waitFor(() => expect(document.querySelector(".file-row")).not.toBeNull());

    expect(calls(cancel)).toBe(1);
    expect(document.querySelector(".file-name")?.textContent).toBe("a.mp4");
    expect(document.querySelector(".file-row.failed, [role=alert]")).toBeNull();
    expect(document.activeElement?.tagName).toBe("H2");

    document.querySelector<HTMLButtonElement>(".action-btn")!.click();
    await vi.waitFor(() => expect(calls(job)).toBe(2));
  });

  it("offers the running job's Cancel even after the mode is switched", async () => {
    await start("compress", "a.mp4");
    videoMode.set("trim");
    flushSync();
    cancelButton()!.click();
    await vi.waitFor(() => expect(calls("cancel_video_compress")).toBe(1));
  });

  it("keeps finished files and leaves the rest of the batch ready", async () => {
    await start("compress", "done.mp4", "b.mp4", "c.mp4");
    await vi.waitFor(() => expect(calls("compress_video")).toBe(2));

    cancelButton()!.click();
    await vi.waitFor(() => expect(document.querySelector(".file-row")).not.toBeNull());

    expect(get(videoFiles).map((f) => f.status)).toEqual(["done", "idle", "idle"]);
    expect(calls("compress_video")).toBe(2);
  });
});
