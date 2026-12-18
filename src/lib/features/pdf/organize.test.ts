import { describe, it, expect, beforeEach, vi } from "vitest";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import {
  organizeFile,
  organizeThumbs,
  organizePages,
  isLoadingPages,
  organizeResult,
  organizeError,
  setOrganizeFile,
  resetPages,
  movePage,
  rotatePage,
  deletePage,
  clearOrganize,
  organizePdf,
} from "./organize";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const mockInvoke = invoke as ReturnType<typeof vi.fn>;

async function loadThreePages() {
  mockInvoke.mockResolvedValueOnce(["data:1", "data:2", "data:3"]);
  await setOrganizeFile("/docs/report.pdf");
}

describe("organize store", () => {
  beforeEach(() => {
    mockInvoke.mockReset();
    clearOrganize();
  });

  it("loads one unrotated entry per rendered page", async () => {
    await loadThreePages();
    expect(mockInvoke).toHaveBeenCalledWith("pdf_page_thumbnails", { input: "/docs/report.pdf" });
    expect(get(organizeFile)).toEqual({ path: "/docs/report.pdf", name: "report.pdf" });
    expect(get(organizeThumbs)).toHaveLength(3);
    expect(get(organizePages)).toEqual([
      { page: 1, rotate: 0 },
      { page: 2, rotate: 0 },
      { page: 3, rotate: 0 },
    ]);
    expect(get(isLoadingPages)).toBe(false);
  });

  it("drops a late thumbnail answer for a file that was cleared", async () => {
    let resolve!: (v: string[]) => void;
    mockInvoke.mockReturnValueOnce(new Promise((r) => (resolve = r)));
    const loading = setOrganizeFile("/docs/old.pdf");
    clearOrganize();
    resolve(["data:1"]);
    await loading;
    expect(get(organizePages)).toEqual([]);
    expect(get(organizeFile)).toBeNull();
  });

  it("surfaces a thumbnail error", async () => {
    mockInvoke.mockRejectedValueOnce({ kind: "failed", message: "password-protected" });
    await setOrganizeFile("/docs/locked.pdf");
    expect(get(organizeError)).toBe("password-protected");
    expect(get(isLoadingPages)).toBe(false);
  });

  it("moves pages and ignores moves past either end", async () => {
    await loadThreePages();
    movePage(0, 1);
    expect(get(organizePages).map((p) => p.page)).toEqual([2, 1, 3]);
    movePage(0, -1);
    movePage(2, 1);
    expect(get(organizePages).map((p) => p.page)).toEqual([2, 1, 3]);
  });

  it("rotates in 90 degree steps, wrapping both ways", async () => {
    await loadThreePages();
    rotatePage(1, -90);
    expect(get(organizePages)[1].rotate).toBe(270);
    rotatePage(1, 90);
    rotatePage(1, 90);
    expect(get(organizePages)[1].rotate).toBe(90);
  });

  it("deletes pages but never the last one", async () => {
    await loadThreePages();
    deletePage(1);
    deletePage(0);
    expect(get(organizePages).map((p) => p.page)).toEqual([3]);
    deletePage(0);
    expect(get(organizePages).map((p) => p.page)).toEqual([3]);
  });

  it("resetPages restores order, rotation and deleted pages", async () => {
    await loadThreePages();
    movePage(0, 1);
    rotatePage(0, 90);
    deletePage(2);
    resetPages();
    expect(get(organizePages)).toEqual([
      { page: 1, rotate: 0 },
      { page: 2, rotate: 0 },
      { page: 3, rotate: 0 },
    ]);
  });

  it("saves the edited page list", async () => {
    await loadThreePages();
    movePage(0, 1);
    rotatePage(0, 90);
    deletePage(2);
    mockInvoke.mockResolvedValueOnce("/out/report_organized.pdf");

    await organizePdf("/out");

    expect(mockInvoke).toHaveBeenLastCalledWith("organize_pdf", {
      input: "/docs/report.pdf",
      pages: [
        { page: 2, rotate: 90 },
        { page: 1, rotate: 0 },
      ],
      outputDir: "/out",
    });
    expect(get(organizeResult)).toBe("/out/report_organized.pdf");
  });

  it("keeps the edits when saving fails", async () => {
    await loadThreePages();
    deletePage(0);
    mockInvoke.mockRejectedValueOnce({ kind: "failed", message: "disk full" });

    await organizePdf(null);

    expect(get(organizeError)).toBe("disk full");
    expect(get(organizeResult)).toBeNull();
    expect(get(organizePages)).toHaveLength(2);
  });
});
