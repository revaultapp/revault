import type { PdfPagesMode, SplitKind } from "./pdf.ts";

/** `end` is null until the person writes it or the PDF says how many pages it has. */
export interface PageRange {
  start: number | null;
  end: number | null;
}

// Here and not in the panels, so they survive going to another job or section, also while one runs.
export const splitOpts = $state<PageRange & { kind: SplitKind }>({
  kind: "range",
  start: 1,
  end: null,
});
export const p2iOpts = $state<PageRange & { pages: PdfPagesMode }>({
  pages: "all",
  start: 1,
  end: null,
});
