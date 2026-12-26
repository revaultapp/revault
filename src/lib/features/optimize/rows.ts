import { t } from "#lib/shared/locale.svelte.ts";
import { formatBytes, formatPercent } from "#lib/shared/utils.ts";
import type { CompressFile } from "./compress.ts";
import type { ConvertFile, TargetFormat } from "./convert.ts";
import { targetSize, willUpscale, type ResizeFile, type ResizeMode } from "./resize.ts";

/** What a photo's row says, in words. */
export interface Row {
  /** At the end, always in sight: the one thing worth knowing. */
  end?: string;
  /** Under the name. */
  detail?: string;
  /** What rests until the row is reached. A narrow window leaves out `from`, the start of it. */
  from?: string;
  rest?: string;
  /** Whether there is a result to look at beside the original. */
  compare?: boolean;
}

/** The name of a folder or a file, from its path. */
export const lastPart = (path: string | null | undefined) => path?.split(/[\\/]/).findLast(Boolean);
export const fromTo = (from: string, to: string) => t("tools.fromTo", { from, to });
/** The same for a row, in two parts: the sentence ends with `to` in every language. */
const change = (from: string, to: string) => ({
  from: fromTo(from, to).slice(0, -to.length),
  rest: to,
});
/** On one line, whatever the width: the spaces do not break. */
export const pixels = (w: number, h: number) => `${w}\u00a0×\u00a0${h}`;

export function compressRow(file: CompressFile): Row {
  const from = formatBytes(file.size);
  if (file.status !== "done") return { end: file.size > 0 ? from : "" };
  const outputSize = file.outputSize ?? file.size;
  const to = formatBytes(outputSize);
  if (file.alreadyOptimal) return { end: t("compress.alreadyOptimal"), rest: from, compare: true };
  if (outputSize > file.size) return { detail: t("compress.larger", { from, to }), compare: true };
  const pct = Math.round((1 - outputSize / file.size) * 100);
  if (!pct) return { detail: t("compress.sameSize", { size: to }), compare: true };
  return { end: `−${formatPercent(pct)}`, ...change(from, to), compare: true };
}

const FORMATS: Record<string, string> = {
  JPG: "JPEG",
  TIF: "TIFF",
  HEIF: "HEIC",
  WEBP: "WebP",
};
const formatName = (extension: string) => FORMATS[extension] ?? extension;

export function convertRow(file: ConvertFile, target: TargetFormat): Row {
  const from = formatName(file.sourceFormat);
  if (file.status !== "done") return { ...change(from, formatName(target.toUpperCase())) };
  // From the file itself: a copy for a social network keeps its format, whatever is chosen.
  const written = file.outputPath?.split(".").pop()?.toUpperCase() ?? "";
  return {
    end: formatBytes(file.outputSize ?? 0),
    ...change(from, formatName(written)),
    compare: true,
  };
}

export function resizeRow(
  file: ResizeFile,
  width: number,
  height: number,
  mode: ResizeMode,
  valid: boolean,
): Row {
  const { originalWidth: w, originalHeight: h } = file;
  if (file.status === "done") {
    return {
      end: formatBytes(file.outputSize ?? 0),
      ...change(pixels(w ?? 0, h ?? 0), pixels(file.outputWidth ?? 0, file.outputHeight ?? 0)),
    };
  }
  if (!w || !h || !valid) return {};
  return {
    end: willUpscale(file, width, height, mode) ? t("resize.willEnlarge") : "",
    ...change(pixels(w, h), pixels(...targetSize([w, h], width, height, mode))),
  };
}
