import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import VideoPage from "./VideoPage.svelte";
import {
  ffmpegStatus,
  trimState,
  videoFiles,
  videoMode,
  type VideoFile,
  type VideoMode,
} from "./video.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ revealItemInDir: vi.fn() }));
const reducedMotion = vi.hoisted(() => ({ current: false }));
vi.mock("svelte/motion", async (importOriginal) => {
  const actual = await importOriginal<typeof import("svelte/motion")>();
  return { ...actual, prefersReducedMotion: reducedMotion };
});

// jsdom has no Web Animations API; Svelte transitions only need a cancellable handle.
Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve() })) as never;
Element.prototype.getAnimations ??= () => [];
// SegmentedControl measures itself; jsdom has no ResizeObserver.
vi.stubGlobal(
  "ResizeObserver",
  class {
    observe() {}
    disconnect() {}
  },
);

const instances: ReturnType<typeof mount>[] = [];
/** Rejects the job in flight the way the backend does when its cancel command arrives. */
let stopJob = () => {};
let failJob = () => {};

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

/** Sends a backend event to the page's latest listener for it. */
function emit(event: string, payload: object) {
  const handler = vi.mocked(listen).mock.calls.findLast(([name]) => name === event)![1];
  handler({ event, id: 0, payload });
  flushSync();
}

const ring = () => document.querySelector('[role="progressbar"]')!;

async function openPage(mode: VideoMode, ...names: string[]) {
  videoMode.set(mode);
  videoFiles.set(names.map(file));
  const target = document.createElement("div");
  document.body.append(target);
  instances.push(mount(VideoPage, { target }));
  await vi.waitFor(() => expect(target.querySelector(".action-btn")).not.toBeNull());
}

async function start(mode: VideoMode, ...names: string[]) {
  await openPage(mode, ...names);
  document.querySelector<HTMLButtonElement>(".action-btn")!.click();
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
        return new Promise((_, reject) => {
          stopJob = () => reject({ kind: "cancelled" });
          failJob = () => reject({ kind: "failed", message: "broken" });
        });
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
  trimState.set("idle");
  ffmpegStatus.set("checking");
  localStorage.clear();
  reducedMotion.current = false;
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

describe("VideoPage progress", () => {
  it("shows the percentage of a running GIF", async () => {
    await start("gif", "a.mp4");
    await vi.waitFor(() => expect(calls("export_gif")).toBe(1));
    expect(ring().hasAttribute("aria-valuenow")).toBe(false);

    emit("gif-export-progress", { percent: 40, phase: "encoding" });
    expect(ring().getAttribute("aria-valuenow")).toBe("40");
    expect(ring().getAttribute("aria-label")).toBe("Encoding GIF…");

    emit("gif-export-progress", { percent: 100, phase: "complete" });
    expect(ring().getAttribute("aria-label")).toBe("Finalizing…");
  });

  it("shows the percentage of a running audio extract", async () => {
    await start("audio", "a.mp4");
    await vi.waitFor(() => expect(calls("extract_audio")).toBe(1));
    expect(ring().hasAttribute("aria-valuenow")).toBe(false);

    emit("audio-extract-progress", { input_path: "/a.mp4", percent: 40 });
    expect(ring().getAttribute("aria-valuenow")).toBe("40");
    expect(ring().getAttribute("aria-label")).toBe("Extracting audio…");
  });

  it("averages a compress batch, counting the running video's own progress", async () => {
    await start("compress", "done.mp4", "b.mp4");
    await vi.waitFor(() => expect(calls("compress_video")).toBe(2));

    emit("video-compress-progress", { input_path: "/b.mp4", percent: 50, fps: 0, speed: 0 });
    expect(ring().getAttribute("aria-valuenow")).toBe("75");
    expect(ring().getAttribute("aria-label")).toBe("1 of 2 files");
  });

  it("shows no percentage before a single video reports progress", async () => {
    await start("compress", "a.mp4");
    await vi.waitFor(() => expect(calls("compress_video")).toBe(1));
    expect(ring().hasAttribute("aria-valuenow")).toBe(false);
  });

  it("counts a failed video as finished, wherever it stopped", async () => {
    await start("compress", "a.mp4", "b.mp4");
    await vi.waitFor(() => expect(calls("compress_video")).toBe(1));
    emit("video-compress-progress", { input_path: "/a.mp4", percent: 30, fps: 0, speed: 0 });
    failJob();
    await vi.waitFor(() => expect(calls("compress_video")).toBe(2));
    flushSync();
    expect(ring().getAttribute("aria-valuenow")).toBe("50");
  });
});

describe("VideoPage settings", () => {
  it("opens the panel without animating when reduced motion is on", async () => {
    reducedMotion.current = true;
    await openPage("compress", "a.mp4");
    const animate = vi.spyOn(Element.prototype, "animate");

    document.querySelector<HTMLButtonElement>(".accordion-header")!.click();
    await tick();

    expect(document.querySelector("#video-settings-body")).not.toBeNull();
    expect(animate).not.toHaveBeenCalled();
    animate.mockRestore();
  });
});

describe("VideoPage results", () => {
  it.each([
    ["the clip", async () => ({ input_path: "/a.mp4", output_path: "/a_trimmed.mp4" }), "gif-done"],
    ["the error", () => Promise.reject({ kind: "failed", message: "broken" }), "gif-error-card"],
  ])("scrolls the panel to %s after a trim", async (_, answer, card) => {
    const scrolled: Element[] = [];
    Element.prototype.scrollIntoView = function () {
      scrolled.push(this);
    };
    const others = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(((cmd: string, args: never) =>
      cmd === "trim_video" ? answer() : others(cmd, args)) as never);

    await openPage("trim", "a.mp4");
    document.querySelector<HTMLButtonElement>(".action-btn")!.click();
    await vi.waitFor(() => expect(scrolled.map((el) => el.classList[0])).toEqual([card]));
  });
});

describe("VideoPage errors", () => {
  it.each([
    ["trim", "trim_video"],
    ["audio", "extract_audio"],
    ["gif", "export_gif"],
  ] as const)("says in plain words that the video of a %s is gone", async (mode, command) => {
    Element.prototype.scrollIntoView = () => {};
    const others = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(((cmd: string, args: never) =>
      cmd === command
        ? Promise.reject({
            kind: "failed",
            message: "invalid path '/a.mp4': No such file or directory (os error 2)",
          })
        : others(cmd, args)) as never);
    await openPage(mode, "a.mp4");
    document.querySelector<HTMLButtonElement>(".action-btn")!.click();
    await vi.waitFor(() =>
      expect(document.querySelector(".gif-error-card")?.textContent?.trim()).toBe(
        "“a.mp4” can’t be found.",
      ),
    );
  });
});

describe("a download that fails while the person is on another page", () => {
  /** FFmpeg or gifski is missing, and its download waits to be failed. */
  function missing(tool: "ffmpeg" | "gifski") {
    const others = vi.mocked(invoke).getMockImplementation()!;
    let fail = () => {};
    vi.mocked(invoke).mockImplementation(((cmd: string, args: never) => {
      if (cmd === `check_${tool}`) return Promise.resolve(false);
      if (cmd !== `download_${tool}`) return others(cmd, args);
      return new Promise((_, reject) => {
        fail = () => reject({ kind: "failed", message: "offline" });
      });
    }) as never);
    return () => fail();
  }
  const show = () => instances.push(mount(VideoPage, { target: document.body }));
  const button = async (selector: string) => {
    await vi.waitFor(() => expect(document.querySelector(selector)).not.toBeNull());
    return document.querySelector<HTMLButtonElement>(selector)!;
  };
  const leaveAndComeBack = async () => {
    await unmount(instances.pop()!);
    show();
    flushSync();
  };

  it("says so, and stops saying it when it is asked for again", async () => {
    const fail = missing("ffmpeg");
    show();
    (await button(".btn-download")).click();
    await vi.waitFor(() => expect(calls("download_ffmpeg")).toBe(1));
    await leaveAndComeBack();
    fail();
    const again = await button(".btn-download");
    expect(document.querySelector(".download-error")?.getAttribute("role")).toBe("alert");

    again.click();
    await vi.waitFor(() => expect(calls("download_ffmpeg")).toBe(2));
    fail();
    await leaveAndComeBack(); // gone and back, it is still known
    await vi.waitFor(() => expect(document.querySelector(".download-error")).not.toBeNull());
  });

  it("says it of the GIF engine too", async () => {
    const fail = missing("gifski");
    videoMode.set("gif");
    videoFiles.set([file("a.mp4")]);
    show();
    (await button(".accordion-header")).click();
    (await button(".gif-gate button")).click();
    await vi.waitFor(() => expect(calls("download_gifski")).toBe(1));
    await leaveAndComeBack();
    fail();
    (await button(".accordion-header")).click();
    await vi.waitFor(() => expect(document.querySelector(".gif-gate--error")).not.toBeNull());
  });
});
