import { describe, it, expect, beforeEach, vi } from "vitest";
import { get } from "svelte/store";

describe("nav store", () => {
  beforeEach(() => {
    vi.resetModules();
  });

  it("defaults to the dashboard and compress tool", async () => {
    const { activePage, activeTool } = await import("./nav");

    expect(get(activePage)).toBe("dashboard");
    expect(get(activeTool)).toBe("compress");
  });
});

describe("routeOpen / onOpen", () => {
  beforeEach(() => {
    vi.resetModules();
  });

  it("sends images to Compress, videos to Video, and drops other files", async () => {
    const { activePage, activeTool, routeOpen, onOpen } = await import("./nav");
    activeTool.set("resize");

    routeOpen({ action: "optimize", files: ["/a.jpg", "/b.mp4", "/c.gif"], folders: [] });

    expect(get(activePage)).toBe("optimize");
    expect(get(activeTool)).toBe("compress");
    const optimize = vi.fn();
    const video = vi.fn();
    onOpen("optimize", optimize)();
    onOpen("video", video)();
    expect(optimize).toHaveBeenCalledWith({ files: ["/a.jpg"], folders: [] });
    expect(video).toHaveBeenCalledWith({ files: ["/b.mp4"], folders: [] });
  });

  it("opens the Video page when only videos came in", async () => {
    const { activePage, routeOpen } = await import("./nav");
    routeOpen({ action: "optimize", files: ["/b.MOV"], folders: [] });
    expect(get(activePage)).toBe("video");
  });

  it("hands camera formats (AVCHD, MPEG, WMV, DV) to the Video page", async () => {
    const { routeOpen, onOpen } = await import("./nav");
    const camera = ["/a.MTS", "/b.m2ts", "/c.mpg", "/d.MPEG", "/e.wmv", "/f.dv"];
    routeOpen({ action: "optimize", files: [...camera, "/g.mp3"], folders: [] });
    const video = vi.fn();
    onOpen("video", video)();
    expect(video).toHaveBeenCalledWith({ files: camera, folders: [] });
  });

  it("routes privacy and dedupe with their files and folders", async () => {
    const { activePage, routeOpen, onOpen } = await import("./nav");
    routeOpen({ action: "privacy", files: ["/a.jpg"], folders: ["/photos"] });
    expect(get(activePage)).toBe("privacy");
    routeOpen({ action: "dedupe", files: [], folders: ["/photos"] });
    expect(get(activePage)).toBe("duplicates");

    const privacy = vi.fn();
    const duplicates = vi.fn();
    onOpen("privacy", privacy)();
    onOpen("duplicates", duplicates)();
    expect(privacy).toHaveBeenCalledWith({ files: ["/a.jpg"], folders: ["/photos"] });
    expect(duplicates).toHaveBeenCalledWith({ files: [], folders: ["/photos"] });
  });

  it("sends a password request to the PDF page", async () => {
    const { activePage, routeOpen, onOpen } = await import("./nav");
    routeOpen({ action: "password", files: ["/doc.pdf"], folders: [] });
    expect(get(activePage)).toBe("pdf");
    const pdf = vi.fn();
    onOpen("pdf", pdf)();
    expect(pdf).toHaveBeenCalledWith({ files: ["/doc.pdf"], folders: [] });
  });

  it("merges queued requests, hands each path over once, and delivers later ones live", async () => {
    const { routeOpen, onOpen } = await import("./nav");
    // Windows launches one process per selected file: a burst of single-file requests.
    routeOpen({ action: "optimize", files: ["/a.jpg"], folders: [] });
    routeOpen({ action: "optimize", files: ["/b.png"], folders: [] });

    const handle = vi.fn();
    const stop = onOpen("optimize", handle);
    expect(handle).toHaveBeenCalledTimes(1);
    expect(handle).toHaveBeenLastCalledWith({ files: ["/a.jpg", "/b.png"], folders: [] });

    routeOpen({ action: "optimize", files: ["/c.webp"], folders: [] });
    expect(handle).toHaveBeenCalledTimes(2);
    expect(handle).toHaveBeenLastCalledWith({ files: ["/c.webp"], folders: [] });
    stop();

    const late = vi.fn();
    onOpen("optimize", late)();
    expect(late).not.toHaveBeenCalled();
  });

  it("ignores a request with nothing usable", async () => {
    const { activePage, routeOpen } = await import("./nav");
    routeOpen({ action: "optimize", files: ["/notes.txt"], folders: [] });
    expect(get(activePage)).toBe("dashboard");
  });
});
