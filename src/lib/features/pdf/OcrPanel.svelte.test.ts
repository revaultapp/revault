import { afterEach, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import OcrPanel from "./OcrPanel.svelte";
import {
  clearOcr,
  isRecognizing,
  ocrModelStatus,
  ocrProgress,
  ocrResult,
  setOcrFile,
} from "./ocr.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve() })) as never;
Element.prototype.getAnimations ??= () => [];

let instance: ReturnType<typeof mount>;

afterEach(async () => {
  await unmount(instance);
  document.body.replaceChildren();
  clearOcr();
  ocrModelStatus.set("checking");
});

const text = (selector: string) => document.querySelector(selector)?.textContent?.trim();

it("asks for the download when the models are missing, without a second main button", async () => {
  vi.mocked(invoke).mockResolvedValue(false);
  instance = mount(OcrPanel, { target: document.body });
  await vi.waitFor(() => expect(document.querySelector(".btn-download")).not.toBeNull());
  expect(document.querySelector(".action-btn")).toBeNull();
  expect(document.querySelector(".hero-icon svg")).toBeNull();
});

it("counts the page it reads, not the ones already read", async () => {
  ocrModelStatus.set("ready");
  vi.mocked(invoke).mockImplementation(async (command) =>
    command === "pdf_page_preview" ? { image: "", pageCount: 12 } : [],
  );
  setOcrFile("/scan.pdf");
  isRecognizing.set(true);
  ocrProgress.set({ current: 6, total: 12 });
  instance = mount(OcrPanel, { target: document.body });
  await vi.waitFor(() => expect(text("li.on")).toBe("7, reading"));
  expect(text(".headline")).toBe("Page 7 of 12");
  expect(document.querySelectorAll("li.out")).toHaveLength(5);

  ocrProgress.set({ current: 12, total: 12 });
  flushSync();
  expect(text(".headline")).toBe("Page 12 of 12");
});

it("shows the pages of a running job from its own count, while the file cannot be opened", async () => {
  ocrModelStatus.set("ready");
  vi.mocked(invoke).mockReturnValue(new Promise(() => {}));
  setOcrFile("/scan.pdf");
  isRecognizing.set(true);
  ocrProgress.set({ current: 2, total: 5 });
  instance = mount(OcrPanel, { target: document.body });
  flushSync();
  expect(document.querySelectorAll("li[data-page]")).toHaveLength(5);
  expect(document.body.textContent).not.toContain("Opening the pages");
});

it("promises the name of the text file only if nobody has it", () => {
  ocrModelStatus.set("ready");
  setOcrFile("/receipt.jpg");
  ocrResult.set({ kind: "text", text: "TOTAL 12,50" });
  instance = mount(OcrPanel, { target: document.body });
  flushSync();
  expect(document.body.textContent).toContain(
    "receipt.txt, next to the photo. If that name is taken, it gets a number.",
  );
});
