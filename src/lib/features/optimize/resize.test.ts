import { describe, it, expect, beforeEach, vi } from "vitest";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ revealItemInDir: vi.fn() }));

const mockInvoke = invoke as ReturnType<typeof vi.fn>;

describe("resize store — upscale warning", () => {
  beforeEach(() => {
    vi.resetModules();
    mockInvoke.mockReset();
    localStorage.clear();
  });

  it("upscaleCount is 0 when no files", async () => {
    const { upscaleCount } = await import("./resize");
    expect(get(upscaleCount)).toBe(0);
  });

  it("upscaleCount counts the photo when target exceeds original dimensions", async () => {
    // get_file_sizes → [1000], get_image_dimensions → [800, 600]
    mockInvoke.mockResolvedValueOnce([1000]).mockResolvedValueOnce([800, 600]);

    const { addFiles, width, height, upscaleCount } = await import("./resize");
    width.set(1920);
    height.set(1080);

    await addFiles(["/img/photo.jpg"]);

    expect(get(upscaleCount)).toBe(1);
  });

  it("upscaleCount is 0 in Fit mode when only one target dimension exceeds original", async () => {
    mockInvoke.mockResolvedValueOnce([1000]).mockResolvedValueOnce([3000, 1000]);

    const { addFiles, width, height, resizeMode, upscaleCount } = await import("./resize");
    width.set(1920);
    height.set(1080);
    resizeMode.set("Fit");

    await addFiles(["/img/panorama.jpg"]);

    expect(get(upscaleCount)).toBe(0);
  });

  it("upscaleCount counts the photo in Exact mode when one target dimension exceeds original", async () => {
    mockInvoke.mockResolvedValueOnce([1000]).mockResolvedValueOnce([3000, 1000]);

    const { addFiles, width, height, resizeMode, upscaleCount } = await import("./resize");
    width.set(1920);
    height.set(1080);
    resizeMode.set("Exact");

    await addFiles(["/img/panorama.jpg"]);

    expect(get(upscaleCount)).toBe(1);
  });

  it("upscaleCount is 0 when target is smaller than original", async () => {
    // get_file_sizes → [1000], get_image_dimensions → [3840, 2160]
    mockInvoke.mockResolvedValueOnce([1000]).mockResolvedValueOnce([3840, 2160]);

    const { addFiles, width, height, upscaleCount } = await import("./resize");
    width.set(1920);
    height.set(1080);

    await addFiles(["/img/photo4k.jpg"]);

    expect(get(upscaleCount)).toBe(0);
  });
});

it("targetSize fits the box as Rust does, or takes it as it is", async () => {
  const { targetSize } = await import("./resize");
  expect(targetSize([6000, 4000], 1080, 1350, "Fit")).toEqual([1080, 720]);
  expect(targetSize([4000, 6000], 1080, 1350, "Fit")).toEqual([900, 1350]);
  expect(targetSize([5000, 2], 100, 100, "Fit")).toEqual([100, 1]);
  expect(targetSize([6000, 4000], 1080, 1350, "Exact")).toEqual([1080, 1350]);
});

describe("resize store — thousands of files", () => {
  it("applies the dimensions in groups, not one list copy per photo", async () => {
    vi.resetModules();
    const paths = Array.from({ length: 500 }, (_, i) => `/img/${i}.jpg`);
    mockInvoke.mockReset();
    mockInvoke.mockImplementation(async (cmd: string, args: { path: string }) => {
      if (cmd === "get_file_sizes") return paths.map((_, i) => i + 1);
      if (args.path === "/img/7.jpg") throw { kind: "failed", message: "unreadable" };
      if (args.path === "/img/8.jpg") await new Promise((resolve) => setTimeout(resolve, 150));
      return [Number(args.path.match(/\d+/)![0]) + 1, 600];
    });
    const { addFiles, files } = await import("./resize");
    let updates = 0;
    const stop = files.subscribe(() => updates++);

    await addFiles(paths);
    stop();

    expect(updates).toBeLessThan(20);
    const list = get(files);
    expect([list[0].size, list[499].size]).toEqual([1, 500]);
    expect([list[499].originalWidth, list[499].originalHeight]).toEqual([500, 600]);
    expect(list[7].originalWidth).toBeUndefined();
    expect(list[8].originalWidth).toBe(9);
  });
});

describe("resize store — cross-screen output-dir contract", () => {
  beforeEach(() => {
    vi.resetModules();
    mockInvoke.mockReset();
    localStorage.clear();
  });

  // Note: the quality preset has no resize-store wiring on purpose — the page
  // shares compress's qualityPreset store (like ConvertPage), covered in
  // compress.test.ts.
  it("per-tool outputDir never writes back to the Settings default", async () => {
    const { defaultOutputDir } = await import("#lib/features/settings/settings.ts");
    const { outputDir } = await import("./resize");
    outputDir.set("/tool");
    expect(get(defaultOutputDir)).toBeNull();
    defaultOutputDir.set("/global");
    defaultOutputDir.set(null);
    expect(get(outputDir)).toBe("/tool");
  });
});

describe("resize store — isValidDimension", () => {
  it("accepts only integers in 1..8192 (u32 IPC args, Rust MAX_IMAGE_DIMENSION)", async () => {
    const { isValidDimension } = await import("./resize");
    expect(isValidDimension(1920)).toBe(true);
    expect(isValidDimension(null)).toBe(false);
    expect(isValidDimension(12.5)).toBe(false);
    expect(isValidDimension(0)).toBe(false);
    expect(isValidDimension(8192)).toBe(true);
    expect(isValidDimension(8193)).toBe(false);
  });
});
