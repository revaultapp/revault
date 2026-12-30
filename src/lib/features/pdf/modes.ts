import { tick } from "svelte";
import { writable } from "svelte/store";
import { open } from "#lib/ipc/index.ts";
import { t } from "#lib/shared/locale.svelte.ts";
import { IMAGE_EXTENSIONS, IMAGE_EXTENSIONS_RE } from "#lib/shared/types.ts";
import { formatBytes, inPlainWords } from "#lib/shared/utils.ts";
import { OCR_EXTENSIONS, OCR_RE } from "./ocr.ts";
import {
  PDF_SUPPORTED_EXTENSIONS,
  PDF_SUPPORTED_RE,
  WORD_SUPPORTED_EXTENSIONS,
  WORD_SUPPORTED_RE,
  revealError,
  type MergeResultInfo,
} from "./pdf.ts";

export type PdfMode =
  | "optimize"
  | "merge"
  | "split"
  | "organize"
  | "imagesToPdf"
  | "wordToPdf"
  | "pdfToImages"
  | "sign"
  | "protect"
  | "ocr";

/** The job on screen; null: the cover. Kept while the person looks at another section. */
export const pdfMode = writable<PdfMode | null>(null);

/** A drop left files out of the list on screen. Here, for a drop on the cover, which opens a list. */
export const rejected = writable(false);

/** Goes to a job, or back to the cover (null), with the focus where the person was heading. */
export async function goToMode(mode: PdfMode | null, from?: PdfMode) {
  revealError.set(null);
  rejected.set(false);
  pdfMode.set(mode);
  await tick();
  document.getElementById(mode ? "pdf-mode" : `pdf-${from}`)?.focus();
}

/** `modeMerge`, `hintMerge`, `dropMerge`, `chooseMerge`: what a job says, by its id. */
export const say = (what: "mode" | "hint" | "drop" | "choose", mode: PdfMode) =>
  t(`pdf.${what}${mode[0].toUpperCase()}${mode.slice(1)}`);

/** `key` + One or Other. */
export const plural = (key: string, count: number) =>
  t(`pdf.${key}${count === 1 ? "One" : "Other"}`, { count });

const PDF = { re: PDF_SUPPORTED_RE, extensions: PDF_SUPPORTED_EXTENSIONS, name: "filePickerName" };

/** What a job takes. */
export function accepts(mode: PdfMode): {
  re: RegExp;
  extensions: readonly string[];
  name: string;
} {
  if (mode === "imagesToPdf")
    return { re: IMAGE_EXTENSIONS_RE, extensions: IMAGE_EXTENSIONS, name: "signImageFilter" };
  if (mode === "wordToPdf")
    return {
      re: WORD_SUPPORTED_RE,
      extensions: WORD_SUPPORTED_EXTENSIONS,
      name: "wordFilePickerName",
    };
  if (mode === "ocr") return { re: OCR_RE, extensions: OCR_EXTENSIONS, name: "ocrFilePickerName" };
  return PDF;
}

/** The jobs that take several files at once. */
export const many = new Set<PdfMode>(["optimize", "merge", "imagesToPdf"]);

/** Opens the file picker of a job; the files it can take, or none. */
export async function browse(mode: PdfMode): Promise<string[]> {
  const { re, extensions, name } = accepts(mode);
  const picked = await open({
    multiple: many.has(mode),
    filters: [{ name: t(`pdf.${name}`), extensions: [...extensions] }],
  });
  return [picked ?? []].flat().filter((path) => re.test(path));
}

export const baseName = (path: string) => path.split(/[\\/]/).pop() ?? path;
const folderOf = (path: string) => path.slice(0, -baseName(path).length);

/** "In the same folder…" or "In the folder X", from where the file really is. */
export function whereIs(output: string, input: string, ending = "") {
  const folder = folderOf(output);
  if (folder === folderOf(input)) return t(`pdf.whereSame${ending}`);
  return t(`pdf.whereFolder${ending}`, {
    folder: baseName(folder.replace(/[\\/]$/, "")) || folder,
  });
}

/** "31" and "pages, 9.6 MB", for the green panel. */
export const newPdfFigures = (r: MergeResultInfo) => ({
  figure: String(r.pageCount),
  detail: `${plural("pages", r.pageCount)}, ${formatBytes(r.outputSize)}`,
});

// What Rust answers for the failures a person can do something about (`pdf::PASSWORD_PROTECTED`,
// `pdf::DAMAGED`, `pdf::render`, `pdf::protect`, `pdf::searchable`, `ocr`).
export const KNOWN: [string, string][] = [
  ["This PDF is password-protected — unlock it first", "errorLocked"],
  ["This PDF is password-protected — unlock it before converting", "errorLocked"],
  ["This PDF is not password-protected", "errorNotLocked"],
  ["This file is not a valid PDF or is corrupted", "errorDamaged"],
  ["Every page of this PDF already has selectable text", "errorHasText"],
  ["No text was found in this image", "errorNoText"],
  ["Wrong password", "protectWrongPassword"],
];

/** A failure in the person's language if it is a known one; the engine's own words if not. */
export const inWords = (message: string) =>
  KNOWN.reduce(
    (words, [engine, key]) => words.replace(engine, () => t(`pdf.${key}`)),
    inPlainWords(message),
  );
