import { addFiles, PDF_SUPPORTED_RE } from "#lib/features/pdf/pdf.ts";
import { activePage, dropNews, routeOpen } from "#lib/shared/nav.ts";
import { IMAGE_EXTENSIONS_RE, VIDEO_EXTENSIONS_RE } from "#lib/shared/types.ts";

export function sortFiles(paths: string[]) {
  const [photos, videos, pdfs] = [IMAGE_EXTENSIONS_RE, VIDEO_EXTENSIONS_RE, PDF_SUPPORTED_RE].map(
    (kind) => paths.filter((p) => kind.test(p)),
  );
  const known = new Set([...photos, ...videos, ...pdfs]);
  return { photos, videos, pdfs, unopened: paths.filter((p) => !known.has(p)) };
}

/** Each file to the list of its tool, and the person to the first of them. Nothing starts there. */
export function shareOut(paths: string[]) {
  const { photos, videos, pdfs, unopened } = sortFiles(paths);
  // On top of what an earlier drop left waiting.
  dropNews.update((n) => ({
    video: n.video + videos.length,
    pdf: n.pdf + pdfs.length,
    unopened,
  }));
  addFiles(pdfs);
  if (photos.length + videos.length > 0) {
    routeOpen({ action: "optimize", files: [...photos, ...videos], folders: [] });
  } else if (pdfs.length > 0) {
    activePage.set("pdf");
  }
}
