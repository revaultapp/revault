import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import PdfPage from "./PdfPage.svelte";
import { pdfMode } from "./modes.ts";
import {
  addFiles,
  clearMerge,
  clearP2i,
  clearSplit,
  clearWord,
  files,
  isProcessing,
  isRasterizing,
  mergeFiles,
  p2iProgress,
  splitFile,
} from "./pdf.ts";
import { p2iOpts } from "./opts.svelte.ts";
import { clearLock, lockFile } from "./protect.ts";
import { clearSign } from "./sign.svelte.ts";
import { activePage, routeOpen } from "#lib/shared/nav.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
const drag = vi.hoisted(() => ({ listeners: new Set<(event: unknown) => void>() }));
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({
    onDragDropEvent: async (listener: (event: unknown) => void) => {
      drag.listeners.add(listener);
      return () => drag.listeners.delete(listener);
    },
  }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ revealItemInDir: vi.fn() }));

// jsdom has no Web Animations API; animate:flip only needs a cancellable handle.
Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve() })) as never;
Element.prototype.getAnimations ??= () => [];

let instance: ReturnType<typeof mount>;
let answers: Record<string, unknown>;

beforeEach(() => {
  answers = { get_file_sizes: [1000, 2000] };
  vi.mocked(invoke).mockImplementation(async (command) => answers[command]);
  instance = mount(PdfPage, { target: document.body });
  flushSync();
});

afterEach(async () => {
  await unmount(instance);
  document.body.replaceChildren();
  pdfMode.set(null);
  files.set([]);
  clearMerge();
  clearSplit();
  clearP2i();
  clearWord();
  clearLock();
  clearSign();
  vi.clearAllMocks();
});

const button = (text: string) =>
  [...document.querySelectorAll("button")].find((b) =>
    [b.textContent?.trim(), b.getAttribute("aria-label")].includes(text),
  )!;
const main = () => document.querySelector<HTMLButtonElement>(".action-btn")!;
const settle = async () => {
  for (let i = 0; i < 6; i++) await tick();
  flushSync();
};
const heading = () => document.getElementById("pdf-mode");
async function enter(mode: string, ...paths: string[]) {
  document.getElementById(`pdf-${mode}`)!.click();
  await settle();
  vi.mocked(open).mockResolvedValueOnce(paths as never);
  main().click();
  await settle();
}

it("goes into a job and back, and the keyboard goes along", async () => {
  document.getElementById("pdf-merge")!.click();
  await settle();
  expect(document.activeElement).toBe(heading());
  expect(heading()?.textContent).toBe("Merge");

  button("Back to PDF").click();
  await settle();
  expect(document.activeElement).toBe(document.getElementById("pdf-merge"));
});

it("says on the cover that a list is waiting, and goes on with it", async () => {
  await addFiles(["/a.pdf", "/b.pdf"]); // what Home does with the PDFs dropped there
  await settle();
  expect(document.querySelector(".panel")?.textContent).toContain("2 PDFs are waiting for you");

  main().click();
  await settle();
  expect(heading()?.textContent).toBe("Compress");
  expect(document.querySelectorAll(".file-row")).toHaveLength(2);
});

it("opens Password with the PDF that comes from outside, from any job", async () => {
  document.getElementById("pdf-merge")!.click();
  await settle();
  routeOpen({ action: "password", files: ["/docs/locked.pdf"], folders: [] });
  await settle();
  expect(get(activePage)).toBe("pdf");
  expect(heading()?.textContent).toBe("Password");
  expect(get(lockFile)?.path).toBe("/docs/locked.pdf");
});

it("takes only the files a job can open", async () => {
  await enter("merge", "/a.pdf", "/photo.jpg", "/B.PDF");
  expect(get(mergeFiles).map((f) => f.path)).toEqual(["/a.pdf", "/B.PDF"]);
});

const drop = async (...paths: string[]) => {
  for (const listener of [...drag.listeners]) listener({ payload: { type: "drop", paths } });
  await settle();
};
const alert = () => document.querySelector("[role=alert]");

it("says what it leaves out of the first drop too", async () => {
  document.getElementById("pdf-merge")!.click();
  await settle();
  await drop("/a.pdf", "/notes.txt");
  expect(get(mergeFiles).map((f) => f.path)).toEqual(["/a.pdf"]);
  expect(alert()?.textContent).toContain("Format not supported");
});

it("says what a drop on the cover left out, once, on the list it opens", async () => {
  await drop("/a.pdf", "/notes.txt");
  expect(heading()?.textContent).toBe("Compress");
  expect(alert()?.textContent).toContain("Format not supported");

  // Not again the next time that the list is opened.
  button("Back to PDF").click();
  await settle();
  main().click();
  await settle();
  expect(heading()?.textContent).toBe("Compress");
  expect(alert()).toBeNull();
});

it("does not take to a list the word on a drop that the cover did not take", async () => {
  await drop("/notes.txt");
  await enter("merge", "/a.pdf");
  expect(alert()).toBeNull();
});

it("says what the cover left out while other PDFs are being compressed", async () => {
  await addFiles(["/first.pdf"]);
  isProcessing.set(true);
  await settle();
  await drop("/a.pdf", "/notes.txt");
  expect(alert()?.textContent).toContain("Format not supported");
  button("Back to PDF").click();
  await settle();
  document.getElementById("pdf-merge")!.click();
  await settle();
  expect(alert()).toBeNull();
  isProcessing.set(false);
});

it("adds what is dropped on a list that has files, and says what it leaves out", async () => {
  await enter("merge", "/a.pdf");
  await drop("/b.pdf");
  expect(get(mergeFiles).map((f) => f.path)).toEqual(["/a.pdf", "/b.pdf"]);
  expect(alert()).toBeNull();
  await drop("/c.pdf", "/notes.txt");
  expect(get(mergeFiles)).toHaveLength(3);
  expect(alert()?.textContent).toContain("Format not supported");

  // The finished PDF stays on screen, with the files it was made of.
  answers = {
    merge_pdfs: { output_path: "/a_merged.pdf", output_size: 1, page_count: 3 },
    pdf_page_preview: { image: "", pageCount: 3 },
    pdf_page_thumbnails: [],
  };
  main().click();
  await settle();
  await drop("/d.pdf");
  expect(get(mergeFiles)).toHaveLength(3);
});

it("keeps the focus on the buttons that move a file, also at the ends", async () => {
  await enter("merge", "/a.pdf", "/b.pdf", "/c.pdf");
  button("Up: c.pdf").focus();
  button("Up: c.pdf").click();
  await settle();
  expect(get(mergeFiles).map((f) => f.name)).toEqual(["a.pdf", "c.pdf", "b.pdf"]);
  expect(document.activeElement).toBe(button("Up: c.pdf"));

  button("Up: c.pdf").click();
  await settle();
  expect(document.activeElement).toBe(button("Down: c.pdf"));
});

it("does not lose the keyboard when what it was on goes away", async () => {
  await enter("merge", "/a.pdf", "/b.pdf");
  button("Remove b.pdf from the list").focus();
  button("Remove b.pdf from the list").click();
  await settle();
  expect(document.activeElement).toBe(heading());
});

it.each([
  { mode: "merge", command: "merge_pdfs", names: ["a.pdf", "locked.pdf", "b.pdf"] },
  { mode: "imagesToPdf", command: "images_to_pdf", names: ["a.jpg", "broken.jpg", "b.jpg"] },
])("$mode puts its error away when the list changes", async ({ mode, command, names }) => {
  await enter(mode, ...names.map((name) => `/${name}`));
  vi.mocked(invoke).mockImplementation(async (sent) => {
    if (sent === command) throw { kind: "failed", message: `${names[1]}: it cannot be read` };
    return answers[sent];
  });
  main().click();
  await settle();
  expect(alert()?.textContent).toContain(names[1]);

  button(`Remove ${names[1]} from the list`).click();
  await settle();
  expect(alert()).toBeNull();
});

it("says which file is gone when the file manager cannot show it", async () => {
  vi.mocked(revealItemInDir).mockRejectedValueOnce("path doesn't exist");
  answers = {
    merge_pdfs: { output_path: "/out/a_merged.pdf", output_size: 1, page_count: 3 },
    pdf_page_preview: { image: "", pageCount: 3 },
    pdf_page_thumbnails: [],
  };
  await enter("merge", "/a.pdf", "/b.pdf");
  main().click();
  await settle();
  main().click(); // Show
  await settle();
  expect(alert()?.textContent).toContain("“a_merged.pdf” can’t be found.");
});

it("says why it cannot split by half a page", async () => {
  answers = { pdf_page_preview: { image: "", pageCount: 24 }, pdf_page_thumbnails: [] };
  await enter("split", "/long.pdf");
  const [from] = document.querySelectorAll<HTMLInputElement>("input[type=number]");
  from.value = "1.5";
  from.dispatchEvent(new Event("input", { bubbles: true }));
  await settle();
  expect(main().disabled).toBe(true);
  expect(alert()?.textContent).toBe("From 1 to 24");
});

it("does not lose the keyboard when a word on a drop is put away", async () => {
  await enter("merge", "/a.pdf");
  await drop("/notes.txt");
  button("Got it").focus();
  button("Got it").click();
  await settle();
  expect(alert()).toBeNull();
  expect(document.activeElement).toBe(heading());
});

it("splits the whole PDF unless told otherwise, and leaves the field alone while it is rewritten", async () => {
  answers = { pdf_page_preview: { image: "", pageCount: 24 }, pdf_page_thumbnails: [] };
  await enter("split", "/long.pdf");
  const [from, to] = document.querySelectorAll<HTMLInputElement>("input[type=number]");
  const type = (input: HTMLInputElement, value: string) => {
    input.value = value;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();
  };
  expect([from.value, to.value]).toEqual(["1", "24"]);

  type(to, "");
  expect(to.value).toBe("");
  expect(main().disabled).toBe(true);
  type(to, "30");
  expect(alert()?.textContent).toBe("From 1 to 24");
  expect(main().disabled).toBe(true);
  type(from, "5");
  type(to, "3");
  expect(document.querySelector("[role=alert]")?.textContent).toBe(
    "The last page has to come after",
  );
  type(to, "12");
  expect(document.querySelector(".headline")?.textContent?.trim()).toBe("8 pages in a new PDF");

  answers.split_pdf = ["/long_pages_5-12.pdf"];
  main().click();
  await settle();
  expect(invoke).toHaveBeenCalledWith(
    "split_pdf",
    expect.objectContaining({ mode: "range", start: 5, end: 12 }),
  );
  expect(document.querySelector("[role=status]")?.textContent).toBe("Done Your PDF, split");
  expect(get(splitFile)?.path).toBe("/long.pdf");
});

it("a locked PDF says what to do about it before any job runs", async () => {
  vi.mocked(invoke).mockRejectedValue({
    kind: "failed",
    message: "This PDF is password-protected — unlock it before converting",
  });
  await enter("split", "/locked.pdf");
  expect(document.querySelector(".notice.error")?.textContent).toContain(
    "This PDF asks for a password. Remove it first in Password.",
  );
});

it("comes back to a running conversion with its pages and its range", async () => {
  answers = { pdf_page_preview: { image: "", pageCount: 9 }, pdf_page_thumbnails: [] };
  await enter("pdfToImages", "/menu.pdf");
  document.querySelectorAll<HTMLButtonElement>(".segment")[1].click();
  await settle();
  const from = document.querySelector<HTMLInputElement>("input[type=number]")!;
  from.value = "5";
  from.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
  vi.mocked(invoke).mockReturnValue(new Promise(() => {})); // the engine is busy with the job
  main().click();
  await settle();
  p2iProgress.set({ current: 1, total: 5 });

  await unmount(instance); // off to another section, and back
  instance = mount(PdfPage, { target: document.body });
  await settle();
  const pages = [...document.querySelectorAll<HTMLElement>("li[data-page]")];
  expect(pages.map((p) => p.dataset.page)).toEqual(["5", "6", "7", "8", "9"]);
  expect(document.body.textContent).not.toContain("Opening the pages");
  expect(document.querySelector<HTMLElement>(".cards")!.inert).toBe(true);
});

it("draws the sheets of a running conversion by the job's count, not by what was typed", async () => {
  answers = { pdf_page_preview: new Promise(() => {}) };
  await enter("pdfToImages", "/menu.pdf");
  p2iOpts.pages = "range";
  p2iOpts.end = 3_000; // while nobody knows how many pages there are
  isRasterizing.set(true);
  await settle();
  expect(document.querySelectorAll("li[data-page]")).toHaveLength(0);
  p2iOpts.pages = "all";
  isRasterizing.set(false);
});

it.each([
  ["merge", "/a.pdf", "a_merged.pdf"],
  ["wordToPdf", "/report.docx", "report.pdf"],
])("%s promises a name only if nobody has it", async (mode, path, name) => {
  await enter(mode, path);
  expect(document.querySelector(".path")?.textContent).toBe(name);
  expect(document.body.textContent).toContain("If that name is taken, it gets a number.");
});
