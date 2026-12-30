import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { get } from "svelte/store";
import { open } from "@tauri-apps/plugin-dialog";

type Drag = { type: string; paths?: string[] };
const drag = vi.hoisted(() => ({ emit: (_: Drag) => {} }));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(() => Promise.resolve([])),
  isTauri: () => true,
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({
    onDragDropEvent: async (handler: (e: { payload: Drag }) => void) => {
      drag.emit = (payload) => handler({ payload });
      return () => {};
    },
  }),
}));

import DashboardPage from "./DashboardPage.svelte";
import { isScanning } from "#lib/features/duplicates/dedupe.ts";
import { pdfMode } from "#lib/features/pdf/modes.ts";
import { files as pdfFiles } from "#lib/features/pdf/pdf.ts";
import { history } from "#lib/shared/history.ts";
import { activePage, activeTool, clearDropNews, dropNews, onOpen } from "#lib/shared/nav.ts";
import { savings } from "#lib/shared/savings.ts";

const GB = 1e9;
let page: ReturnType<typeof mount>;

const settle = async () => {
  for (let i = 0; i < 5; i++) await tick();
  flushSync();
};
const text = (selector: string) =>
  document.querySelector(selector)?.textContent?.replace(/\s+/g, " ").trim();
const button = (label: string) =>
  [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === label)!;
const queued = (tool: string) => {
  const taken = vi.fn();
  onOpen(tool, taken)();
  return taken.mock.calls[0]?.[0];
};

beforeEach(async () => {
  vi.setSystemTime(new Date(2026, 11, 25, 12));
  page = mount(DashboardPage, { target: document.body });
  await settle();
});

afterEach(async () => {
  await unmount(page);
  document.body.replaceChildren();
  history.reset();
  pdfFiles.set([]);
  pdfMode.set(null);
  clearDropNews();
  activePage.set("dashboard");
  for (const tool of ["optimize", "video", "privacy", "duplicates"]) queued(tool);
  vi.mocked(open).mockReset();
  vi.useRealTimers();
});

describe("Home on the first day", () => {
  it("says what can be done, with no figure anywhere", () => {
    expect(text("#total-title")).toBe("Your files, lighter and yours");
    expect(text(".copies")).toContain("Find the ones you have twice");
    expect(text(".safe")).toContain("Your photos can tell where they were taken");
    expect(document.querySelector(".cards")?.textContent).not.toMatch(/\d/);
  });

  it("opens Video and PDF", () => {
    button("Open Video").click();
    expect(get(activePage)).toBe("video");
    button("Open PDF").click();
    expect(get(activePage)).toBe("pdf");
  });

  it("takes the chosen folder to Duplicates and the chosen photos to Privacy", async () => {
    vi.mocked(open).mockResolvedValueOnce("/photos");
    document.querySelector<HTMLButtonElement>(".copies button")!.click();
    await settle();
    expect(get(activePage)).toBe("duplicates");
    expect(queued("duplicates")).toEqual({ files: [], folders: ["/photos"] });

    vi.mocked(open).mockResolvedValueOnce(["/a.jpg"] as never);
    button("Choose photos").click();
    await settle();
    expect(get(activePage)).toBe("privacy");
    expect(queued("privacy")).toEqual({ files: ["/a.jpg"], folders: [] });
  });
});

describe("files dropped on Home", () => {
  it("shows where each kind will go before they are let go, and nothing if they leave", async () => {
    drag.emit({ type: "enter", paths: ["/a.jpg", "/b.HEIC", "/c.mov", "/d.pdf", "/e.xlsx"] });
    await settle();
    const kinds = [...document.querySelectorAll(".over li")].map((li) =>
      li.textContent?.replace(/\s+/g, " ").trim(),
    );
    expect(kinds).toEqual(["2 photos To Optimize", "1 video To Video", "1 PDF To PDF"]);
    expect(text(".over")).toContain("“e.xlsx” can’t be dropped here. It is left where it was.");

    drag.emit({ type: "leave" });
    await settle();
    expect(document.querySelector(".over")).toBeNull();
    expect(get(activePage)).toBe("dashboard");
    expect(queued("optimize")).toBeUndefined();
  });

  it("shares them out and goes to the first tool, with the rest announced as waiting", async () => {
    activeTool.set("resize");
    drag.emit({ type: "drop", paths: ["/a.jpg", "/c.mov", "/d.pdf", "/e.xlsx"] });
    await settle();
    expect(get(activePage)).toBe("optimize");
    expect(get(activeTool)).toBe("compress");
    expect(queued("optimize")).toEqual({ files: ["/a.jpg"], folders: [] });
    expect(queued("video")).toEqual({ files: ["/c.mov"], folders: [] });
    // Only in the list: nothing has started.
    expect(get(pdfFiles)).toEqual([{ path: "/d.pdf", name: "d.pdf", status: "pending" }]);
    expect(get(dropNews)).toEqual({
      video: ["/c.mov"],
      pdf: ["/d.pdf"],
      unopened: ["/e.xlsx"],
    });
  });

  it("counts a second drop on top of what still waits from the first", async () => {
    drag.emit({ type: "drop", paths: ["/a.jpg", "/b.mov", "/c.mov"] });
    drag.emit({ type: "drop", paths: ["/d.jpg", "/e.mov"] });
    await settle();
    expect(get(dropNews).video).toHaveLength(3);
    expect(queued("video").files).toHaveLength(3);
  });

  it("goes straight to PDF with only PDFs, where nothing is left waiting", async () => {
    pdfMode.set("merge");
    drag.emit({ type: "drop", paths: ["/d.pdf"] });
    await settle();
    expect(get(activePage)).toBe("pdf");
    // On the cover, which says that they wait, whatever job PDF was left in.
    expect(get(pdfMode)).toBeNull();
    expect(get(dropNews).pdf).toEqual([]);
  });

  // Word files and folders open in other pages: it speaks of the place, not of Revault.
  it("names what does not go here and stays on Home", async () => {
    drag.emit({ type: "drop", paths: ["/x/Contract.docx"] });
    await settle();
    expect(get(activePage)).toBe("dashboard");
    expect(text("[role=alert]")).toContain(
      "“Contract.docx” can’t be dropped here. Only photos, videos and PDFs.",
    );
    button("Got it").click();
    await settle();
    expect(document.querySelector("[role=alert]")).toBeNull();
  });

  it("counts a file dropped twice once, as its list does", async () => {
    for (let i = 0; i < 2; i++)
      drag.emit({ type: "drop", paths: ["/a.jpg", "/b.mov", "/c.pdf", "/c.pdf"] });
    await settle();
    expect(get(dropNews)).toEqual({ video: ["/b.mov"], pdf: ["/c.pdf"], unopened: [] });
  });

  it("does the same with the files from the picker", async () => {
    vi.mocked(open).mockResolvedValueOnce(["/a.jpg", "/d.pdf"] as never);
    button("Choose files").click();
    await settle();
    expect(queued("optimize")).toEqual({ files: ["/a.jpg"], folders: [] });
    expect(get(pdfFiles)).toHaveLength(1);
  });
});

describe("repeated photos", () => {
  const found = { ts: new Date(2026, 11, 24).getTime(), copies: 1204, bytes: 9.4 * GB, old: false };

  it("a search still in memory can be reviewed", async () => {
    history.setDuplicates({ ...found, mode: "exact" });
    await settle();
    expect(text(".copies")).toContain("9.4 GB in extra copies in 1,204 photos");
    button("Review").click();
    expect(get(activePage)).toBe("duplicates");
  });

  it("does not call similar photos copies", async () => {
    history.setDuplicates({ ...found, mode: "similar" });
    await settle();
    expect(text(".copies")).toContain("9.4 GB in similar photos");
    expect(text(".copies")).not.toContain("copies");
  });

  it("dates an old figure, and offers to search instead of a review of nothing", async () => {
    history.setDuplicates({ ...found, mode: "exact", old: true });
    await settle();
    expect(text(".copies")).toContain("9.4 GB found on Dec 24");
    expect(button("Review")).toBeUndefined();
    expect(button("Search")).toBeDefined();
  });

  it("keeps saying they are similar after a restart", async () => {
    history.setDuplicates({ ...found, mode: "similar", old: true });
    await settle();
    expect(text(".copies")).toContain("9.4 GB similar, on Dec 24");
  });

  // Zero is also what stays after moving the copies found to the Trash.
  it("says none is left, not that none was found", async () => {
    history.setDuplicates({ ...found, mode: "exact", copies: 0, bytes: 0 });
    await settle();
    expect(text(".copies")).toContain("None left from the search on December 24");
  });

  it("only opens Duplicates while a search runs there, which would drop a new folder", async () => {
    isScanning.set(true);
    document.querySelector<HTMLButtonElement>(".copies button")!.click();
    await settle();
    isScanning.set(false);
    expect(open).not.toHaveBeenCalled();
    expect(get(activePage)).toBe("duplicates");
    expect(queued("duplicates")).toBeUndefined();
  });
});

// Last: the all-time total has no way back to zero.
describe("Home with something recovered", () => {
  /** A month of 2026 with `gb` recovered; the all-time total grows with it. */
  const save = (month: number, gb: number, kind: "img" | "vid" | "pdf" = "img") => {
    vi.setSystemTime(new Date(2026, month, 15));
    savings.add(gb * GB);
    history.recordSavings(kind, gb * GB, 0);
    vi.setSystemTime(new Date(2026, 11, 25, 12));
    history.clearJobs(); // the months are counted again, from today
  };

  it("tells the first month, the best of the year and any other apart", async () => {
    savings.incrementOps(3);
    save(11, 2);
    await settle();
    expect(text("#total-title")).toBe("Space recovered");
    expect(text(".total")).toContain("in 3 files, adding up month by month");
    expect(text(".month")).toBe("This month 2 GB your first month");

    // Used in October with nothing recovered: December is not the first month.
    vi.setSystemTime(new Date(2026, 9, 15));
    history.recordProtected(1);
    vi.setSystemTime(new Date(2026, 11, 25, 12));
    history.clearJobs();
    await settle();
    expect(text(".month")).toBe("This month 2 GB");

    save(10, 1);
    await settle();
    expect(text(".month")).toBe("This month 2 GB the best of the year");

    save(10, 3);
    await settle();
    expect(text(".month")).toBe("This month 2 GB in November, 4 GB");
  });

  it("describes the chart in words, ending at the total", async () => {
    save(11, 1); // 7 GB in all, 6 of them from the test above and in no month of this history
    await settle();
    const label = document.querySelector(".steps")?.getAttribute("aria-label");
    expect(label).toMatch(/to 7 GB: .*November 0 B; December 1 GB$/);
  });

  it("orders the types by size and says the period when older savings have none", async () => {
    save(9, 1, "vid");
    save(9, 3);
    await settle();
    expect(text(".types")).toBe("Recovered by type last 12 months Photos 3 GB Videos 1 GB");
  });
});
