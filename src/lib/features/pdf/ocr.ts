// --- Recognize text (OCR): scanned PDF -> searchable PDF, image -> text ---
// The models (~31 MB) download once, on first use, like FFmpeg for Video.
import { writable, get } from "svelte/store";
import { errorMessage, invoke, isCancelled, withListener } from "#lib/ipc/index.ts";
import { activity } from "#lib/shared/activity.ts";
import { savings } from "#lib/shared/savings.ts";
import { IMAGE_EXTENSIONS } from "#lib/shared/types.ts";
import { PDF_SUPPORTED_RE } from "./pdf.ts";

export type OcrModelStatus = "checking" | "needs_download" | "downloading" | "ready";
export interface OcrDownloadProgress {
  downloaded: number;
  total: number;
  percent: number;
}

export const ocrModelStatus = writable<OcrModelStatus>("checking");
export const ocrDownloadProgress = writable<OcrDownloadProgress>({
  downloaded: 0,
  total: 0,
  percent: 0,
});

export async function checkOcrModels(): Promise<void> {
  ocrModelStatus.set("checking");
  try {
    ocrModelStatus.set((await invoke<boolean>("check_ocr_models")) ? "ready" : "needs_download");
  } catch {
    ocrModelStatus.set("needs_download");
  }
}

/** Rejects on failure (not on cancel) so the download gate can show its error. */
export async function downloadOcrModels(): Promise<void> {
  ocrModelStatus.set("downloading");
  ocrDownloadProgress.set({ downloaded: 0, total: 0, percent: 0 });
  try {
    await withListener<void, OcrDownloadProgress>(
      "ocr-download-progress",
      (p) => ocrDownloadProgress.set(p),
      () => invoke("download_ocr_models"),
    );
    ocrModelStatus.set("ready");
  } catch (e) {
    ocrModelStatus.set("needs_download");
    if (!isCancelled(e)) throw e;
  }
}

export const OCR_EXTENSIONS = ["pdf", ...IMAGE_EXTENSIONS] as const;
export const OCR_RE = /\.(pdf|jpe?g|png|webp|heic|heif|tiff?|bmp|avif|jxl)$/i;

export interface OcrFile {
  path: string;
  name: string;
  isPdf: boolean;
}

export type OcrResult =
  | { kind: "pdf"; outputPath: string; outputSize: number; pageCount: number; ocrPages: number }
  | { kind: "text"; text: string };

export const ocrFile = writable<OcrFile | null>(null);
export const isRecognizing = writable(false);
export const ocrProgress = writable<{ current: number; total: number } | null>(null);
export const ocrResult = writable<OcrResult | null>(null);
export const ocrError = writable<string | null>(null);

export function setOcrFile(path: string) {
  ocrFile.set({
    path,
    name: path.split(/[\\/]/).pop() ?? path,
    isPdf: PDF_SUPPORTED_RE.test(path),
  });
  ocrResult.set(null);
  ocrError.set(null);
  ocrProgress.set(null);
}

export function clearOcr() {
  ocrFile.set(null);
  ocrResult.set(null);
  ocrError.set(null);
  ocrProgress.set(null);
  isRecognizing.set(false);
}

export async function recognize(outDir: string | null) {
  const input = get(ocrFile);
  if (!input) return;
  isRecognizing.set(true);
  ocrError.set(null);
  ocrProgress.set(null);
  try {
    if (input.isPdf) {
      const r = await withListener<
        { output_path: string; output_size: number; page_count: number; ocr_pages: number },
        { current: number; total: number }
      >(
        "ocr-progress",
        (p) => ocrProgress.set(p),
        () => invoke("make_pdf_searchable", { input: input.path, outputDir: outDir }),
      );
      ocrResult.set({
        kind: "pdf",
        outputPath: r.output_path,
        outputSize: r.output_size,
        pageCount: r.page_count,
        ocrPages: r.ocr_pages,
      });
    } else {
      const text = await invoke<string>("image_to_text", { input: input.path });
      ocrResult.set({ kind: "text", text });
    }
    // Additive like PDF to Images: the source is kept, so no byte savings.
    activity.add({ type: "convert", fileCount: 1, savedBytes: 0 });
    savings.incrementOps(1);
  } catch (e) {
    if (!isCancelled(e)) ocrError.set(errorMessage(e));
  } finally {
    isRecognizing.set(false);
    ocrProgress.set(null);
  }
}

export function cancelOcr(): Promise<void> {
  return invoke("cancel_ocr");
}

/** Writes the recognized text next to the image (or in `outDir`); returns its path. */
export function saveOcrText(text: string, outDir: string | null): Promise<string> {
  const input = get(ocrFile);
  if (!input) return Promise.reject(new Error("no file"));
  return invoke<string>("save_ocr_text", { input: input.path, outputDir: outDir, text });
}
