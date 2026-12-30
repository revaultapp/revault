import { describe, it, expect, beforeEach, vi } from "vitest";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  OCR_RE,
  ocrDownloadFailed,
  ocrModelStatus,
  checkOcrModels,
  downloadOcrModels,
  ocrFile,
  ocrResult,
  ocrError,
  isRecognizing,
  setOcrFile,
  clearOcr,
  recognize,
  cancelOcr,
  saveOcrText,
} from "./ocr.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

const mockInvoke = invoke as ReturnType<typeof vi.fn>;

describe("ocr store", () => {
  beforeEach(() => {
    mockInvoke.mockReset();
    clearOcr();
  });

  it("accepts PDFs and images only", () => {
    expect(OCR_RE.test("/a/scan.PDF")).toBe(true);
    expect(OCR_RE.test("/a/photo.heic")).toBe(true);
    expect(OCR_RE.test("/a/page.tif")).toBe(true);
    expect(OCR_RE.test("/a/notes.docx")).toBe(false);
  });

  it("reports whether the models are installed", async () => {
    mockInvoke.mockResolvedValueOnce(false);
    await checkOcrModels();
    expect(mockInvoke).toHaveBeenCalledWith("check_ocr_models");
    expect(get(ocrModelStatus)).toBe("needs_download");

    mockInvoke.mockResolvedValueOnce(true);
    await checkOcrModels();
    expect(get(ocrModelStatus)).toBe("ready");
  });

  it("a failed download is remembered and offered again; a cancel is no failure", async () => {
    mockInvoke.mockRejectedValueOnce({ kind: "failed", message: "offline" });
    await downloadOcrModels();
    expect(get(ocrDownloadFailed)).toBe(true);
    expect(get(ocrModelStatus)).toBe("needs_download");

    mockInvoke.mockRejectedValueOnce({ kind: "cancelled" });
    await downloadOcrModels();
    expect(get(ocrDownloadFailed)).toBe(false);
    expect(get(ocrModelStatus)).toBe("needs_download");

    mockInvoke.mockResolvedValueOnce(undefined);
    await downloadOcrModels();
    expect(mockInvoke).toHaveBeenLastCalledWith("download_ocr_models", undefined);
    expect(get(ocrModelStatus)).toBe("ready");
  });

  it("a PDF becomes a searchable PDF", async () => {
    setOcrFile("/docs/scan.pdf");
    expect(get(ocrFile)?.isPdf).toBe(true);
    mockInvoke.mockResolvedValueOnce({
      output_path: "/out/scan_searchable.pdf",
      output_size: 4096,
      page_count: 3,
      ocr_pages: 2,
    });

    await recognize("/out");

    expect(mockInvoke).toHaveBeenCalledWith("make_pdf_searchable", {
      input: "/docs/scan.pdf",
      outputDir: "/out",
    });
    expect(get(ocrResult)).toEqual({
      kind: "pdf",
      outputPath: "/out/scan_searchable.pdf",
      outputSize: 4096,
      pageCount: 3,
      ocrPages: 2,
    });
    expect(get(isRecognizing)).toBe(false);
  });

  it("an image becomes text that can be saved", async () => {
    setOcrFile("C:\\scans\\receipt.jpg");
    expect(get(ocrFile)).toEqual({
      path: "C:\\scans\\receipt.jpg",
      name: "receipt.jpg",
      isPdf: false,
    });
    mockInvoke.mockResolvedValueOnce("TOTAL 12,50 €");

    await recognize(null);

    expect(mockInvoke).toHaveBeenCalledWith("image_to_text", { input: "C:\\scans\\receipt.jpg" });
    expect(get(ocrResult)).toEqual({ kind: "text", text: "TOTAL 12,50 €" });

    mockInvoke.mockResolvedValueOnce("C:\\scans\\receipt.txt");
    await expect(saveOcrText("TOTAL 12,50 €", null)).resolves.toBe("C:\\scans\\receipt.txt");
    expect(mockInvoke).toHaveBeenLastCalledWith("save_ocr_text", {
      input: "C:\\scans\\receipt.jpg",
      outputDir: null,
      text: "TOTAL 12,50 €",
    });
  });

  it("shows failures but stays quiet on cancel", async () => {
    setOcrFile("/docs/scan.pdf");
    mockInvoke.mockRejectedValueOnce({
      kind: "failed",
      message: "Every page of this PDF already has selectable text",
    });
    await recognize(null);
    expect(get(ocrError)).toBe("Every page of this PDF already has selectable text");
    expect(get(ocrResult)).toBeNull();

    mockInvoke.mockRejectedValueOnce({ kind: "cancelled" });
    await recognize(null);
    expect(get(ocrError)).toBeNull();
    expect(get(isRecognizing)).toBe(false);
  });

  it.each([
    { command: "make_pdf_searchable", start: () => recognize(null) },
    { command: "download_ocr_models", start: downloadOcrModels },
  ])(
    "a cancel before $command reaches the backend stops it, and it can start again",
    async ({ command, start }) => {
      setOcrFile("/docs/scan.pdf");
      const started = () => mockInvoke.mock.calls.filter(([cmd]) => cmd === command).length;
      mockInvoke.mockResolvedValue({});
      let listening!: (unlisten: () => void) => void;
      vi.mocked(listen).mockReturnValueOnce(new Promise((resolve) => (listening = resolve)));

      const job = start();
      await cancelOcr();
      listening(() => {});
      await job;
      expect(started()).toBe(0);
      expect(get(ocrError)).toBeNull();

      await start();
      expect(started()).toBe(1);
    },
  );
});
